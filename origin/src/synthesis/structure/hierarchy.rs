//! Hierarchy: attaching parts to parts.
//!
//! An attachment is a frame computed from the parent's *spine*, not a coordinate
//! copied out of it. That is the difference between "the bow is at (0.53, 0.21)"
//! (true until the head moves) and "the bow is on the back of the skull at 0.7 of
//! its length, turned outward" (true for every head this system will ever build).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::geom::{Rect, Vec2};
use crate::synthesis::geometry::transforms::Transform;

use super::representation::{Attach, Part, Shape, Structure};

/// The frame a child is placed in when attached to `parent` at `attach`.
///
/// The origin is the parent's spine point at `at`, displaced by the attachment
/// offset rotated into the parent's local frame. The rotation follows the
/// parent's tangent so a hair strand leaves the skull along the skull's surface.
pub fn anchor_frame(parent: &Shape, attach: &Attach) -> Transform {
    let s = attach.at.clamp(0.0, 1.0);
    let p = parent.spine.at(s);
    let t = parent.spine.tangent(s);
    let base = t.y.atan2(t.x);
    let n = Vec2::new(-t.y, t.x);
    // Offset is in the parent's local frame: `x` across the spine, `y` along it.
    let origin = Vec2::new(
        p.x + n.x * attach.offset.x + t.x * attach.offset.y,
        p.y + n.y * attach.offset.x + t.y * attach.offset.y,
    );
    Transform::rotate(base + attach.turn + attach.rotate).then(Transform::translate(origin.x, origin.y))
}

/// Local transform that maps a shape's bounding box onto `target` while keeping
/// its aspect ratio. Used to drop a canonically-built figure into its placement.
pub fn fit(bounds: Rect, target: Rect) -> Transform {
    if bounds.w <= 1e-6 || bounds.h <= 1e-6 {
        return Transform::translate(target.center().x, target.center().y);
    }
    let s = (target.w / bounds.w).min(target.h / bounds.h);
    let c = bounds.center();
    // Translate to the origin first, *then* scale: `(p - c) * s + centre`.
    Transform::translate(-c.x, -c.y)
        .then(Transform::scale(s, s))
        .then(Transform::translate(target.center().x, target.center().y))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TreeReport {
    pub parts: usize,
    pub depth: usize,
    pub leaves: usize,
    pub duplicate_ids: Vec<String>,
    /// Parts whose attachment frame does not fall inside their parent's mass.
    pub detached: Vec<String>,
    pub max_branching: usize,
}

/// Structural checks that do not need pixels.
pub fn inspect(structure: &Structure) -> TreeReport {
    let mut ids = BTreeSet::new();
    let mut duplicate_ids = Vec::new();
    let mut detached = Vec::new();
    let instances = structure.instances();
    let parts = structure.parts();

    let mut walk_ids = |p: &Part, dup: &mut Vec<String>| {
        if !ids.insert(p.id.clone()) {
            dup.push(p.id.clone());
        }
    };
    for p in &parts {
        walk_ids(p, &mut duplicate_ids);
    }

    // A child is detached when its attachment origin is outside every mass of
    // its parent (with a tolerance of one local width).
    for inst in &instances {
        let Some(parent_id) = parent_of(structure, &inst.id) else {
            continue;
        };
        let Some(parent) = instances.iter().find(|i| i.id == parent_id) else {
            continue;
        };
        let origin = inst.world.apply(Vec2::new(0.0, 0.0));
        let tol = parent
            .shape
            .as_ref()
            .map(|s| s.width_at(0.5)[0] * 1.5)
            .unwrap_or(0.01);
        if parent.sdf(origin) > tol {
            detached.push(inst.id.clone());
        }
    }

    let mut max_branching = 0;
    for p in &parts {
        max_branching = max_branching.max(p.children.len());
    }
    let leaves = parts.iter().filter(|p| p.children.is_empty()).count();
    TreeReport {
        parts: parts.len(),
        depth: structure.root.depth(),
        leaves,
        duplicate_ids,
        detached,
        max_branching,
    }
}

pub fn parent_of(structure: &Structure, id: &str) -> Option<String> {
    fn walk(p: &Part, target: &str) -> Option<String> {
        for c in &p.children {
            if c.id == target {
                return Some(p.id.clone());
            }
            if let Some(found) = walk(c, target) {
                return Some(found);
            }
        }
        None
    }
    walk(&structure.root, id)
}

/// Re-parent a part, keeping its world position by rewriting its local transform.
/// Used when revision decides a part belongs to a different structure.
pub fn reparent(structure: &mut Structure, child_id: &str, new_parent: &str) -> bool {
    if child_id == new_parent {
        return false;
    }
    let Some(child) = structure.find(child_id).cloned() else {
        return false;
    };
    let Some(parent_world) = world_of(structure, new_parent) else {
        return false;
    };
    let Some(child_world) = world_of(structure, child_id) else {
        return false;
    };
    let Some(inv) = parent_world.inverse() else {
        return false;
    };
    let local = child_world.then(inv);

    // Detach.
    fn detach(p: &mut Part, id: &str) -> Option<Part> {
        if let Some(i) = p.children.iter().position(|c| c.id == id) {
            return Some(p.children.remove(i));
        }
        for c in p.children.iter_mut() {
            if let Some(found) = detach(c, id) {
                return Some(found);
            }
        }
        None
    }
    let mut moved = match detach(&mut structure.root, child_id) {
        Some(p) => p,
        None => return false,
    };
    moved.transform = local;
    moved.attach = None;
    if let Some(target) = structure.find_mut(new_parent) {
        target.children.push(moved);
        true
    } else {
        let _ = child;
        false
    }
}

pub fn world_of(structure: &Structure, id: &str) -> Option<Transform> {
    structure
        .instances()
        .into_iter()
        .find(|i| i.id == id)
        .map(|i| i.world)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skull() -> Shape {
        Shape::limb(Vec2::new(0.45, 0.2), Vec2::new(0.55, 0.32), 0.09, 0.09)
    }

    #[test]
    fn an_attachment_follows_the_spine_when_it_moves() {
        let a = Attach::at(0.8);
        let short = skull();
        let mut long = skull();
        long.spine = crate::synthesis::geometry::curves::Polyline::new(vec![
            Vec2::new(0.45, 0.2),
            Vec2::new(0.55, 0.32),
            Vec2::new(0.55, 0.45),
        ]);
        long.half_widths = vec![[0.09, 0.09]; 3];
        let p1 = anchor_frame(&short, &a).apply(Vec2::new(0.0, 0.0));
        let p2 = anchor_frame(&long, &a).apply(Vec2::new(0.0, 0.0));
        assert!(p2.y > p1.y + 0.05, "attachment did not follow the spine: {p1:?} {p2:?}");
    }

    #[test]
    fn fit_maps_a_canonical_bounds_into_a_region() {
        let canonical = Rect::new(0.0, 0.0, 0.4, 1.0);
        let target = Rect::new(0.2, 0.1, 0.3, 0.7);
        let t = fit(canonical, target);
        let tl = t.apply(Vec2::new(0.0, 0.0));
        let br = t.apply(Vec2::new(0.4, 1.0));
        assert!((tl.y - 0.1).abs() < 1e-4);
        assert!((br.y - 0.8).abs() < 1e-4);
        let cx = t.apply(Vec2::new(0.2, 0.5)).x;
        assert!((cx - 0.35).abs() < 1e-4);
    }

    #[test]
    fn a_floating_part_is_reported_and_a_connected_one_is_not() {
        let mut s = Structure::new(100, 100);
        let torso = Part::new("torso", "torso", crate::prompt::Category::Body, super::super::representation::Role::Mass, super::super::representation::ColourSlot::Cloth)
            .with_shape(Shape::limb(Vec2::new(0.5, 0.3), Vec2::new(0.5, 0.7), 0.08, 0.06));
        let arm = Part::new("arm", "arm", crate::prompt::Category::Body, super::super::representation::Role::Mass, super::super::representation::ColourSlot::Skin)
            .with_shape(Shape::limb(Vec2::new(0.5, 0.0), Vec2::new(0.5, 0.2), 0.03, 0.03))
            .at(Attach::at(0.05));
        let mut far = Part::new("star", "prop", crate::prompt::Category::Prop, super::super::representation::Role::Mass, super::super::representation::ColourSlot::Prop)
            .with_shape(Shape::limb(Vec2::new(0.0, 0.0), Vec2::new(0.05, 0.05), 0.02, 0.02));
        far.transform = Transform::translate(0.05, 0.9);
        let mut torso = torso.child(arm);
        torso = torso.child(far);
        s.root.children.push(torso);
        let report = inspect(&s);
        assert!(report.detached.contains(&"star".to_string()), "{report:?}");
        assert!(!report.detached.contains(&"arm".to_string()), "{report:?}");
        assert_eq!(report.duplicate_ids.len(), 0);
    }
}
