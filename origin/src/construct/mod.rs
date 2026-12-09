//! Construction: the image-space engine.
//!
//! ORIGIN does not place finished objects. It solves a **construction graph**
//! whose nodes are reusable visual abstractions and whose edges are ports, then
//! rasterises the surfaces that graph emits.
//!
//! ```text
//!   SemanticIntent ──▶ solve ──▶ Scene ──▶ render ──▶ Raster
//!        (language)      │         │         │            │
//!                        │         │         │            ▼
//!                        │         │         │        evaluate ──▶ Requirements
//!                        │         │         └────────────────────────┘   │
//!                        │         │                                       │
//!                        └─────────┴──────── revise (parameter repair) ◀───┘
//! ```
//!
//! The units of the engine:
//!
//! * **Surface** — a closed cubic path plus paint. There is no implicit solid
//!   underneath it, so a silhouette is exactly the curve that was authored, not
//!   the level set of a union of blobs.
//! * **Port** — a named attachment frame (origin, direction, scale) that an
//!   abstraction publishes so another can attach to it. A bow attaches to
//!   `ponytail.tie`; it does not attach to "a head sized rectangle".
//! * **Abstraction** — a parameterised operator with declared ports and
//!   provenance, not a completed drawing. The figure abstraction is one operator
//!   that solves a skeleton; hair is another that reads the skull ports.
//! * **Scene** — the ordered surface list, the ports, and the measured role
//!   coverage. Evaluation reads this, not a private score.
//!
//! Every stage is deterministic for a given prompt, size and seed, which is what
//! makes the trace and the measurements mean anything.

pub mod anatomy;
pub mod creature;
pub mod curve;
pub mod cvr;
pub mod evaluate;
pub mod figure;
pub mod environment;
pub mod igr;
pub mod mse;
pub mod paint;
pub mod painter;
pub mod pra;
pub mod render;
pub mod revise;
pub mod rva;
pub mod solve;

use std::collections::BTreeMap;

use serde::Serialize;

pub use curve::{Affine, Bounds, Path, Pt};
pub use paint::{Form, Outline, Paint, Rgb};
pub use render::{render, Raster};

/// A named frame that another abstraction can attach to.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct Port {
    pub at: Pt,
    /// Facing direction in radians; the direction the attached thing points.
    pub dir: f32,
    /// Local unit scale (pixels per abstraction unit).
    pub scale: f32,
}

/// One closed region of paint, with the reason it exists.
#[derive(Clone, Debug)]
pub struct Surface {
    /// The semantic entity this belongs to (`char-1/ponytail`).
    pub group: String,
    /// What part of the construction produced it (`hair.lock`).
    pub role: String,
    pub path: Path,
    /// Painter's order: lower draws first.
    pub layer: i32,
    pub paint: Paint,
}

#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub w: usize,
    pub h: usize,
    pub background: Rgb,
    pub surfaces: Vec<Surface>,
    pub ports: BTreeMap<String, Port>,
    /// Measured role coverage, filled by the rasteriser.
    pub coverage: BTreeMap<String, f32>,
    pub notes: Vec<String>,
    bounds: BTreeMap<String, Bounds>,
    roles: BTreeMap<String, Bounds>,
    area: BTreeMap<String, f32>,
}

impl Scene {
    pub fn new(w: usize, h: usize) -> Scene {
        Scene {
            w,
            h,
            background: Rgb::hex("#101015"),
            surfaces: Vec::new(),
            ports: BTreeMap::new(),
            coverage: BTreeMap::new(),
            notes: Vec::new(),
            bounds: BTreeMap::new(),
            roles: BTreeMap::new(),
            area: BTreeMap::new(),
        }
    }

    /// Add a surface and fold its bounds into the group and role indices. Every
    /// measurement later in the pipeline reads these indices, so a surface that
    /// is added is measured, and one that is not is not.
    pub fn add(
        &mut self,
        group: &str,
        role: &str,
        path: Path,
        layer: i32,
        paint: Paint,
    ) -> usize {
        let b = path.bounds();
        if !b.is_empty() {
            let g = self.bounds.entry(group.to_string()).or_insert_with(Bounds::empty);
            *g = g.union(b);
            let r = self.roles.entry(role.to_string()).or_insert_with(Bounds::empty);
            *r = r.union(b);
            *self.area.entry(role.to_string()).or_default() += path.area().abs();
        }
        self.surfaces.push(Surface {
            group: group.to_string(),
            role: role.to_string(),
            path,
            layer,
            paint,
        });
        self.surfaces.len() - 1
    }

    pub fn port(&mut self, name: &str, at: Pt, dir: f32, scale: f32) {
        self.ports.insert(
            name.to_string(),
            Port {
                at,
                dir,
                scale,
            },
        );
    }

    pub fn group_bounds(&self, group: &str) -> Option<Bounds> {
        self.bounds.get(group).copied()
    }

    pub fn role_bounds(&self, role: &str) -> Option<Bounds> {
        self.roles.get(role).copied()
    }

    /// Geometric area of a role in square pixels, before clipping.
    pub fn role_area(&self, role: &str) -> f32 {
        self.area.get(role).copied().unwrap_or(0.0)
    }

    pub fn role_count(&self, role: &str) -> usize {
        self.surfaces.iter().filter(|s| s.role == role).count()
    }

    pub fn group_roles(&self, group: &str) -> Vec<&str> {
        self.surfaces
            .iter()
            .filter(|s| s.group == group)
            .map(|s| s.role.as_str())
            .collect()
    }

    pub fn frame_area(&self) -> f32 {
        (self.w * self.h) as f32
    }
}

/// Pixel-space extent of an abstraction: the local cell an operator draws into.
/// Keeping this explicit is what lets the same abstraction appear twice at
/// different sizes without any of its proportions being re-authored.
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub origin: Pt,
    pub unit: f32,
}

impl Cell {
    pub fn new(origin: Pt, unit: f32) -> Cell {
        Cell { origin, unit }
    }

    pub fn at(self, x: f32, y: f32) -> Pt {
        Pt::new(self.origin.x + x * self.unit, self.origin.y + y * self.unit)
    }

    pub fn scaled(self, k: f32) -> Cell {
        Cell {
            origin: self.origin,
            unit: self.unit * k,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adding_a_surface_measures_it() {
        let mut s = Scene::new(100, 100);
        s.add(
            "char-1",
            "body",
            Path::rect(10.0, 10.0, 20.0, 30.0),
            0,
            Paint::flat(Rgb::hex("#ffffff")),
        );
        assert_eq!(s.group_roles("char-1"), vec!["body"]);
        let b = s.group_bounds("char-1").unwrap();
        assert!((b.w() - 20.0).abs() < 0.1 && (b.h() - 30.0).abs() < 0.1);
        assert!((s.role_area("body") - 600.0).abs() < 1.0);
    }

    #[test]
    fn a_port_is_a_frame_not_a_label() {
        let mut s = Scene::new(10, 10);
        s.port("char-1/ponytail.root", Pt::new(5.0, 5.0), 0.0, 2.0);
        let p = s.ports["char-1/ponytail.root"];
        assert_eq!(p.at, Pt::new(5.0, 5.0));
        assert_eq!(p.scale, 2.0);
    }
}
