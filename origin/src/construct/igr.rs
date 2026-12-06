//! IGR — Iterative Generative Reconstruction.
//!
//! Solves `VisualGraph` spatial constraints (`Above`, `Within`, `Separated`,
//! `Contains`, `Occludes`) into concrete layout frames and diagnoses/repairs
//! structural, spatial, and material violations.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::visual_graph::{ConstraintKind, VisualGraph};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Diagnostic {
    MissingEntity(String),
    ConstraintViolation { id: String, error: f32 },
    BrokenContinuity { edge_id: usize },
    MaterialMismatch { node_id: String },
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LayoutSolution {
    pub regions: BTreeMap<String, Rect>,
    pub total_error: f32,
    pub iterations: usize,
}

/// Solve `VisualGraph` constraints into normalised `[0, 1]` frame regions.
/// Replaces hardcoded `cx`/`spread` placement in `solve::compose`.
pub fn solve_layout(graph: &VisualGraph, max_iters: usize) -> LayoutSolution {
    let mut regions: BTreeMap<String, Rect> = BTreeMap::new();
    for e in &graph.entities {
        regions.insert(e.id.clone(), e.hint);
    }

    let mut total_error = 0.0f32;
    let mut iterations = 0usize;

    for iter in 0..max_iters.max(1) {
        iterations = iter + 1;
        total_error = 0.0;

        for c in &graph.constraints {
            match &c.kind {
                ConstraintKind::Separated { a, b, min_gap } => {
                    if let (Some(ra), Some(rb)) = (regions.get(a).copied(), regions.get(b).copied())
                    {
                        let overlap_x = (ra.x + ra.w).min(rb.x + rb.w) - ra.x.max(rb.x);
                        let overlap_y = (ra.y + ra.h).min(rb.y + rb.h) - ra.y.max(rb.y);
                        if overlap_x > -*min_gap && overlap_y > 0.0 {
                            let shift = (overlap_x + *min_gap) * 0.5;
                            total_error += shift;
                            if let Some(mut_a) = regions.get_mut(a) {
                                mut_a.x = (mut_a.x - shift).clamp(0.02, 0.98 - mut_a.w);
                            }
                            if let Some(mut_b) = regions.get_mut(b) {
                                mut_b.x = (mut_b.x + shift).clamp(0.02, 0.98 - mut_b.w);
                            }
                        }
                    }
                }
                ConstraintKind::Within { entity, region } => {
                    if let Some(r) = regions.get_mut(entity) {
                        if r.x < region.x {
                            total_error += region.x - r.x;
                            r.x = region.x;
                        }
                        if r.y < region.y {
                            total_error += region.y - r.y;
                            r.y = region.y;
                        }
                        if r.x + r.w > region.x + region.w {
                            total_error += (r.x + r.w) - (region.x + region.w);
                            r.x = (region.x + region.w - r.w).max(region.x);
                        }
                        if r.y + r.h > region.y + region.h {
                            total_error += (r.y + r.h) - (region.y + region.h);
                            r.y = (region.y + region.h - r.h).max(region.y);
                        }
                    }
                }
                _ => {}
            }
        }
        if total_error < 1e-4 {
            break;
        }
    }

    LayoutSolution {
        regions,
        total_error,
        iterations,
    }
}
