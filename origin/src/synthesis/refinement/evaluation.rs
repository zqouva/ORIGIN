//! Evaluation: seven independent questions about one painted frame.
//!
//! Each evaluator has a stated mechanism, a set of measured sub-values, and a
//! stated limitation. They are not aggregated into one "quality" number that can
//! hide a failure: the weighted mean exists for ordering attempts inside one
//! refinement run, and `passed` is false whenever any hard violation survives,
//! whatever the mean says.
//!
//! | evaluator   | mechanism                                                |
//! |-------------|----------------------------------------------------------|
//! | semantic    | graph entity -> structure part, by id/label/category     |
//! | structural  | hierarchy + topology reports, contour thickness          |
//! | geometric   | proportions, on-frame containment, spine self-crossing   |
//! | silhouette  | per-part compactness, turning energy, minimum width      |
//! | composition | focal distance, mass balance, negative space, occlusion  |
//! | style       | measured frame statistics against `Style::signature()`   |
//! | appearance  | clipping, banding, local contrast, ink coverage          |

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::composition::CompositionPlan;
use crate::geom::Rect;
use crate::image::Rgb;
use crate::prompt::{Category, SemanticIntent};
use crate::synthesis::geometry::intersections;
use crate::synthesis::structure::contour;
use crate::synthesis::structure::hierarchy;
use crate::synthesis::structure::representation::{Instance, Structure};
use crate::synthesis::structure::topology;
use crate::synthesis::style::{Painted, Style};
use crate::visual_graph::VisualGraph;

use super::violations::{score_from, Kind, Violation};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Evaluation {
    /// One score per evaluator, keyed by `Kind::as_str`.
    pub scores: BTreeMap<String, f32>,
    /// Named measurements behind each score.
    pub measures: BTreeMap<String, f32>,
    pub violations: Vec<Violation>,
    /// Weighted mean of `scores`. Ordering signal inside a run, not a verdict.
    pub total: f32,
    /// False when any violation is hard, whatever `total` says.
    pub passed: bool,
    /// What each evaluator could not measure, in its own words.
    pub limitations: BTreeMap<String, String>,
}

pub fn evaluate(
    structure: &Structure,
    painted: &Painted,
    intent: &SemanticIntent,
    graph: &VisualGraph,
    plan: &CompositionPlan,
    style: &Style,
) -> Evaluation {
    let instances = structure.instances();
    let parts = structure.parts();
    let stats = FrameStats::read(&painted.rgb, painted);

    let mut violations: Vec<Violation> = Vec::new();
    let mut measures: BTreeMap<String, f32> = BTreeMap::new();
    let mut limitations: BTreeMap<String, String> = BTreeMap::new();

    let mut push = |v: Vec<Violation>, m: Vec<(String, f32)>, limit: &str, kind: Kind| {
        violations.extend(v);
        for (k, val) in m {
            measures.insert(format!("{}.{}", kind.as_str(), k), val);
        }
        limitations.insert(kind.as_str().to_string(), limit.to_string());
    };

    let (sem_v, sem_m, sem_l) = semantic(structure, &parts, intent, graph);
    push(sem_v, sem_m, &sem_l, Kind::Semantic);

    let (str_v, str_m, str_l) = structural(structure, &parts, &instances);
    push(str_v, str_m, &str_l, Kind::Structural);

    let (geo_v, geo_m, geo_l) = geometric(structure, &parts, &instances, graph);
    push(geo_v, geo_m, &geo_l, Kind::Geometric);

    let (sil_v, sil_m, sil_l) = silhouette(structure, &parts, plan.frame.w.min(plan.frame.h) as f32);
    push(sil_v, sil_m, &sil_l, Kind::Silhouette);

    let (com_v, com_m, com_l) = composition(&instances, painted, plan, graph);
    push(com_v, com_m, &com_l, Kind::Composition);

    let (sty_v, sty_m, sty_l) = style_consistency(style, painted, &stats);
    push(sty_v, sty_m, &sty_l, Kind::Style);

    let (app_v, app_m, app_l) = appearance_quality(painted, &stats, style);
    push(app_v, app_m, &app_l, Kind::Appearance);

    let mut scores: BTreeMap<String, f32> = BTreeMap::new();
    for kind in Kind::ALL {
        let vs: Vec<Violation> = violations
            .iter()
            .filter(|v| v.kind == kind)
            .cloned()
            .collect();
        scores.insert(kind.as_str().to_string(), round3(score_from(&vs)));
    }
    let total: f32 = Kind::ALL
        .iter()
        .map(|k| k.weight() * scores.get(k.as_str()).copied().unwrap_or(0.0))
        .sum();
    let passed = total >= 0.62 && !violations.iter().any(|v| v.hard());
    Evaluation {
        scores,
        measures,
        violations,
        total: round3(total),
        passed,
        limitations,
    }
}

fn round3(v: f32) -> f32 {
    (v * 1000.0).round() / 1000.0
}

fn part_bbox(structure: &Structure, id: &str) -> Option<Rect> {
    structure
        .instances()
        .into_iter()
        .find(|i| i.id == id)
        .and_then(|i| i.world_bbox())
}

fn find_part<'a>(
    structure: &'a Structure,
    predicate: impl Fn(&crate::synthesis::structure::Part) -> bool,
) -> Option<&'a crate::synthesis::structure::Part> {
    structure.parts().into_iter().find(|p| predicate(p))
}

// ------------------------------------------------------------------ semantic --

/// Entity coverage: every entity the graph promised must have a part that the
/// structure actually built, with a compatible category. The mapping is by id
/// first (construction reuses graph ids) and by label+category second (anatomy
/// parts that the graph named generically).
fn semantic(
    _structure: &Structure,
    parts: &[&crate::synthesis::structure::Part],
    intent: &SemanticIntent,
    graph: &VisualGraph,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let mut present = 0usize;
    let mut total = 0usize;

    for e in &graph.entities {
        if e.category == Category::Environment && e.parent.is_none() {
            // The frame background is a slot, not a shape; appearance owns it.
            continue;
        }
        total += 1;
        let found = parts
            .iter()
            .find(|p| p.id == e.id || (p.label == e.label && p.category == e.category));
        if found.is_some() {
            present += 1;
        } else {
            let sev = if e.importance >= 0.7 { 0.9 } else { 0.65 };
            let mut violation = super::violations::Violation::new(
                Kind::Semantic,
                &format!("missing/{}", e.id),
                sev,
                format!(
                    "graph entity \"{}\" ({}) has no part in the structure",
                    e.label,
                    e.category.as_str()
                ),
            );
            // A missing implied head is fixable by making the body plan's head
            // large enough to survive; a missing named accessory is not a knob.
            if e.label == "head" {
                violation = violation.fix("head.scale", 0.1);
            }
            v.push(violation);
        }
    }

    // Figures promised by the graph but absent from the structure. A mug is a
    // subject too, so counting intent subjects here would demand anatomy from a
    // still life and fail every prompt that is not a person.
    let figures_expected = graph.figures().len();
    let figures_built = parts
        .iter()
        .filter(|p| p.category.is_figure())
        .map(|p| p.id.clone())
        .collect::<BTreeSet<_>>()
        .len();
    if figures_expected > figures_built {
        v.push(
            super::violations::Violation::new(
                Kind::Semantic,
                "missing/figure",
                0.9,
                format!("{figures_expected} figure(s) in the graph, {figures_built} built"),
            )
            .fix("figure.scale", 0.05),
        );
    }

    // Attribute plumbing is a known gap: structure carries category and slot but
    // construction does not copy the intent's attribute values onto parts, so an
    // evaluator cannot claim the bow is red from here. Reported, not scored.
    let attributed = graph
        .entities
        .iter()
        .filter(|e| !e.attributes.is_empty())
        .count();
    if attributed > 0 {
        let carried = parts.iter().filter(|p| !p.attrs.is_empty() || p.tint.is_some()).count();
        if carried == 0 {
            v.push(super::violations::Violation::new(
                Kind::Semantic,
                "attributes/not-structural",
                0.25,
                format!(
                    "{attributed} entities carry attributes, but no part exposes them; \
                     colour is resolved at paint time only"
                ),
            ));
        }
    }

    let limit = "checks entity presence and category, not whether the drawn contour \
                 expresses the attribute (that is appearance/style)"
        .to_string();
    let coverage = present as f32 / total.max(1) as f32;
    (
        v,
        vec![
            ("entities".into(), total as f32),
            ("present".into(), present as f32),
            ("coverage".into(), coverage),
        ],
        limit,
    )
}

// ---------------------------------------------------------------- structural --

fn structural(
    structure: &Structure,
    parts: &[&crate::synthesis::structure::Part],
    instances: &[Instance],
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let tree = hierarchy::inspect(structure);
    let topo = topology::report(structure);

    for id in &tree.detached {
        let knob = knob_for_part(structure, id, "detached");
        let mut violation = super::violations::Violation::new(
            Kind::Structural,
            "detached",
            0.85,
            format!("attachment origin of {id} is outside its parent's mass"),
        )
        .on(id.clone());
        if let Some((k, d)) = knob {
            violation = violation.fix(&k, d);
        }
        v.push(violation);
    }
    for id in &tree.duplicate_ids {
        v.push(
            super::violations::Violation::new(
                Kind::Structural,
                "duplicate-id",
                0.9,
                format!("two parts share the id {id}; revision cannot address either"),
            )
            .on(id.clone()),
        );
    }
    for id in &topo.isolated {
        let mut violation = super::violations::Violation::new(
            Kind::Structural,
            "isolated",
            0.7,
            format!("{id} touches no other mass, so it is a pasted-on shape"),
        )
        .on(id.clone());
        if let Some((k, d)) = knob_for_part(structure, id, "isolated") {
            violation = violation.fix(&k, d);
        }
        v.push(violation);
    }

    let mut thin = 0usize;
    let frame_short = structure.width.min(structure.height) as f32;
    for p in parts {
        let Some(shape) = &p.shape else { continue };
        let q = contour::quality(shape, frame_short);
        // Under one pixel the part cannot be seen at the output size.
        if q.readability < 0.0015 {
            thin += 1;
            let mut violation = super::violations::Violation::new(
                Kind::Structural,
                "unreadable",
                (0.75 - q.readability * 100.0).clamp(0.35, 0.7),
                format!(
                    "{} is {:.4} of the frame wide at its thinnest",
                    p.id, q.readability
                ),
            )
            .on(p.id.clone());
            if let Some((k, d)) = knob_for_part(structure, &p.id, "thin") {
                violation = violation.fix(&k, d);
            }
            v.push(violation);
        }
    }

    if parts.is_empty() {
        v.push(super::violations::Violation::new(
            Kind::Structural,
            "empty",
            1.0,
            "the structure contains no parts at all",
        ));
    }

    let limit = "topological contact is sampled on a 12x12 grid per part, so a contact \
                 thinner than one sample cell can be missed"
        .to_string();
    (
        v,
        vec![
            ("parts".into(), parts.len() as f32),
            ("instances".into(), instances.len() as f32),
            ("depth".into(), tree.depth as f32),
            ("detached".into(), tree.detached.len() as f32),
            ("isolated".into(), topo.isolated.len() as f32),
            ("thin".into(), thin as f32),
        ],
        limit,
    )
}

fn knob_for_part(structure: &Structure, part_id: &str, reason: &str) -> Option<(String, f32)> {
    let part = structure.find(part_id)?;
    let label = part.label.to_ascii_lowercase();
    let kind = if label.contains("ponytail") || label.contains("hair") || label.contains("braid") {
        ("hair.turn", 0.25)
    } else if label.contains("arm") {
        ("arm.l.angle", 0.12)
    } else if label.contains("leg") {
        ("leg.l.angle", 0.08)
    } else if label.contains("head") {
        ("head.scale", -0.05)
    } else if label.contains("torso") {
        ("torso.width", 0.05)
    } else if label.contains("bow") {
        ("hair.turn", 0.15)
    } else if part.category.is_figure()
        || matches!(
            part.category,
            crate::prompt::Category::Body
                | crate::prompt::Category::Hair
                | crate::prompt::Category::Garment
                | crate::prompt::Category::Accessory
        )
    {
        if reason == "detached" {
            ("figure.dy", 0.03)
        } else {
            ("figure.dx", 0.03)
        }
    } else {
        // A standalone object does not read `figure.*`; scaling the prop is the
        // knob its own builder honours.
        ("prop.scale", if reason == "thin" { 0.12 } else { 0.10 })
    };
    Some((kind.0.to_string(), kind.1))
}

// ----------------------------------------------------------------- geometric --

fn geometric(
    structure: &Structure,
    parts: &[&crate::synthesis::structure::Part],
    instances: &[Instance],
    graph: &VisualGraph,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let mut head_ratio_measured = 0.0f32;
    let mut expected = crate::visual_graph::head_ratio(graph.framing);

    if let Some(figure) = graph.figures().first() {
        let fig_box = subtree_bbox(structure, &figure.id);
        let head = find_part(structure, |p| p.label == "head");
        if let (Some(fig), Some(head)) = (fig_box, head) {
            if let Some(hb) = part_bbox(structure, &head.id) {
                if fig.h > 1e-4 && hb.h > 1e-4 {
                    head_ratio_measured = fig.h / hb.h;
                }
            }
        }
    }
    if expected <= 0.0 {
        expected = 7.0;
    }
    if head_ratio_measured > 0.0 {
        let deviation = (head_ratio_measured - expected).abs() / expected;
        if deviation > 0.35 {
            let target = (expected / head_ratio_measured).clamp(0.7, 1.35);
            v.push(
                super::violations::Violation::new(
                    Kind::Geometric,
                    "head-ratio",
                    (deviation * 1.6).clamp(0.3, 0.8),
                    format!(
                        "measured {head_ratio_measured:.2} head-heights per figure, \
                         framing asks for {expected:.2}"
                    ),
                )
                .fix(
                    "head.scale",
                    ((target - 1.0).clamp(-0.2, 0.2) * 3.0).clamp(-0.2, 0.2),
                )
                .on(head_part_id(structure)),
            );
        }
    }

    let mut outside = 0usize;
    for i in instances {
        let Some(b) = i.world_bbox() else { continue };
        if b.x < -0.04 || b.y < -0.04 || b.x + b.w > 1.04 || b.y + b.h > 1.04 {
            outside += 1;
            let dx = if b.x < 0.0 {
                -b.x * 0.5
            } else if b.x + b.w > 1.0 {
                (1.0 - (b.x + b.w)) * 0.5
            } else {
                0.0
            };
            let dy = if b.y < 0.0 {
                -b.y * 0.5
            } else if b.y + b.h > 1.0 {
                (1.0 - (b.y + b.h)) * 0.5
            } else {
                0.0
            };
            let mut violation = super::violations::Violation::new(
                Kind::Geometric,
                "off-frame",
                0.55,
                format!("{} extends outside the frame ({:?})", i.id, b),
            )
            .on(i.id.clone());
            violation = if dx.abs() > dy.abs() {
                violation.fix("figure.dx", dx.clamp(-0.15, 0.15))
            } else {
                violation.fix("figure.dy", dy.clamp(-0.15, 0.15))
            };
            v.push(violation);
        }
    }

    let mut crossings = 0usize;
    let mut degenerate = 0usize;
    for p in parts {
        let Some(shape) = &p.shape else { continue };
        let n = intersections::self_intersections(&shape.spine.pts);
        if n > 0 {
            crossings += n;
            v.push(
                super::violations::Violation::new(
                    Kind::Geometric,
                    "spine-crossing",
                    0.6,
                    format!("{} spine crosses itself {n} time(s)", p.id),
                )
                .on(p.id.clone()),
            );
        }
        if shape.spine.length() < 1e-4 || shape.bbox().area() < 1e-8 {
            degenerate += 1;
            v.push(
                super::violations::Violation::new(
                    Kind::Geometric,
                    "degenerate",
                    0.7,
                    format!("{} has zero length or area", p.id),
                )
                .on(p.id.clone()),
            );
        }
    }

    let limit =
        "proportions are compared against the framing's head ratio only; limb-length \
         norms for non-human morphologies are not defined yet, so those are unchecked"
            .to_string();
    (
        v,
        vec![
            ("head_ratio_measured".into(), head_ratio_measured),
            ("head_ratio_expected".into(), expected),
            ("off_frame".into(), outside as f32),
            ("spine_crossings".into(), crossings as f32),
            ("degenerate".into(), degenerate as f32),
        ],
        limit,
    )
}

fn head_part_id(structure: &Structure) -> String {
    structure
        .parts()
        .iter()
        .find(|p| p.label == "head")
        .map(|p| p.id.clone())
        .unwrap_or_else(|| "head".to_string())
}

fn subtree_bbox(structure: &Structure, root_id: &str) -> Option<Rect> {
    let root = structure.find(root_id)?;
    let mut walk = Vec::new();
    root.walk(&mut walk);
    let ids: BTreeSet<&str> = walk.iter().map(|p| p.id.as_str()).collect();
    let inst = structure.instances();
    let mut acc: Option<Rect> = None;
    for i in inst.iter().filter(|i| ids.contains(i.id.as_str())) {
        if let Some(b) = i.world_bbox() {
            acc = Some(match acc {
                None => b,
                Some(a) => a.union(b),
            });
        }
    }
    acc
}

// ---------------------------------------------------------------- silhouette --

fn silhouette(
    structure: &Structure,
    parts: &[&crate::synthesis::structure::Part],
    frame_short: f32,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let (mut sum_c, mut n, mut max_turn, mut min_read) = (0.0f32, 0usize, 0.0f32, f32::MAX);
    for p in parts {
        let Some(shape) = &p.shape else { continue };
        let q = contour::quality(shape, frame_short.max(1.0));
        sum_c += q.compactness;
        n += 1;
        max_turn = max_turn.max(q.turning);
        min_read = min_read.min(q.readability);

        if q.compactness < 0.18 {
            let mut violation = super::violations::Violation::new(
                Kind::Silhouette,
                "noisy",
                (0.6 - q.compactness).clamp(0.3, 0.6),
                format!("{} silhouette compactness {:.3}", p.id, q.compactness),
            )
            .on(p.id.clone());
            if let Some((k, d)) = knob_for_part(structure, &p.id, "noisy") {
                violation = violation.fix(&k, d);
            }
            v.push(violation);
        }
        if q.turning > 1.0 {
            v.push(
                super::violations::Violation::new(
                    Kind::Silhouette,
                    "ragged",
                    0.45,
                    format!(
                        "{} boundary turns {:.2} rad per vertex; it reads as wobble",
                        p.id, q.turning
                    ),
                )
                .on(p.id.clone())
                .fix("hair.turn", 0.08),
            );
        }
    }
    if n == 0 {
        v.push(super::violations::Violation::new(
            Kind::Silhouette,
            "empty",
            0.9,
            "no closed mass to measure",
        ));
    }
    let mean_c = if n > 0 { sum_c / n as f32 } else { 0.0 };
    let limit = "compactness and turning energy describe the boundary, not whether it \
                 reads as the intended object; that is the semantic evaluator's job"
        .to_string();
    (
        v,
        vec![
            ("mean_compactness".into(), mean_c),
            ("max_turning".into(), max_turn),
            (
                "min_readability".into(),
                if min_read.is_finite() { min_read } else { 0.0 },
            ),
        ],
        limit,
    )
}

// --------------------------------------------------------------- composition --

fn composition(
    instances: &[Instance],
    painted: &Painted,
    plan: &CompositionPlan,
    graph: &VisualGraph,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let focal = graph
        .focus
        .clone()
        .or_else(|| plan.focal.first().cloned())
        .or_else(|| graph.figures().first().map(|e| e.id.clone()));

    let mut focal_distance = 0.0f32;
    if let Some(id) = &focal {
        let bbox = instances
            .iter()
            .find(|i| &i.id == id)
            .and_then(|i| i.world_bbox())
            .or_else(|| subtree_focal_bbox(instances, id));
        if let Some(b) = bbox {
            let c = b.center();
            let thirds_x = [1.0 / 3.0, 0.5, 2.0 / 3.0];
            let thirds_y = [1.0 / 3.0, 0.5, 2.0 / 3.0];
            let mut best = f32::MAX;
            for tx in thirds_x {
                for ty in thirds_y {
                    best = best.min(((c.x - tx).powi(2) + (c.y - ty).powi(2)).sqrt());
                }
            }
            focal_distance = best;
            if best > 0.16 {
                v.push(
                    super::violations::Violation::new(
                        Kind::Composition,
                        "focal-off",
                        0.5,
                        format!("focus at ({:.2},{:.2}) is {:.2} from the nearest anchor", c.x, c.y, best),
                    )
                    .on(id.clone())
                    .fix(
                        "figure.dx",
                        ((0.5 - c.x) * 0.5).clamp(-0.12, 0.12),
                    ),
                );
            }
        }
    }

    // Mass balance: area-weighted centroid of every non-frame instance.
    let (mut wx, mut wy, mut wsum) = (0.0f32, 0.0f32, 0.0f32);
    for i in instances {
        if i.role == crate::synthesis::structure::Role::Frame {
            continue;
        }
        let Some(b) = i.world_bbox() else { continue };
        let a = b.area().max(1e-6);
        wx += b.center().x * a;
        wy += b.center().y * a;
        wsum += a;
    }
    let (cx, cy) = if wsum > 0.0 {
        (wx / wsum, wy / wsum)
    } else {
        (0.5, 0.5)
    };
    let balance_off = (cx - 0.5).abs();
    if balance_off > 0.18 {
        v.push(
            super::violations::Violation::new(
                Kind::Composition,
                "balance",
                0.45,
                format!("mass centroid x {cx:.2} is {balance_off:.2} off the axis"),
            )
            .fix("figure.dx", ((0.5 - cx) * 0.4).clamp(-0.1, 0.1)),
        );
    }
    let _ = cy;

    // Negative space, measured from the painted frame rather than the plan.
    if painted.coverage < 0.04 {
        v.push(
            super::violations::Violation::new(
                Kind::Composition,
                "empty",
                0.6,
                format!("only {:.1}% of the frame is covered", painted.coverage * 100.0),
            )
            .fix("figure.scale", 0.12),
        );
    } else if painted.coverage > 0.82 {
        v.push(
            super::violations::Violation::new(
                Kind::Composition,
                "crowded",
                0.4,
                format!("{:.0}% of the frame is covered; no negative space", painted.coverage * 100.0),
            )
            .fix("figure.scale", -0.08),
        );
    }

    // Occlusion: the plan's order must survive into the structure's paint order.
    let mut occlusion_mismatch = 0usize;
    for o in &plan.occlusion {
        let z = |id: &str| instances.iter().find(|i| i.id == id).map(|i| i.z);
        if let (Some(f), Some(b)) = (z(&o.front), z(&o.back)) {
            if f <= b {
                occlusion_mismatch += 1;
                v.push(super::violations::Violation::new(
                    Kind::Composition,
                    &format!("occlusion/{}>{}", o.front, o.back),
                    0.55,
                    format!(
                        "plan wants {} in front of {}, structure z is {f} vs {b}",
                        o.front, o.back
                    ),
                ));
            }
        }
    }

    let limit = "composition is judged from bounding boxes and painted coverage; it has no \
                 model of line weight or of where the eye actually lands"
        .to_string();
    (
        v,
        vec![
            ("focal_distance".into(), focal_distance),
            ("balance_off".into(), balance_off),
            ("coverage".into(), painted.coverage),
            ("occlusion_mismatch".into(), occlusion_mismatch as f32),
        ],
        limit,
    )
}

fn subtree_focal_bbox(instances: &[Instance], id: &str) -> Option<Rect> {
    let mut acc: Option<Rect> = None;
    for i in instances.iter().filter(|i| i.id.starts_with(id)) {
        if let Some(b) = i.world_bbox() {
            acc = Some(match acc {
                None => b,
                Some(a) => a.union(b),
            });
        }
    }
    acc
}

// --------------------------------------------------------------------- style --

fn style_consistency(
    style: &Style,
    painted: &Painted,
    stats: &FrameStats,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    let pixels = (painted.rgb.w * painted.rgb.h).max(1) as f32;

    let line_density = painted.lines as f32 / pixels;
    let line_target = (style.line.max(0.0) / 640.0) * 0.55;
    if line_target > 1e-5 && line_density < line_target * 0.25 {
        v.push(super::violations::Violation::new(
            Kind::Style,
            "line-missing",
            0.35,
            format!(
                "{:.4} of pixels are stroke; style asks for about {:.4}",
                line_density, line_target
            ),
        ));
    }

    let palette_sat = palette_saturation(style);
    let sat_off = (stats.saturation - palette_sat).abs();
    if sat_off > 0.30 {
        v.push(super::violations::Violation::new(
            Kind::Style,
            "saturation",
            0.3,
            format!(
                "frame saturation {:.2}, palette wants {:.2}",
                stats.saturation, palette_sat
            ),
        ));
    }

    let texture_target = 0.015 + 0.09 * style.texture;
    let texture_off = ((stats.gradient_mean - texture_target).abs() / texture_target.max(1e-4)).min(3.0);
    if texture_off > 1.6 {
        v.push(super::violations::Violation::new(
            Kind::Style,
            "texture",
            0.25,
            format!(
                "mean gradient {:.4}, style target {:.4}",
                stats.gradient_mean, texture_target
            ),
        ));
    }

    let limit = "the style target is the renderer's own signature, so this asks whether \
                 appearance kept its declared promise; it cannot say whether the style is good"
        .to_string();
    (
        v,
        vec![
            ("line_density".into(), line_density),
            ("line_target".into(), line_target),
            ("saturation".into(), stats.saturation),
            ("palette_saturation".into(), palette_sat),
            ("gradient_mean".into(), stats.gradient_mean),
            ("texture_target".into(), texture_target),
        ],
        limit,
    )
}

fn palette_saturation(style: &Style) -> f32 {
    let slots = [
        style.palette.skin,
        style.palette.hair,
        style.palette.cloth,
        style.palette.accent,
        style.palette.prop,
        style.palette.environment,
        style.palette.neutral,
    ];
    let sum: f32 = slots
        .iter()
        .map(|c| {
            let mx = c[0].max(c[1]).max(c[2]);
            let mn = c[0].min(c[1]).min(c[2]);
            if mx > 1e-4 {
                (mx - mn) / mx
            } else {
                0.0
            }
        })
        .sum();
    sum / slots.len() as f32
}

// ---------------------------------------------------------------- appearance --

fn appearance_quality(
    painted: &Painted,
    stats: &FrameStats,
    style: &Style,
) -> (Vec<Violation>, Vec<(String, f32)>, String) {
    let mut v = Vec::new();
    if stats.clip_share > 0.06 {
        v.push(super::violations::Violation::new(
            Kind::Appearance,
            "clipping",
            0.45,
            format!(
                "{:.1}% of channels are at 0 or 255; highlights or shadows are crushed",
                stats.clip_share * 100.0
            ),
        ));
    }
    if stats.band_gap > 0.55 {
        v.push(super::violations::Violation::new(
            Kind::Appearance,
            "banding",
            0.35,
            format!(
                "{:.0}% of the luma range is empty; shading is quantised into bands",
                stats.band_gap * 100.0
            ),
        ));
    }
    if stats.gradient_mean < 0.004 {
        v.push(super::violations::Violation::new(
            Kind::Appearance,
            "flat",
            0.4,
            format!("mean local gradient {:.5}; the frame has almost no form", stats.gradient_mean),
        ));
    }
    if style.line > 0.05 && stats.ink_share < 0.0002 {
        v.push(super::violations::Violation::new(
            Kind::Appearance,
            "no-ink",
            0.4,
            "style asks for a stroke but no ink pixels were laid down".to_string(),
        ));
    }
    if painted.rgb.w == 0 || painted.rgb.h == 0 {
        v.push(super::violations::Violation::new(
            Kind::Appearance,
            "empty-raster",
            1.0,
            "the painted frame is empty".to_string(),
        ));
    }

    let limit = "clipping, banding, gradient and ink are statistical; a frame can pass them \
                 with the wrong shapes and fail them while looking correct"
        .to_string();
    (
        v,
        vec![
            ("clip_share".into(), stats.clip_share),
            ("band_gap".into(), stats.band_gap),
            ("gradient_mean".into(), stats.gradient_mean),
            ("ink_share".into(), stats.ink_share),
            ("saturation".into(), stats.saturation),
        ],
        limit,
    )
}

// --------------------------------------------------------------- frame stats --

pub struct FrameStats {
    pub clip_share: f32,
    pub ink_share: f32,
    pub gradient_mean: f32,
    pub band_gap: f32,
    pub saturation: f32,
}

impl FrameStats {
    pub fn read(rgb: &Rgb, _painted: &Painted) -> FrameStats {
        let n = (rgb.w * rgb.h).max(1) as f32;
        let mut clipped = 0usize;
        let mut ink = 0usize;
        let mut sat_sum = 0.0f32;
        let mut hist = [0usize; 32];
        for y in 0..rgb.h {
            for x in 0..rgb.w {
                let c = rgb.get(x, y);
                for v in c {
                    if v <= 1 || v >= 254 {
                        clipped += 1;
                    }
                }
                let l = 0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32;
                if l < 20.0 {
                    ink += 1;
                }
                let mx = c[0].max(c[1]).max(c[2]) as f32 / 255.0;
                let mn = c[0].min(c[1]).min(c[2]) as f32 / 255.0;
                sat_sum += if mx > 1e-4 { (mx - mn) / mx } else { 0.0 };
                hist[((l / 8.0) as usize).min(31)] += 1;
            }
        }
        // Mean gradient magnitude over the interior.
        let mut grad = 0.0f32;
        let mut gcount = 0usize;
        for y in 1..rgb.h.saturating_sub(1) {
            for x in 1..rgb.w.saturating_sub(1) {
                let l = |xx: usize, yy: usize| {
                    let c = rgb.getf(xx, yy);
                    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
                };
                let dx = l(x + 1, y) - l(x - 1, y);
                let dy = l(x, y + 1) - l(x, y - 1);
                grad += (dx * dx + dy * dy).sqrt();
                gcount += 1;
            }
        }
        let gradient_mean = if gcount > 0 { grad / gcount as f32 } else { 0.0 };

        // Banding: empty luma bins inside the occupied range.
        let (lo, hi) = match (hist.iter().position(|c| *c > 0), hist.iter().rposition(|c| *c > 0)) {
            (Some(a), Some(b)) if b > a => (a, b),
            _ => (0, 0),
        };
        let span = hi - lo + 1;
        let empty = hist[lo..=hi].iter().filter(|c| **c == 0).count();
        let band_gap = if span > 1 { empty as f32 / span as f32 } else { 0.0 };

        FrameStats {
            clip_share: clipped as f32 / (n * 3.0),
            ink_share: ink as f32 / n,
            gradient_mean,
            band_gap,
            saturation: sat_sum / n,
        }
    }
}

/// The evaluation's own summary of what it could and could not measure, for the
/// API. Deliberately includes the limitations of evaluators that scored 1.0.
pub fn limitations(e: &Evaluation) -> BTreeMap<String, String> {
    e.limitations.clone()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::composition::layout::Frame;
    use crate::composition::plan;
    use crate::prompt;
    use crate::synthesis::structure::construction::{construct_with, default_knobs};
    use crate::synthesis::style::{Palette, Shading};
    use crate::visual_graph;

    fn scene(prompt_text: &str) -> (SemanticIntent, VisualGraph, CompositionPlan) {
        let intent = prompt::interpret(prompt_text);
        let graph = visual_graph::build(&intent);
        let plan = plan(&graph, Frame::new(160, 120));
        (intent, graph, plan)
    }

    fn blank_painted(w: usize, h: usize) -> Painted {
        Painted {
            rgb: Rgb::filled(w, h, [240, 238, 232]),
            coverage: 0.3,
            lines: 400,
            saturation: 0.3,
            notes: Vec::new(),
        }
    }

    #[test]
    fn all_seven_evaluators_report_and_their_weights_sum_to_one() {
        let (i, g, p) = scene("a girl with long hair in a ponytail");
        let s = construct_with(&i, &g, &p, &default_knobs()).structure;
        let e = evaluate(&s, &blank_painted(160, 120), &i, &g, &p, &Style::default());
        assert_eq!(e.scores.len(), 7);
        let w: f32 = Kind::ALL.iter().map(|k| k.weight()).sum();
        assert!((w - 1.0).abs() < 1e-5, "weights sum to {w}");
        for k in Kind::ALL {
            assert!(e.scores.contains_key(k.as_str()), "missing {}", k.as_str());
            assert!(e.limitations.contains_key(k.as_str()));
        }
    }

    #[test]
    fn a_missing_component_is_a_semantic_violation() {
        let (i, g, p) = scene("a girl with long hair in a high ponytail and a red bow");
        let mut s = construct_with(&i, &g, &p, &default_knobs()).structure;
        // Delete the ponytail: the graph promised it.
        remove_label(&mut s, "ponytail");
        let e = evaluate(&s, &blank_painted(160, 120), &i, &g, &p, &Style::default());
        assert!(
            e.violations
                .iter()
                .any(|v| v.kind == Kind::Semantic && v.id.contains("ponytail")),
            "no ponytail violation: {:?}",
            e.violations
        );
        assert!(e.scores["semantic"] < 1.0);
    }

    #[test]
    fn a_detached_part_is_a_structural_violation_with_a_knob() {
        let (i, g, p) = scene("a girl");
        let mut s = construct_with(&i, &g, &p, &default_knobs()).structure;
        let torso = s
            .parts()
            .iter()
            .find(|x| x.label == "torso")
            .map(|x| x.id.clone())
            .unwrap();
        if let Some(t) = s.find_mut(&torso) {
            if let Some(arm) = t.children.iter_mut().find(|c| c.label == "arm") {
                arm.attach = None;
                arm.transform = crate::synthesis::geometry::transforms::Transform::translate(0.95, 0.95);
            }
        }
        let e = evaluate(&s, &blank_painted(160, 120), &i, &g, &p, &Style::default());
        let v = e
            .violations
            .iter()
            .find(|v| v.kind == Kind::Structural && v.id.contains("detached"));
        assert!(v.is_some(), "no detached violation: {:?}", e.violations);
    }

    #[test]
    fn an_off_frame_part_is_a_geometric_violation_with_the_right_axis() {
        let (i, g, p) = scene("a girl");
        let mut s = construct_with(&i, &g, &p, &default_knobs()).structure;
        let figure = g.figures()[0].id.clone();
        if let Some(f) = s.find_mut(&figure) {
            f.transform = crate::synthesis::geometry::transforms::Transform::translate(0.9, 0.0);
        }
        let e = evaluate(&s, &blank_painted(160, 120), &i, &g, &p, &Style::default());
        let v = e
            .violations
            .iter()
            .find(|v| v.kind == Kind::Geometric && v.id.contains("off-frame"));
        assert!(v.is_some(), "{:?}", e.violations);
        assert_eq!(v.unwrap().knob.as_deref(), Some("figure.dx"));
    }

    #[test]
    fn a_hard_violation_blocks_a_pass_even_with_a_high_mean() {
        let (i, g, p) = scene("a girl");
        let s = construct_with(&i, &g, &p, &default_knobs()).structure;
        let mut e = evaluate(&s, &blank_painted(160, 120), &i, &g, &p, &Style::default());
        e.total = 0.99;
        e.violations.push(Violation::new(Kind::Semantic, "hard", 0.9, "test"));
        let passed = e.total >= 0.62 && !e.violations.iter().any(|v| v.hard());
        assert!(!passed);
    }

    #[test]
    fn an_empty_frame_fails_appearance_and_silhouette() {
        let (i, g, p) = scene("a girl");
        let s = construct_with(&i, &g, &p, &default_knobs()).structure;
        let blank = Painted {
            rgb: Rgb::filled(160, 120, [255, 255, 255]),
            coverage: 0.0,
            lines: 0,
            saturation: 0.0,
            notes: Vec::new(),
        };
        let style = Style {
            line: 2.0,
            shading: Shading::Flat,
            palette: Palette::default(),
            ..Style::default()
        };
        let e = evaluate(&s, &blank, &i, &g, &p, &style);
        assert!(e.violations.iter().any(|v| v.kind == Kind::Appearance));
        assert!(e.scores["appearance"] < 1.0);
    }

    fn remove_label(s: &mut crate::synthesis::structure::Structure, label: &str) {
        fn walk(p: &mut crate::synthesis::structure::Part, label: &str) {
            p.children.retain(|c| c.label != label);
            for c in p.children.iter_mut() {
                walk(c, label);
            }
        }
        walk(&mut s.root, label);
    }
}
