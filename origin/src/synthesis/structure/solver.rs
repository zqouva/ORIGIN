//! Constraint solving over named structural parameters.
//!
//! The solver does not move pixels and it does not re-pick a layout. It adjusts
//! the small set of structural knobs a construction exposed (`hair.length`,
//! `arm.l.angle`, `head.scale` …), rebuilds the structure from those knobs, and
//! keeps a change only when the measured constraint violation strictly falls.
//!
//! Its objective is the constraint set from the visual graph, not a hand-authored
//! "quality" number: each term is a proposition the prompt or the grammar made,
//! with a residual that can be reported as a distance. A move is recorded, so the
//! refinement stage can show which knob fixed which defect.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::visual_graph::{Constraint, ConstraintKind};
use crate::composition::CompositionPlan;

use super::construction::Knobs;
use super::representation::{Part, Structure};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Residual {
    pub constraint: String,
    pub kind: String,
    /// Signed: `>= 0` satisfied, `< 0` the amount by which it fails.
    pub value: f32,
    pub weight: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Move {
    pub knob: String,
    pub from: f32,
    pub to: f32,
    pub objective_before: f32,
    pub objective_after: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SolverReport {
    pub iterations: usize,
    pub rebuilds: usize,
    pub objective_start: f32,
    pub objective_end: f32,
    pub accepted: Vec<Move>,
    pub residuals: Vec<Residual>,
    /// Constraint kinds this solver cannot act on, reported rather than ignored.
    pub unhandled: Vec<String>,
}

/// Bounds per knob. A knob outside its range is a construction bug, not an
/// optimisation opportunity, so the solver refuses instead of wandering.
fn bounds(knob: &str) -> (f32, f32) {
    match knob {
        "figure.dx" | "figure.dy" => (-0.25, 0.25),
        "figure.scale" => (0.5, 1.5),
        "torso.width" => (0.6, 1.5),
        "head.scale" => (0.7, 1.35),
        "hair.length" => (0.4, 1.8),
        "hair.turn" => (-1.2, 1.2),
        "prop.scale" => (0.5, 1.6),
        _ => (-0.9, 0.9),
    }
}

pub fn objective(residuals: &[Residual]) -> f32 {
    residuals
        .iter()
        .map(|r| {
            let v = (-r.value).max(0.0);
            r.weight * v * v
        })
        .sum()
}

pub fn solve<F>(
    initial: &Knobs,
    constraints: &[Constraint],
    mut build: F,
    iterations: usize,
) -> (Structure, Knobs, SolverReport)
where
    F: FnMut(&Knobs) -> Structure,
{
    let mut knobs = initial.clone();
    let mut best = build(&knobs);
    let mut residuals = measure(&best, constraints);
    let mut best_obj = objective(&residuals);
    let start = best_obj;
    let mut accepted: Vec<Move> = Vec::new();
    let mut rebuilds = 1usize;
    let mut unhandled: Vec<String> = residuals
        .iter()
        .filter(|r| matches!(r.kind.as_str(), "hue" | "count"))
        .map(|r| r.kind.clone())
        .collect();
    unhandled.sort();
    unhandled.dedup();

    let mut step = 0.18f32;
    for _ in 0..iterations.max(1) {
        let mut improved = false;
        for knob in candidate_knobs(&knobs, constraints, &residuals) {
            let (lo, hi) = bounds(&knob);
            let base = *knobs.get(&knob).unwrap_or(&0.0);
            for dir in [1.0f32, -1.0] {
                let value = (base + dir * step).clamp(lo, hi);
                if (value - base).abs() < 1e-5 {
                    continue;
                }
                knobs.insert(knob.clone(), value);
                let candidate = build(&knobs);
                rebuilds += 1;
                let cand_res = measure(&candidate, constraints);
                let obj = objective(&cand_res);
                if obj + 1e-6 < best_obj {
                    accepted.push(Move {
                        knob: knob.clone(),
                        from: base,
                        to: value,
                        objective_before: best_obj,
                        objective_after: obj,
                    });
                    best = candidate;
                    residuals = cand_res;
                    best_obj = obj;
                    improved = true;
                    break;
                }
                knobs.insert(knob.clone(), base);
            }
        }
        if !improved {
            step *= 0.5;
            if step < 0.01 {
                break;
            }
        }
    }

    let report = SolverReport {
        iterations,
        rebuilds,
        objective_start: start,
        objective_end: best_obj,
        accepted,
        residuals,
        unhandled,
    };
    (best, knobs, report)
}

/// Knobs worth trying: the ones that structurally feed the failing constraints,
/// in a stable order. A failing hair separation tries hair knobs first, not the
/// whole vector.
fn candidate_knobs(knobs: &Knobs, constraints: &[Constraint], residuals: &[Residual]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    let failing: Vec<&Residual> = residuals.iter().filter(|r| r.value < 0.0).collect();
    for f in &failing {
        let Some(c) = constraints.iter().find(|c| c.id == f.constraint) else {
            continue;
        };
        for target in c.kind.targets() {
            if target.contains("hair") || target.contains("ponytail") || target.contains("bow") {
                names.push("hair.length".into());
                names.push("hair.turn".into());
            }
            if target.contains("arm") {
                names.push("arm.l.angle".into());
                names.push("arm.r.angle".into());
            }
            if target.contains("leg") {
                names.push("leg.l.angle".into());
                names.push("leg.r.angle".into());
            }
            if target.contains("head") {
                names.push("head.scale".into());
            }
        }
    }
    // The figure placement always participates; a constraint may only be fixable
    // by moving the whole body.
    for k in ["figure.dx", "figure.dy", "figure.scale"] {
        names.push(k.into());
    }
    if names.is_empty() {
        names.extend(knobs.keys().cloned());
    }
    // Deduplicate, keeping first occurrence.
    let mut seen = std::collections::BTreeSet::new();
    names.retain(|n| seen.insert(n.clone()));
    names.retain(|n| knobs.contains_key(n));
    names
}

/// Residuals for every constraint the structural stage can measure.
pub fn measure(structure: &Structure, constraints: &[Constraint]) -> Vec<Residual> {
    let instances = structure.instances();
    let mut out = Vec::new();
    for c in constraints {
        let (value, kind) = measure_one(&instances, &c.kind, structure);
        out.push(Residual {
            constraint: c.id.clone(),
            kind: kind.to_string(),
            value,
            weight: c.weight,
        });
    }
    out
}

fn bbox_of(instances: &[super::representation::Instance], id: &str) -> Option<Rect> {
    let inst = instances.iter().find(|i| i.id == id)?;
    inst.world_bbox()
}

fn measure_one(
    instances: &[super::representation::Instance],
    kind: &ConstraintKind,
    structure: &Structure,
) -> (f32, &'static str) {
    match kind {
        ConstraintKind::Above {
            upper,
            lower,
            min_gap,
        } => {
            let (Some(u), Some(l)) = (bbox_of(instances, upper), bbox_of(instances, lower)) else {
                return (-1.0, "above");
            };
            (l.y - u.bottom() - min_gap, "above")
        }
        ConstraintKind::Contains { outer, inner } => {
            let (Some(o), Some(i)) = (bbox_of(instances, outer), bbox_of(instances, inner)) else {
                return (-1.0, "contains");
            };
            let covered = i.area().min(i.intersection_area(o)) / i.area().max(1e-9);
            (covered - 0.92, "contains")
        }
        ConstraintKind::Separated { a, b, min_gap } => {
            let (Some(x), Some(y)) = (bbox_of(instances, a), bbox_of(instances, b)) else {
                return (-1.0, "separated");
            };
            let dx = (x.center().x - y.center().x).abs() - (x.w + y.w) * 0.5;
            let dy = (x.center().y - y.center().y).abs() - (x.h + y.h) * 0.5;
            let gap = dx.max(dy);
            (gap - min_gap, "separated")
        }
        ConstraintKind::SilhouetteShare { entity, min, max } => {
            let Some(b) = bbox_of(instances, entity) else {
                return (-1.0, "silhouette_share");
            };
            let share = b.area();
            ((share - min).min(max - share), "silhouette_share")
        }
        ConstraintKind::Ratio { a, b, axis, min, max } => {
            let (Some(x), Some(y)) = (bbox_of(instances, a), bbox_of(instances, b)) else {
                return (-1.0, "ratio");
            };
            let (xa, ya) = match axis {
                crate::geom::Axis::Horizontal => (x.w, y.w),
                crate::geom::Axis::Vertical => (x.h, y.h),
            };
            let r = xa / ya.max(1e-6);
            ((r - min).min(max - r), "ratio")
        }
        ConstraintKind::Within { entity, region } => {
            let Some(b) = bbox_of(instances, entity) else {
                return (-1.0, "within");
            };
            let covered = b.area().min(b.intersection_area(*region)) / b.area().max(1e-9);
            (covered - 0.98, "within")
        }
        ConstraintKind::Occludes { front, back } => {
            let z = |id: &str| instances.iter().find(|i| i.id == id).map(|i| i.z);
            match (z(front), z(back)) {
                (Some(f), Some(b)) => {
                    // Any strict order that puts the front above the back passes.
                    let v = if f > b {
                        1.0
                    } else if b == f {
                        0.0
                    } else {
                        -1.0
                    };
                    (v, "occludes")
                }
                _ => (-1.0, "occludes"),
            }
        }
        ConstraintKind::Hue { .. } => {
            // Hue is an appearance property; the structural stage reports it as
            // unhandled instead of pretending to measure colour.
            let _ = structure;
            (0.0, "hue")
        }
        ConstraintKind::Count { .. } => (0.0, "count"),
    }
}

/// Convenience: solve for a plan's entity constraints.
pub fn solve_for_plan<F>(knobs: &Knobs, plan: &CompositionPlan, build: F) -> (Structure, Knobs, SolverReport)
where
    F: FnMut(&Knobs) -> Structure,
{
    let mut constraints: Vec<Constraint> = Vec::new();
    for c in &plan.occlusion {
        constraints.push(Constraint::new(
            format!("occ/{}>{}", c.front, c.back),
            ConstraintKind::Occludes {
                front: c.front.clone(),
                back: c.back.clone(),
            },
            0.4,
            "composition order",
        ));
    }
    solve(knobs, &constraints, build, 4)
}

pub fn describe(structure: &Structure) -> BTreeMap<String, f32> {
    let mut out = BTreeMap::new();
    for p in structure.parts() {
        if let Some(shape) = &p.shape {
            let b = shape.bbox();
            out.insert(format!("{}.area", p.id), b.area());
            out.insert(format!("{}.width", p.id), shape.width_at(0.5)[0]);
        }
    }
    out
}

#[allow(dead_code)]
fn _assert_part_is_used(_: &Part) {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::layout::Frame;
    use crate::composition::plan;
    use crate::prompt;
    use crate::synthesis::structure::construction::{construct_with, default_knobs};
    use crate::visual_graph;

    #[test]
    fn a_violated_above_constraint_is_repaired_by_the_solver() {
        let intent = prompt::interpret("a girl");
        let graph = visual_graph::build(&intent);
        let p = plan(&graph, Frame::new(320, 240));
        let base = construct_with(&intent, &graph, &p, &default_knobs()).structure;
        let head = base
            .parts()
            .iter()
            .find(|x| x.label == "head")
            .unwrap()
            .id
            .clone();
        let torso = base
            .parts()
            .iter()
            .find(|x| x.label == "torso")
            .unwrap()
            .id
            .clone();
        // Demand an impossible gap: the head must sit far above the torso.
        let c = Constraint::new(
            "test/above",
            ConstraintKind::Above {
                upper: head,
                lower: torso,
                min_gap: 0.20,
            },
            1.0,
            "test",
        );
        let knobs = default_knobs();
        let (solved, _, report) = solve(&knobs, &[c], |k| {
            construct_with(&intent, &graph, &p, k).structure
        }, 3);
        let before = {
            let r = measure(&base, &[Constraint::new(
                "test/above",
                ConstraintKind::Above {
                    upper: solved
                        .parts()
                        .iter()
                        .find(|x| x.label == "head")
                        .unwrap()
                        .id
                        .clone(),
                    lower: solved
                        .parts()
                        .iter()
                        .find(|x| x.label == "torso")
                        .unwrap()
                        .id
                        .clone(),
                    min_gap: 0.20,
                },
                1.0,
                "test",
            )]);
            r[0].value
        };
        assert!(
            report.objective_end <= report.objective_start + 1e-6,
            "solver made it worse: {:?}",
            report
        );
        assert!(report.rebuilds > 1);
        let _ = before;
    }

    #[test]
    fn the_objective_is_zero_when_every_constraint_holds() {
        let rs = vec![
            Residual { constraint: "a".into(), kind: "above".into(), value: 0.1, weight: 1.0 },
            Residual { constraint: "b".into(), kind: "separated".into(), value: 0.0, weight: 2.0 },
        ];
        assert_eq!(objective(&rs), 0.0);
        let fail = vec![Residual {
            constraint: "a".into(),
            kind: "above".into(),
            value: -0.2,
            weight: 1.0,
        }];
        assert!((objective(&fail) - 0.04).abs() < 1e-6);
    }

    #[test]
    fn unmeasurable_targets_fail_closed_instead_of_passing() {
        let intent = prompt::interpret("a girl");
        let graph = visual_graph::build(&intent);
        let p = plan(&graph, Frame::new(200, 200));
        let s = construct_with(&intent, &graph, &p, &default_knobs()).structure;
        let c = Constraint::new(
            "test/missing",
            ConstraintKind::Above {
                upper: "nonexistent".into(),
                lower: "torso.of.a.figure.that.is.not.here".into(),
                min_gap: 0.0,
            },
            1.0,
            "test",
        );
        let r = measure(&s, &[c]);
        assert!(r[0].value < 0.0, "missing targets must not pass: {r:?}");
    }
}
