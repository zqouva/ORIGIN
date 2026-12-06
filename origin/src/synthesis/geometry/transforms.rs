//! Affine transforms in 2-D, composed along the structure hierarchy.
//!
//! A part stores its transform *relative to its parent*, never an absolute
//! position. That is what makes "the bow follows the ponytail when the ponytail
//! is made longer" a property of the representation rather than a piece of code
//! that special-cases bows.

use serde::{Deserialize, Serialize};

use crate::geom::Vec2;

/// Row-major 2x3 affine: `[a b tx; c d ty]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    pub a: f32,
    pub b: f32,
    pub tx: f32,
    pub c: f32,
    pub d: f32,
    pub ty: f32,
}

impl Default for Transform {
    fn default() -> Self {
        Transform::identity()
    }
}

impl Transform {
    pub const fn identity() -> Transform {
        Transform {
            a: 1.0,
            b: 0.0,
            tx: 0.0,
            c: 0.0,
            d: 1.0,
            ty: 0.0,
        }
    }

    pub const fn translate(x: f32, y: f32) -> Transform {
        Transform {
            tx: x,
            ty: y,
            ..Transform::identity()
        }
    }

    pub fn rotate(radians: f32) -> Transform {
        let (s, c) = radians.sin_cos();
        Transform {
            a: c,
            b: -s,
            tx: 0.0,
            c: s,
            d: c,
            ty: 0.0,
        }
    }

    pub const fn scale(sx: f32, sy: f32) -> Transform {
        Transform {
            a: sx,
            b: 0.0,
            tx: 0.0,
            c: 0.0,
            d: sy,
            ty: 0.0,
        }
    }

    /// `self` then `outer`: the usual parent-relative composition.
    ///
    /// `apply` is column-vector (`p' = M p + t`), so applying `self` first and
    /// `outer` second is `M = M_outer · M_self` with `t = M_outer·t_self + t_outer`.
    pub fn then(self, outer: Transform) -> Transform {
        Transform {
            a: outer.a * self.a + outer.b * self.c,
            b: outer.a * self.b + outer.b * self.d,
            tx: outer.a * self.tx + outer.b * self.ty + outer.tx,
            c: outer.c * self.a + outer.d * self.c,
            d: outer.c * self.b + outer.d * self.d,
            ty: outer.c * self.tx + outer.d * self.ty + outer.ty,
        }
    }

    pub fn apply(self, p: Vec2) -> Vec2 {
        Vec2::new(
            self.a * p.x + self.b * p.y + self.tx,
            self.c * p.x + self.d * p.y + self.ty,
        )
    }

    pub fn apply_vector(self, p: Vec2) -> Vec2 {
        Vec2::new(self.a * p.x + self.b * p.y, self.c * p.x + self.d * p.y)
    }

    pub fn determinant(self) -> f32 {
        self.a * self.d - self.b * self.c
    }

    pub fn inverse(self) -> Option<Transform> {
        let det = self.determinant();
        if det.abs() < 1e-9 {
            return None;
        }
        let ia = self.d / det;
        let ib = -self.b / det;
        let ic = -self.c / det;
        let id = self.a / det;
        Some(Transform {
            a: ia,
            b: ib,
            // Inverse translation is `-M⁻¹ t`.
            tx: -(ia * self.tx + ib * self.ty),
            c: ic,
            d: id,
            ty: -(ic * self.tx + id * self.ty),
        })
    }

    /// Average linear scale: used to convert a width in local units into world
    /// units when a part's transform is non-uniform.
    pub fn mean_scale(self) -> f32 {
        ((self.a * self.a + self.c * self.c).sqrt()
            + (self.b * self.b + self.d * self.d).sqrt())
            * 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compose_then_apply_matches_parent_order() {
        let child = Transform::translate(1.0, 0.0);
        let parent = Transform::scale(2.0, 2.0);
        let world = child.then(parent);
        assert_eq!(world.apply(Vec2::new(0.0, 0.0)), Vec2::new(2.0, 0.0));
    }

    #[test]
    fn inverse_round_trips() {
        let t = Transform::translate(0.3, -0.2)
            .then(Transform::rotate(0.7))
            .then(Transform::scale(1.4, 0.6));
        let inv = t.inverse().expect("invertible");
        let p = Vec2::new(0.11, 0.42);
        let back = inv.apply(t.apply(p));
        assert!((back.x - p.x).abs() < 1e-4 && (back.y - p.y).abs() < 1e-4);
    }

    #[test]
    fn rotation_preserves_distance() {
        let t = Transform::rotate(1.2);
        let a = t.apply(Vec2::new(0.0, 0.0));
        let b = t.apply(Vec2::new(0.5, 0.0));
        assert!((a.distance(b) - 0.5).abs() < 1e-5);
    }

    #[test]
    fn a_degenerate_transform_has_no_inverse() {
        assert!(Transform::scale(0.0, 1.0).inverse().is_none());
    }
}
