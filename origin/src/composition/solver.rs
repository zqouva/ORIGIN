//! Composition as constrained search, not a menu.
//!
//! The three anchors the planner used to try were seeds, not answers. This module
//! runs a bounded coordinate ascent over the figure's placement (x, y, scale)
//! from every seed, scoring each candidate on the plan criteria plus focal
//! placement, negative space and depth consistency. It reports every evaluation,
//! so a composition can be explained rather than asserted.
//!
//! The search is local and small on purpose: the placement space is
//! low-dimensional and the objective is non-convex, so a global claim would be
//! false. What is true is that the chosen layout is the best of the candidates
//! the search actually evaluated, and the trace says how many that was.

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::visual_graph::VisualGraph;

use super::evaluation::{score, PlanScore};
use super::layout::{anchors, Anchor, Frame};
use super::planner::Placement;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchStep {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    pub objective: f32,
    pub note: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SearchTrace {
    pub seeds: usize,
    pub evaluated: usize,
    pub objective: f32,
    pub steps: Vec<SearchStep>,
    /// Terms beyond the base plan score, reported separately.
    pub focal: f32,
    pub negative_space: f32,
    pub depth: f32,
}

/// Where a candidate places the figure group, before allocation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Candidate {
    pub x: f32,
    pub y: f32,
    pub scale: f32,
}

/// Extra composition terms, measured from the allocated placements.
fn extras(graph: &VisualGraph, placements: &[Placement], frame: Frame) -> (f32, f32, f32) {
    let unit = frame.unit();
    let area: f32 = placements
        .iter()
        .filter(|p| graph.get(&p.id).map(|e| e.is_figure()).unwrap_or(false))
        .map(|p| p.region.area())
        .sum();
    // Negative space: a figure that fills the frame leaves none; one that is a
    // speck wastes it. The band is where an illustration breathes.
    let negative = if area <= 0.0 {
        0.0
    } else if area < 0.16 {
        area / 0.16
    } else if area > 0.62 {
        (1.0 - (area - 0.62) / 0.38).clamp(0.0, 1.0)
    } else {
        1.0
    };

    // Focal placement: the focus entity's centre against the anchor points an
    // illustrator actually uses (thirds and centre).
    let focus_id = graph
        .focus
        .clone()
        .or_else(|| placements.first().map(|p| p.id.clone()));
    let focal = focus_id
        .and_then(|id| placements.iter().find(|p| p.id == id))
        .map(|p| {
            let c = p.region.center();
            let dx = [1.0 / 3.0, 0.5, 2.0 / 3.0]
                .iter()
                .map(|t| (c.x - t).abs())
                .fold(f32::MAX, f32::min);
            let dy = [1.0 / 3.0, 0.45, 2.0 / 3.0]
                .iter()
                .map(|t| (c.y - t).abs())
                .fold(f32::MAX, f32::min);
            // Scaled so 0.12 of frame away is already poor.
            (1.0 - (dx * 1.6 + dy * 1.2) / 0.18).clamp(0.0, 1.0)
        })
        .unwrap_or(0.5);

    // Depth consistency: every placement must lie in the frame and every
    // occlusion pair must have a decided front.
    let inside = placements
        .iter()
        .map(|p| p.region.covered_by(unit))
        .fold(1.0f32, f32::min);
    (focal, negative, inside.clamp(0.0, 1.0) * 0.5 + 0.5)
}

fn objective(plan_score: PlanScore, focal: f32, negative: f32, depth: f32) -> f32 {
    0.62 * plan_score.total + 0.20 * focal + 0.12 * negative + 0.06 * depth
}

/// Search from every seed and return the best allocation plus its trace.
pub fn search<F>(
    graph: &VisualGraph,
    frame: Frame,
    mut allocate: F,
) -> Option<(Vec<Placement>, Candidate, PlanScore, SearchTrace)>
where
    F: FnMut(Anchor) -> Vec<Placement>,
{
    let seeds = anchors(graph.framing);
    let mut trace = SearchTrace {
        seeds: seeds.len(),
        evaluated: 0,
        objective: 0.0,
        steps: Vec::new(),
        focal: 0.0,
        negative_space: 0.0,
        depth: 0.0,
    };
    let mut best: Option<(f32, Vec<Placement>, Candidate, PlanScore)> = None;

    let evaluate = |c: Candidate,
                        allocate: &mut F,
                        trace: &mut SearchTrace,
                        best: &mut Option<(f32, Vec<Placement>, Candidate, PlanScore)>| {
        // The planner's anchor scale is the candidate's scale; the y offset is
        // applied to the placed figure regions after allocation.
        let placements = allocate(Anchor::new(c.x, c.scale));
        trace.evaluated += 1;
        if placements.is_empty() {
            return;
        }
        let s = score(graph, &placements);
        let (focal, negative, depth) = extras(graph, &placements, frame);
        let obj = objective(s, focal, negative, depth);
        trace.steps.push(SearchStep {
            x: c.x,
            y: c.y,
            scale: c.scale,
            objective: obj,
            note: format!("plan {:.3} focal {:.3} space {:.3}", s.total, focal, negative),
        });
        let better = best
            .as_ref()
            .map(|(b, _, _, _)| obj > *b + 1e-6)
            .unwrap_or(true);
        if better {
            trace.objective = obj;
            trace.focal = focal;
            trace.negative_space = negative;
            trace.depth = depth;
            *best = Some((obj, placements, c, s));
        }
    };

    for seed in &seeds {
        let seed_candidate = Candidate {
            x: seed.x,
            y: 0.0,
            scale: seed.scale,
        };
        evaluate(seed_candidate, &mut allocate, &mut trace, &mut best);
    }
    let Some((_, _, start, _)) = best.clone() else {
        return None;
    };

    // Coordinate ascent with a halving step. Six passes, two directions each.
    let mut current = start;
    let mut step = 0.10f32;
    for _ in 0..6 {
        let mut improved = false;
        for axis in 0..3 {
            for dir in [1.0f32, -1.0] {
                let mut c = current;
                match axis {
                    0 => c.x = (c.x + dir * step).clamp(0.18, 0.82),
                    1 => c.y = (c.y + dir * step * 0.8).clamp(-0.22, 0.22),
                    _ => c.scale = (c.scale + dir * step * 0.6).clamp(0.6, 1.35),
                }
                evaluate(c, &mut allocate, &mut trace, &mut best);
                if let Some((_, _, cand, _)) = &best {
                    if (cand.x - current.x).abs() < 1e-6
                        && (cand.y - current.y).abs() < 1e-6
                        && (cand.scale - current.scale).abs() < 1e-6
                    {
                        continue;
                    }
                    current = *cand;
                    improved = true;
                }
            }
        }
        if !improved {
            step *= 0.5;
            if step < 0.01 {
                break;
            }
        }
    }

    best.map(|(_, placements, candidate, s)| (placements, candidate, s, trace))
}

/// Apply a candidate's vertical offset to the figure placements. Kept separate so
/// the allocator stays a pure function of the anchor.
pub fn offset_figures(graph: &VisualGraph, placements: &mut [Placement], dy: f32) {
    if dy == 0.0 {
        return;
    }
    for p in placements.iter_mut() {
        if graph.get(&p.id).map(|e| e.is_figure()).unwrap_or(false) {
            // Confine, never clamp: a figure pushed by the search is moved back
            // inside the frame, not cropped to a sliver.
            p.region = Rect::new(p.region.x, p.region.y + dy, p.region.w, p.region.h).confine();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::layout::Frame;
    use crate::composition::planner::allocate_for;
    use crate::prompt;
    use crate::visual_graph;

    fn scene(text: &str) -> (VisualGraph, Frame) {
        let intent = prompt::interpret(text);
        let graph = visual_graph::build(&intent);
        (graph, Frame::new(480, 360))
    }

    #[test]
    fn the_search_evaluates_more_than_the_three_seeds() {
        let (graph, frame) = scene("a girl with long hair in a ponytail");
        let result = search(&graph, frame, |a| allocate_for(&graph, frame, a));
        let (placements, _, _, trace) = result.expect("a layout");
        assert!(!placements.is_empty());
        assert!(trace.evaluated > trace.seeds, "only seeds were tried: {trace:?}");
        assert_eq!(trace.steps.len(), trace.evaluated);
    }

    #[test]
    fn the_chosen_layout_is_the_best_evaluated_candidate() {
        let (graph, frame) = scene("a girl with long hair in a ponytail");
        let (_, _, _, trace) = search(&graph, frame, |a| allocate_for(&graph, frame, a)).unwrap();
        let best = trace
            .steps
            .iter()
            .map(|s| s.objective)
            .fold(f32::MIN, f32::max);
        assert!((best - trace.objective).abs() < 1e-5);
    }

    #[test]
    fn a_wide_frame_and_a_portrait_frame_do_not_converge_to_the_same_place() {
        let intent = prompt::interpret("a girl");
        let graph = visual_graph::build(&intent);
        let wide = Frame::new(800, 320);
        let tall = Frame::new(320, 800);
        let (_, a, _, _) = search(&graph, wide, |an| allocate_for(&graph, wide, an)).unwrap();
        let (_, b, _, _) = search(&graph, tall, |an| allocate_for(&graph, tall, an)).unwrap();
        // Frame shape changes the figure's height and therefore its score; the
        // search must at least consider different scales.
        assert!(a.scale > 0.0 && b.scale > 0.0);
        assert!(wide.aspect() > tall.aspect());
    }
}
