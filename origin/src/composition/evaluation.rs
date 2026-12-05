//! Plan evaluation.
//!
//! Four criteria, each computed from placements and the graph, each reported
//! separately. The total exists only to rank candidates produced by the same
//! planner in the same frame — it is not a measure of image quality and must
//! never be presented as one.
//!
//! | criterion   | question                                                 |
//! |-------------|----------------------------------------------------------|
//! | `centred`   | is the figure balanced about the frame axis?             |
//! | `fill`      | does the figure occupy a deliberate share of the frame?  |
//! | `headroom`  | is the head near the top margin the framing asked for?   |
//! | `separation`| does the focal entity read clear of what is beside it?   |

use serde::{Deserialize, Serialize};

use crate::prompt::Category;
use crate::visual_graph::VisualGraph;

use super::planner::Placement;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlanScore {
    pub centred: f32,
    pub fill: f32,
    pub headroom: f32,
    pub separation: f32,
    pub total: f32,
}

pub fn score(graph: &VisualGraph, placements: &[Placement]) -> PlanScore {
    if placements.is_empty() {
        return PlanScore::default();
    }

    let figures: Vec<&Placement> = placements
        .iter()
        .filter(|p| {
            graph
                .get(&p.id)
                .map(|e| e.is_figure())
                .unwrap_or(false)
        })
        .collect();

    if figures.is_empty() {
        // An environment-only frame has no figure to balance; it is scored on
        // what can be judged, and the missing criteria are neutral rather than
        // silently perfect.
        return PlanScore {
            centred: 0.5,
            fill: 0.5,
            headroom: 0.5,
            separation: 0.5,
            total: 0.5,
        };
    }

    let n = figures.len() as f32;
    let dx = figures
        .iter()
        .map(|p| (p.region.center().x - 0.5).abs())
        .sum::<f32>()
        / n;
    let centred = (1.0 - dx * 2.0).clamp(0.0, 1.0);

    // 0.30 of the frame for a single figure is the target: any smaller and the
    // subject is a sticker, any larger and the environment has nowhere to live.
    let area: f32 = figures.iter().map(|p| p.region.area()).sum();
    let target = 0.30 * if n > 1.0 { 1.6 } else { 1.0 };
    let fill = (1.0 - ((area - target).abs() / target.max(1e-3))).clamp(0.0, 1.0);

    let top = figures
        .iter()
        .map(|p| p.region.y)
        .fold(f32::MAX, f32::min);
    let want = graph.framing.head_at();
    let headroom = (1.0 - ((top - want).abs() / 0.12)).clamp(0.0, 1.0);

    let separation = match graph
        .focus
        .as_ref()
        .and_then(|f| placements.iter().find(|p| &p.id == f))
    {
        Some(focal) => {
            let mut worst = 0.0f32;
            for p in placements {
                if p.id == focal.id {
                    continue;
                }
                let Some(e) = graph.get(&p.id) else {
                    continue;
                };
                // Ancestors and descendants are supposed to overlap the focal
                // entity, and hair is supposed to frame the face. Neither is a
                // readability failure.
                if e.category == Category::Environment
                    || e.category == Category::Hair
                    || e.implied
                    || related(graph, &focal.id, &p.id)
                {
                    continue;
                }
                let mutual = p
                    .region
                    .covered_by(focal.region)
                    .min(focal.region.covered_by(p.region));
                worst = worst.max(mutual);
            }
            (1.0 - worst).clamp(0.0, 1.0)
        }
        None => 0.5,
    };

    let total = 0.30 * centred + 0.25 * fill + 0.20 * headroom + 0.25 * separation;

    PlanScore {
        centred,
        fill,
        headroom,
        separation,
        total,
    }
}

fn related(graph: &VisualGraph, a: &str, b: &str) -> bool {
    fn ancestors(graph: &VisualGraph, id: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut cursor = graph.get(id).and_then(|e| e.parent.clone());
        while let Some(c) = cursor {
            out.push(c.clone());
            cursor = graph.get(&c).and_then(|e| e.parent.clone());
        }
        out
    }
    ancestors(graph, a).iter().any(|x| x == b) || ancestors(graph, b).iter().any(|x| x == a)
}
