//! Composition planning: candidate layouts, chosen by explicit criteria.
//!
//! Allocation is a single pass over the graph in parent-first order, because a
//! child's region is derived from its parent's. Entities whose parent could not
//! be placed are reported rather than dropped silently.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::prompt::Category;
use crate::visual_graph::{child_region, Entity, VisualGraph};

use super::evaluation::{score, PlanScore};
use super::layout::{anchors, figure_region, head_region, torso_region, Anchor, Frame};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Placement {
    pub id: String,
    pub region: Rect,
    /// Paint order. Higher covers lower where they overlap.
    pub z: i16,
    /// The figure scale this placement was computed under.
    pub scale: f32,
    /// Radians. Reserved for the structure stage; the planner only ever proposes
    /// small values, and a figure is never rotated by the planner itself.
    pub rotation: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Occlusion {
    pub front: String,
    pub back: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompositionPlan {
    pub frame: Frame,
    pub placements: Vec<Placement>,
    pub occlusion: Vec<Occlusion>,
    /// Descending visual weight: the first entry is what the eye must land on.
    pub focal: Vec<String>,
    pub candidates: usize,
    pub chosen: usize,
    pub score: PlanScore,
    pub notes: Vec<String>,
}

impl CompositionPlan {
    pub fn placement(&self, id: &str) -> Option<&Placement> {
        self.placements.iter().find(|p| p.id == id)
    }

    pub fn region(&self, id: &str) -> Option<Rect> {
        self.placement(id).map(|p| p.region)
    }
}

pub fn plan(graph: &VisualGraph, frame: Frame) -> CompositionPlan {
    let candidates = anchors(graph.framing);
    let mut best: Option<(PlanScore, usize, Vec<Placement>)> = None;

    for (i, anchor) in candidates.iter().enumerate() {
        let placements = allocate(graph, frame, *anchor);
        let s = score(graph, &placements);
        let better = match &best {
            None => true,
            Some((b, _, _)) => s.total > b.total + 1e-6,
        };
        if better {
            best = Some((s, i, placements));
        }
    }

    let (score, chosen, placements) = match best {
        Some(v) => v,
        None => (PlanScore::default(), 0, Vec::new()),
    };

    let occlusion = occlusions(graph, &placements);
    let focal = focal_order(graph);
    let mut notes = vec![format!(
        "{} candidate layout(s) evaluated; chose #{}",
        candidates.len(),
        chosen
    )];
    if placements.len() < graph.entities.len() {
        notes.push(format!(
            "placed {} of {} entities; the rest had no placeable parent",
            placements.len(),
            graph.entities.len()
        ));
    }

    CompositionPlan {
        frame,
        placements,
        occlusion,
        focal,
        candidates: candidates.len(),
        chosen,
        score,
        notes,
    }
}

fn allocate(graph: &VisualGraph, frame: Frame, anchor: Anchor) -> Vec<Placement> {
    let mut regions: BTreeMap<String, Rect> = BTreeMap::new();
    let mut out: Vec<Placement> = Vec::new();
    let aspect = frame.aspect();

    if let Some(env) = graph.environment() {
        let r = frame.unit();
        regions.insert(env.id.clone(), r);
        out.push(Placement {
            id: env.id.clone(),
            region: r,
            z: env.depth,
            scale: 1.0,
            rotation: 0.0,
        });
    }

    let figures = graph.figures();
    let n = figures.len().max(1) as f32;
    for (i, f) in figures.iter().enumerate() {
        // With two figures the pair is offset about the anchor; one figure sits
        // exactly on it.
        let dx = if n > 1.0 {
            (i as f32 - (n - 1.0) * 0.5) * 0.34 / aspect.max(0.5)
        } else {
            0.0
        };
        let r = figure_region(
            frame,
            graph.framing,
            Anchor::new(anchor.x + dx, anchor.scale),
            n as u8,
        );
        regions.insert(f.id.clone(), r);
        out.push(Placement {
            id: f.id.clone(),
            region: r,
            z: f.depth,
            scale: anchor.scale,
            rotation: 0.0,
        });
    }

    let mut pending: Vec<&Entity> = graph
        .entities
        .iter()
        .filter(|e| !regions.contains_key(&e.id))
        .collect();

    let mut rounds = 0;
    while !pending.is_empty() && rounds < 8 {
        rounds += 1;
        let before = pending.len();
        let mut next: Vec<&Entity> = Vec::new();
        for e in pending {
            let parent = e.parent.as_deref().unwrap_or_default();
            // A parentless non-figure is a standalone object: it sits in the
            // subject band of the frame rather than being left unplaced.
            if parent.is_empty() {
                let r = Rect::from_center(
                    crate::geom::Vec2::new(anchor.x, 0.56),
                    0.34 / aspect.max(0.2),
                    0.30,
                )
                .confine();
                regions.insert(e.id.clone(), r);
                out.push(Placement {
                    id: e.id.clone(),
                    region: r,
                    z: e.depth,
                    scale: anchor.scale,
                    rotation: 0.0,
                });
                continue;
            }
            let Some(parent_region) = regions.get(parent).copied() else {
                next.push(e);
                continue;
            };
            let r = place(graph, e, parent_region, frame, aspect);
            regions.insert(e.id.clone(), r);
            out.push(Placement {
                id: e.id.clone(),
                region: r,
                z: e.depth,
                scale: anchor.scale,
                rotation: 0.0,
            });
        }
        pending = next;
        if pending.len() == before {
            break;
        }
    }

    out
}

fn place(graph: &VisualGraph, e: &Entity, parent: Rect, frame: Frame, aspect: f32) -> Rect {
    // `confine`, not `clamp`: a region that reaches past the top margin is moved
    // down, not reduced to nothing. A ponytail whose region is clipped away is a
    // ponytail the raster stage can never draw.
    if e.implied && e.label == "head" {
        return head_region(parent, graph.framing, frame).confine();
    }
    if e.implied && e.label == "torso" {
        let head = head_region(parent, graph.framing, frame);
        return torso_region(parent, head).confine();
    }
    // `child_region` works in the parent's normalised space; the aspect
    // correction is already in the parent's own proportions.
    let _ = aspect;
    child_region(&e.label, e.category, parent).confine()
}

fn occlusions(graph: &VisualGraph, placements: &[Placement]) -> Vec<Occlusion> {
    let mut out: Vec<Occlusion> = Vec::new();
    for a in placements {
        for b in placements {
            if a.id == b.id || a.z <= b.z {
                continue;
            }
            let smaller = a.region.area().min(b.region.area());
            if smaller <= 0.0 {
                continue;
            }
            let cover = a.region.intersection_area(b.region) / smaller;
            // Tiny overlaps are not occlusions; they are rounding.
            if cover > 0.02 {
                out.push(Occlusion {
                    front: a.id.clone(),
                    back: b.id.clone(),
                });
            }
        }
    }
    let _ = graph;
    out
}

fn focal_order(graph: &VisualGraph) -> Vec<String> {
    let mut v: Vec<&Entity> = graph.entities.iter().collect();
    v.sort_by(|a, b| {
        b.importance
            .partial_cmp(&a.importance)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.id.cmp(&b.id))
    });
    // The graph's declared focus always leads, whatever its importance weight:
    // the head of a figure outranks the figure even if the figure scored higher.
    let mut ids: Vec<String> = v
        .into_iter()
        .filter(|e| e.category != Category::Environment)
        .map(|e| e.id.clone())
        .collect();
    if let Some(f) = &graph.focus {
        ids.retain(|id| id != f);
        ids.insert(0, f.clone());
    }
    ids
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;
    use crate::visual_graph;

    fn anime_girl() -> VisualGraph {
        visual_graph::build(&prompt::interpret(
            "brown-skinned anime girl, long hair in a high ponytail, large red bow, \
             city street at dusk, dynamic pose",
        ))
    }

    #[test]
    fn the_plan_places_the_head_above_the_torso() {
        let g = anime_girl();
        let p = plan(&g, Frame::new(832, 1216));
        let head = p.region("char-1/head").unwrap();
        let torso = p.region("char-1/torso").unwrap();
        // The torso starts below the head's centre and overlaps its chin, which
        // is where a neck is. Asking for a strict gap would put a hole there.
        assert!(head.center().y < torso.y, "head {head:?} torso {torso:?}");
        assert!(head.bottom() > torso.y);
        assert!(head.y >= 0.0);
    }

    #[test]
    fn every_entity_in_the_graph_gets_a_placement() {
        let g = anime_girl();
        let p = plan(&g, Frame::new(832, 1216));
        assert_eq!(p.placements.len(), g.entities.len());
        for e in &g.entities {
            assert!(p.placement(&e.id).is_some(), "no placement for {}", e.id);
        }
    }

    #[test]
    fn the_planner_tests_several_layouts_and_records_which_it_kept() {
        let g = anime_girl();
        let p = plan(&g, Frame::new(832, 1216));
        assert_eq!(p.candidates, 3);
        assert!(p.chosen < p.candidates);
        assert!(p.score.total > 0.0);
    }

    #[test]
    fn planning_is_deterministic() {
        let g = anime_girl();
        let a = plan(&g, Frame::new(832, 1216));
        let b = plan(&g, Frame::new(832, 1216));
        assert_eq!(a, b);
    }

    #[test]
    fn a_close_up_fills_more_of_the_frame_than_a_wide_shot() {
        let mut g = anime_girl();
        let close = plan(&g, Frame::new(832, 1216));
        g.framing = crate::prompt::Framing::Wide;
        let wide = plan(&g, Frame::new(832, 1216));
        let a = close.region("char-1").unwrap().area();
        let b = wide.region("char-1").unwrap().area();
        assert!(a > b, "close {a} wide {b}");
    }

    #[test]
    fn the_focal_list_starts_with_the_head() {
        let g = anime_girl();
        let p = plan(&g, Frame::new(832, 1216));
        assert_eq!(p.focal.first().map(String::as_str), Some("char-1/head"));
    }

    #[test]
    fn a_still_life_is_placed_without_a_figure() {
        let g = visual_graph::build(&prompt::interpret("a ceramic mug on a wooden desk"));
        let p = plan(&g, Frame::new(832, 832));
        assert_eq!(p.placements.len(), g.entities.len());
        assert!(p.score.total > 0.0);
    }

    #[test]
    fn an_accessory_occludes_what_it_rides_on() {
        let g = anime_girl();
        let p = plan(&g, Frame::new(832, 1216));
        let found = p
            .occlusion
            .iter()
            .any(|o| o.front == "char-1/bow" && o.back == "char-1/ponytail");
        assert!(found, "occlusions: {:?}", p.occlusion);
    }
}
