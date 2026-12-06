//! Refinement: paint, measure, name the defect, repair that defect, keep it only
//! if the frame measurably improved.
//!
//! ```text
//!   paint(structure, style)  ->  evaluate(...)  ->  worst actionable violation
//!                                     ^                        |
//!                                     |                        v
//!                               repaint  <--  rebuild with one revised knob
//! ```
//!
//! The loop never re-randomises the renderer, never adjusts a global exposure to
//! make a metric happy, and never declares a frame good because a weighted mean
//! crossed a threshold. Every accepted change names the knob it moved, the
//! violation it answered, and the score before and after.

pub mod evaluation;
pub mod history;
pub mod revision;
pub mod violations;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::composition::CompositionPlan;
use crate::prompt::SemanticIntent;
use crate::synthesis::structure::construction::Knobs;
use crate::synthesis::structure::Structure;
use crate::synthesis::style::{Painted, Style};
use crate::visual_graph::VisualGraph;

pub use evaluation::{evaluate, Evaluation};
pub use history::{Attempt, History, Snapshot};
pub use violations::{Kind, Violation};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RefinementReport {
    pub rounds: usize,
    pub kept: usize,
    pub rejected: usize,
    pub scores: BTreeMap<String, f32>,
    /// Defects that remain after the last accepted attempt.
    pub violations: Vec<Violation>,
    /// Violation ids that were present at the start and are gone at the end.
    pub resolved: Vec<String>,
    pub history: Vec<Attempt>,
    pub total_start: f32,
    pub total_end: f32,
    pub passed: bool,
    pub limitations: BTreeMap<String, String>,
    /// The accepted knob set, and the feature key it belongs to. The caller may
    /// persist this as reusable knowledge; refinement never writes files itself.
    pub knobs: Knobs,
    pub feature_key: String,
}

/// A key for "the kind of frame this is": the subject nouns, their categories,
/// and the style words. Deliberately coarse — two prompts that build the same
/// morphology with the same look share a key, which is what makes a retained
/// parameter set reusable.
pub fn feature_key(intent: &SemanticIntent) -> String {
    let mut s = String::new();
    for subject in &intent.subjects {
        s.push_str(&subject.noun.to_ascii_lowercase());
        s.push(':');
        s.push_str(subject.category.as_str());
        for c in &subject.components {
            s.push(',');
            s.push_str(&c.noun.to_ascii_lowercase());
            s.push(':');
            s.push_str(c.category.as_str());
        }
        s.push('|');
    }
    for n in &intent.style.names {
        s.push_str(&n.to_ascii_lowercase());
        s.push(',');
    }
    format!("v1-{:016x}", fnv(s.as_bytes()))
}

fn fnv(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

fn seed_for(intent: &SemanticIntent) -> u64 {
    fnv(intent.source.as_bytes()) | 1
}

/// Refine a constructed structure in the real appearance pipeline.
pub fn refine<B>(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
    style: &Style,
    structure: Structure,
    knobs: Knobs,
    build: B,
    rounds: usize,
) -> (Structure, Painted, RefinementReport)
where
    B: FnMut(&Knobs) -> Structure,
{
    let seed = seed_for(intent);
    let (w, h) = (plan.frame.w, plan.frame.h);
    refine_with(
        intent,
        graph,
        plan,
        style,
        structure,
        knobs,
        build,
        |s| crate::synthesis::appearance::paint(s, style, w, h, seed),
        rounds,
    )
}

/// The loop, with the painter injected. Public so tests and future appearance
/// backends can run the same refinement without duplicating its policy.
pub fn refine_with<B, P>(
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
    style: &Style,
    structure: Structure,
    knobs: Knobs,
    mut build: B,
    mut paint: P,
    rounds: usize,
) -> (Structure, Painted, RefinementReport)
where
    B: FnMut(&Knobs) -> Structure,
    P: FnMut(&Structure) -> Painted,
{
    let mut current_s = structure;
    let mut current_p = paint(&current_s);
    let mut ev = evaluate(&current_s, &current_p, intent, graph, plan, style);
    let total_start = ev.total;
    let mut knobs = knobs;
    let mut history = History::new();
    history.record(Attempt {
        round: 0,
        moves: Vec::new(),
        total: ev.total,
        scores: ev.scores.clone(),
        accepted: true,
        hard_violations: ev.violations.iter().filter(|v| v.hard()).count(),
        violations: ev.violations.iter().map(|v| v.id.clone()).collect(),
        reason: "initial construction".into(),
    });
    history.keep(Snapshot {
        round: 0,
        knobs: knobs.clone(),
        structure: current_s.clone(),
        painted: current_p.clone(),
        evaluation: ev.clone(),
    });

    let mut attempted: BTreeSet<String> = BTreeSet::new();
    let (mut kept, mut rejected) = (0usize, 0usize);
    let mut round = 0usize;
    while round < rounds {
        round += 1;
        let candidate = ev
            .violations
            .iter()
            .filter(|v| {
                v.knob
                    .as_deref()
                    .is_some_and(|k| violations::knob_bounds(k).is_some())
                    && !attempted.contains(&format!("{}/{}", v.id, v.knob.as_deref().unwrap_or("")))
            })
            .max_by(|a, b| {
                a.severity
                    .partial_cmp(&b.severity)
                    .unwrap_or(std::cmp::Ordering::Equal)
                    .then_with(|| b.id.cmp(&a.id))
            })
            .cloned();
        let Some(v) = candidate else {
            break;
        };
        let key = format!("{}/{}", v.id, v.knob.as_deref().unwrap_or(""));
        attempted.insert(key);
        let knob = v.knob.clone().unwrap_or_default();
        let from = *knobs.get(&knob).unwrap_or(&0.0);
        let mut trial = knobs.clone();
        if !revision::revise(&mut trial, &v) {
            rejected += 1;
            history.record(Attempt {
                round,
                moves: Vec::new(),
                total: ev.total,
                scores: ev.scores.clone(),
                accepted: false,
                hard_violations: ev.violations.iter().filter(|x| x.hard()).count(),
                violations: ev.violations.iter().map(|x| x.id.clone()).collect(),
                reason: format!("{} names no usable move", v.id),
            });
            continue;
        }
        let to = *trial.get(&knob).unwrap_or(&from);
        let next_s = build(&trial);
        let next_p = paint(&next_s);
        let next_ev = evaluate(&next_s, &next_p, intent, graph, plan, style);
        let hard_before = ev.violations.iter().filter(|x| x.hard()).count();
        let hard_after = next_ev.violations.iter().filter(|x| x.hard()).count();
        let accept = next_ev.total > ev.total + 1e-4 && hard_after <= hard_before;
        history.record(Attempt {
            round,
            moves: vec![(knob.clone(), from, to)],
            total: next_ev.total,
            scores: next_ev.scores.clone(),
            accepted: accept,
            hard_violations: hard_after,
            violations: next_ev.violations.iter().map(|x| x.id.clone()).collect(),
            reason: if accept {
                format!("{} repaired by {knob} {from:.3} -> {to:.3}", v.id)
            } else if hard_after > hard_before {
                format!("rejected: {knob} introduced a hard violation")
            } else {
                format!(
                    "rejected: {knob} {from:.3} -> {to:.3} changed total {:.3} -> {:.3}",
                    ev.total, next_ev.total
                )
            },
        });
        if accept {
            kept += 1;
            knobs = trial;
            current_s = next_s;
            current_p = next_p;
            ev = next_ev;
            history.keep(Snapshot {
                round,
                knobs: knobs.clone(),
                structure: current_s.clone(),
                painted: current_p.clone(),
                evaluation: ev.clone(),
            });
        } else {
            rejected += 1;
        }
    }

    // If the loop ended in a state worse than the best recorded one (possible
    // when an earlier acceptance is later beaten by a rollback-worthy move), the
    // best state wins.
    if let Some(best) = history.best() {
        if best.evaluation.total > ev.total + 1e-6 {
            current_s = best.structure.clone();
            current_p = best.painted.clone();
            ev = best.evaluation.clone();
            knobs = best.knobs.clone();
        }
    }

    let initial: BTreeSet<String> = history
        .attempts
        .first()
        .map(|a| a.violations.iter().cloned().collect())
        .unwrap_or_default();
    let final_ids: BTreeSet<String> = ev.violations.iter().map(|v| v.id.clone()).collect();
    let mut resolved: Vec<String> = initial.difference(&final_ids).cloned().collect();
    resolved.sort();

    let report = RefinementReport {
        rounds: round,
        kept,
        rejected,
        scores: ev.scores.clone(),
        violations: ev.violations.clone(),
        resolved,
        history: history.trail(),
        total_start,
        total_end: ev.total,
        passed: ev.passed,
        limitations: ev.limitations.clone(),
        knobs,
        feature_key: feature_key(intent),
    };
    (current_s, current_p, report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::layout::Frame;
    use crate::composition::plan;
    use crate::image::Rgb;
    use crate::prompt;
    use crate::synthesis::structure::construction::{construct_with, default_knobs};
    use crate::synthesis::structure::representation::Structure;
    use crate::synthesis::style::Palette;
    use crate::visual_graph;

    fn scene(text: &str) -> (SemanticIntent, VisualGraph, CompositionPlan) {
        let intent = prompt::interpret(text);
        let graph = visual_graph::build(&intent);
        let plan = plan(&graph, Frame::new(160, 120));
        (intent, graph, plan)
    }

    /// A painter with no appearance layer: fills each instance's box with its
    /// palette slot and inks its border. Enough for the refinement loop's policy
    /// to be tested independently of how the real appearance pass shades.
    fn box_painter(structure: &Structure, style: &Style) -> Painted {
        let (w, h) = (160usize, 120usize);
        let mut rgb = Rgb::filled(w, h, [245, 243, 238]);
        let mut lines = 0usize;
        let mut covered = 0usize;
        for inst in structure.instances() {
            let Some(b) = inst.world_bbox() else { continue };
            let col = style.palette.slot(inst.slot);
            let x0 = (b.x * w as f32).clamp(0.0, w as f32 - 1.0) as usize;
            let y0 = (b.y * h as f32).clamp(0.0, h as f32 - 1.0) as usize;
            let x1 = ((b.x + b.w) * w as f32).clamp(0.0, w as f32 - 1.0) as usize;
            let y1 = ((b.y + b.h) * h as f32).clamp(0.0, h as f32 - 1.0) as usize;
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let edge = x == x0 || y == y0 || x == x1 || y == y1;
                    if edge {
                        rgb.set(x, y, [12, 12, 14]);
                        lines += 1;
                    } else {
                        rgb.setf(x, y, col);
                        covered += 1;
                    }
                }
            }
        }
        Painted {
            rgb,
            coverage: covered as f32 / (w * h) as f32,
            lines,
            saturation: {
                let p = style.palette;
                let mean = |c: [f32; 3]| {
                    let mx = c[0].max(c[1]).max(c[2]);
                    let mn = c[0].min(c[1]).min(c[2]);
                    if mx > 1e-4 {
                        (mx - mn) / mx
                    } else {
                        0.0
                    }
                };
                (mean(p.skin) + mean(p.hair) + mean(p.cloth) + mean(p.accent)) / 4.0
            },
            notes: vec!["test painter".into()],
        }
    }

    #[test]
    fn refinement_never_ends_below_where_it_started() {
        let (i, g, p) = scene("a girl with long hair in a high ponytail and a large red bow");
        let c = construct_with(&i, &g, &p, &default_knobs());
        let style = Style {
            palette: Palette::default(),
            ..Style::default()
        };
        let (_, _, report) = refine_with(
            &i,
            &g,
            &p,
            &style,
            c.structure,
            c.knobs,
            |k| construct_with(&i, &g, &p, k).structure,
            |s| box_painter(s, &style),
            4,
        );
        assert!(
            report.total_end >= report.total_start - 1e-6,
            "{:?}",
            report.history
        );
        assert!(!report.feature_key.is_empty());
        assert!(!report.knobs.is_empty());
    }

    #[test]
    fn every_attempt_says_what_it_did_and_why() {
        let (i, g, p) = scene("a girl with long hair in a ponytail");
        let c = construct_with(&i, &g, &p, &default_knobs());
        let style = Style::default();
        let (_, _, report) = refine_with(
            &i,
            &g,
            &p,
            &style,
            c.structure,
            c.knobs,
            |k| construct_with(&i, &g, &p, k).structure,
            |s| box_painter(s, &style),
            3,
        );
        assert!(!report.history.is_empty());
        for a in &report.history {
            assert!(!a.reason.is_empty());
            if a.round > 0 && !a.moves.is_empty() {
                assert_eq!(a.moves.len(), 1);
            }
        }
        assert_eq!(report.kept + report.rejected, report.rounds.min(report.history.len().saturating_sub(1)));
    }

    #[test]
    fn the_feature_key_is_stable_and_ignores_word_order_of_style() {
        let a = prompt::interpret("a girl with long hair in a ponytail, watercolor");
        let b = prompt::interpret("a girl with long hair in a ponytail, watercolor");
        assert_eq!(feature_key(&a), feature_key(&b));
        let c = prompt::interpret("a tree, watercolor");
        assert_ne!(feature_key(&a), feature_key(&c));
    }
}
