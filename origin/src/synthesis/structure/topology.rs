//! Topology: is the construction one object, and does it hold together?
//!
//! A tree is not automatically a connected silhouette. Two parts can be parented
//! and still not touch; a sleeve can be attached to a wrist that does not exist.
//! This module answers those questions from geometry, not from the tree shape, so
//! the answer survives parts being moved by the solver.

use serde::{Deserialize, Serialize};

use crate::geom::Vec2;

use super::representation::{Role, Structure};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Contact {
    pub a: String,
    pub b: String,
    /// Share of the smaller part's sampled area that lies inside the other.
    pub overlap: f32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TopologyReport {
    pub instances: usize,
    pub contacts: Vec<Contact>,
    /// Connected components of the contact graph, largest first when named.
    pub components: Vec<Vec<String>>,
    pub holes: usize,
    pub filaments: usize,
    /// Parts that touch nothing at all.
    pub isolated: Vec<String>,
}

/// Contact graph by sampling each part's interior and testing containment in the
/// other. Sampling the *smaller* part keeps this bounded by the number of parts.
pub fn contacts(structure: &Structure, samples: usize) -> Vec<Contact> {
    let inst = structure.instances();
    let samples = samples.max(8);
    let mut out = Vec::new();
    for i in 0..inst.len() {
        let a = &inst[i];
        if a.shape.is_none() || a.role == Role::Frame {
            continue;
        }
        let Some(bbox) = a.world_bbox() else {
            continue;
        };
        let mut total = 0usize;
        let mut counts: std::collections::BTreeMap<usize, usize> = Default::default();
        for gy in 0..samples {
            for gx in 0..samples {
                let p = Vec2::new(
                    bbox.x + bbox.w * (gx as f32 + 0.5) / samples as f32,
                    bbox.y + bbox.h * (gy as f32 + 0.5) / samples as f32,
                );
                if a.sdf(p) >= 0.0 {
                    continue;
                }
                total += 1;
                for (j, b) in inst.iter().enumerate() {
                    if j != i && b.role != Role::Frame && b.shape.is_some() && b.sdf(p) < 0.0 {
                        *counts.entry(j).or_insert(0) += 1;
                    }
                }
            }
        }
        // The part this one shares the most interior with is its contact.
        if let Some((j, shared)) = counts.iter().max_by_key(|(_, n)| **n) {
            let overlap = *shared as f32 / total.max(1) as f32;
            if overlap > 0.05 {
                out.push(Contact {
                    a: a.id.clone(),
                    b: inst[*j].id.clone(),
                    overlap,
                });
            }
        }
    }
    out
}

pub fn report(structure: &Structure) -> TopologyReport {
    let inst = structure.instances();
    let parts = structure.parts();
    let contacts = contacts(structure, 12);
    let mut comp: Vec<Vec<String>> = Vec::new();
    let mut assigned: std::collections::BTreeMap<String, usize> = Default::default();
    for c in &contacts {
        let ia = assigned.get(&c.a).copied();
        let ib = assigned.get(&c.b).copied();
        match (ia, ib) {
            (None, None) => {
                let idx = comp.len();
                comp.push(vec![c.a.clone(), c.b.clone()]);
                assigned.insert(c.a.clone(), idx);
                assigned.insert(c.b.clone(), idx);
            }
            (Some(x), None) => {
                comp[x].push(c.b.clone());
                assigned.insert(c.b.clone(), x);
            }
            (None, Some(y)) => {
                comp[y].push(c.a.clone());
                assigned.insert(c.a.clone(), y);
            }
            (Some(x), Some(y)) if x != y => {
                let moved: Vec<String> = comp[y].clone();
                comp[x].extend(moved);
                for n in comp[y].clone() {
                    assigned.insert(n, x);
                }
                comp[y].clear();
            }
            _ => {}
        }
    }
    let isolated: Vec<String> = inst
        .iter()
        .filter(|i| i.role != Role::Frame && !assigned.contains_key(&i.id))
        .map(|i| i.id.clone())
        .collect();
    let holes = parts.iter().map(|p| p.holes.len()).sum();
    TopologyReport {
        instances: inst.len(),
        contacts,
        components: comp,
        holes,
        filaments: parts.iter().filter(|p| p.role == Role::Filament).count(),
        isolated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::Category;
    use crate::synthesis::structure::representation::{Attach, ColourSlot, Part, Shape};

    fn torso() -> Part {
        Part::new("torso", "torso", Category::Body, Role::Mass, ColourSlot::Cloth)
            .with_shape(Shape::limb(Vec2::new(0.5, 0.3), Vec2::new(0.5, 0.75), 0.09, 0.07))
    }

    #[test]
    fn touching_parts_are_one_component_and_a_far_part_is_isolated() {
        let mut s = Structure::new(120, 120);
        let arm = Part::new("arm", "arm", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(Shape::limb(Vec2::new(0.0, 0.0), Vec2::new(0.12, 0.18), 0.035, 0.03))
            .at(Attach::at(0.1));
        let star = Part::new("star", "star", Category::Prop, Role::Mass, ColourSlot::Prop)
            .with_shape(Shape::limb(Vec2::new(0.95, 0.05), Vec2::new(0.99, 0.09), 0.02, 0.02));
        s.root.children.push(torso().child(arm));
        s.root.children.push(star);
        let r = report(&s);
        assert!(r.isolated.contains(&"star".to_string()), "{:?}", r.isolated);
        assert!(!r.isolated.contains(&"arm".to_string()), "{:?}", r.isolated);
        assert!(!r.contacts.is_empty());
        let joined = r.components.iter().any(|c| c.contains(&"arm".to_string()) && c.contains(&"torso".to_string()));
        assert!(joined, "arm and torso not in one component: {:?}", r.components);
    }

    #[test]
    fn holes_are_counted_from_the_part_not_the_tree() {
        let mut s = Structure::new(100, 100);
        let mut ring = Part::new("ring", "ring", Category::Accessory, Role::Mass, ColourSlot::Accent)
            .with_shape(Shape::limb(Vec2::new(0.4, 0.4), Vec2::new(0.6, 0.6), 0.06, 0.06));
        ring.holes.push(Shape::limb(Vec2::new(0.45, 0.45), Vec2::new(0.55, 0.55), 0.02, 0.02));
        s.root.children.push(ring);
        assert_eq!(report(&s).holes, 1);
    }
}
