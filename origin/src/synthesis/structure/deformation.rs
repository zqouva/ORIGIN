//! Deformations: ways a shape deviates from its swept default.
//!
//! These are *operators*, not object features. A sleeve that flares is a taper;
//! a ponytail caught by wind is a wave; a branch drooping under its own weight is
//! a bend; a coat pulled tight at the waist is a pinch. The same five operators
//! cover all of them, which is what keeps the construction code from growing a
//! branch per object.

use serde::{Deserialize, Serialize};

use crate::geom::Vec2;

use super::representation::Shape;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Deformation {
    None,
    /// Bend around a perpendicular axis at `pivot`, by `amount` radians at the tip.
    Bend { pivot: f32, amount: f32 },
    /// Multiply width by `tip/base` across the spine, with a `curve` exponent.
    Taper { base: f32, tip: f32, curve: f32 },
    /// Sinusoidal lateral displacement, `cycles` over the whole spine.
    Wave { amplitude: f32, cycles: f32, phase: f32 },
    /// Bulge in the middle: `amount` added width at `centre`, cosine falloff.
    Bulge { centre: f32, amount: f32, width: f32 },
    /// Lateral squash, `0` none, `1` a line. Used for ribbons and leaves.
    Flatten { factor: f32 },
}

impl Default for Deformation {
    fn default() -> Self {
        Deformation::None
    }
}

impl Deformation {
    pub fn apply(self, shape: &Shape) -> Shape {
        match self {
            Deformation::None => shape.clone(),
            Deformation::Bend { pivot, amount } => {
                // Rotate progressively around the pivot point along the spine.
                let pivot = pivot.clamp(0.0, 0.95);
                let pp = shape.spine.at(pivot);
                let tangent = shape.spine.tangent(pivot);
                let axis = Vec2::new(-tangent.y, tangent.x);
                shape.deformed(|p, s| {
                    if s <= pivot {
                        return (p, 1.0);
                    }
                    let k = (s - pivot) / (1.0 - pivot).max(1e-6);
                    let theta = amount * k * k;
                    let v = p.sub(pp);
                    let (_, cos) = theta.sin_cos();
                    // The bend displaces along the normal, so the spine arcs.
                    let along = v.x * tangent.x + v.y * tangent.y;
                    let across = v.x * axis.x + v.y * axis.y;
                    let new_across = across + along * theta.sin();
                    let new_along = along * cos;
                    (
                        Vec2::new(
                            pp.x + tangent.x * new_along + axis.x * new_across,
                            pp.y + tangent.y * new_along + axis.y * new_across,
                        ),
                        1.0,
                    )
                })
            }
            Deformation::Taper { base, tip, curve } => shape.deformed(|p, s| {
                let t = s.powf(curve.max(0.05));
                (p, base + (tip - base) * t)
            }),
            Deformation::Wave {
                amplitude,
                cycles,
                phase,
            } => {
                let n = Vec2::new(shape.spine.normal(0.0).x, shape.spine.normal(0.0).y);
                shape.deformed(|p, s| {
                    let d = (s * cycles * std::f32::consts::TAU + phase).sin() * amplitude;
                    (Vec2::new(p.x + n.x * d, p.y + n.y * d), 1.0)
                })
            }
            Deformation::Bulge {
                centre,
                amount,
                width,
            } => shape.deformed(|p, s| {
                let d = (s - centre) / width.max(1e-4);
                let k = (-d * d).exp();
                (p, 1.0 + amount * k)
            }),
            Deformation::Flatten { factor } => {
                let f = factor.clamp(0.02, 1.0);
                let n = shape.spine.normal(0.5);
                shape.deformed(|p, _| {
                    // Squeeze across the mean normal around the spine midpoint.
                    let c = shape.spine.at(0.5);
                    let v = p.sub(c);
                    let across = v.x * n.x + v.y * n.y;
                    let along = v.x * n.y - v.y * n.x;
                    let na = across * f;
                    (
                        Vec2::new(c.x + n.x * na - n.y * along, c.y + n.y * na + n.x * along),
                        1.0,
                    )
                })
            }
        }
    }

    /// The parameter this deformation exposes to the solver, if any. Naming a
    /// knob is what lets a violation be repaired locally instead of by nudging
    /// global rendering constants.
    pub fn knob(&self) -> Option<&'static str> {
        match self {
            Deformation::None => None,
            Deformation::Bend { .. } => Some("bend"),
            Deformation::Taper { .. } => Some("taper"),
            Deformation::Wave { .. } => Some("wave"),
            Deformation::Bulge { .. } => Some("bulge"),
            Deformation::Flatten { .. } => Some("flatten"),
        }
    }
}

/// Apply a stack of deformations in order.
pub fn stack(shape: &Shape, ops: &[Deformation]) -> Shape {
    ops.iter().fold(shape.clone(), |s, d| d.apply(&s))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar() -> Shape {
        Shape::limb(Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5), 0.05, 0.05)
    }

    #[test]
    fn bending_moves_the_tip_and_keeps_the_root() {
        let b = Deformation::Bend {
            pivot: 0.0,
            amount: 1.2,
        }
        .apply(&bar());
        let root = b.spine.at(0.0);
        assert!((root.x - 0.2).abs() < 0.02 && (root.y - 0.5).abs() < 0.02);
        let tip = b.spine.at(1.0);
        assert!(tip.y > 0.6, "tip did not lift: {tip:?}");
    }

    #[test]
    fn taper_narrows_the_tip() {
        let t = Deformation::Taper {
            base: 1.0,
            tip: 0.2,
            curve: 1.4,
        }
        .apply(&bar());
        let base_w = t.width_at(0.0)[0];
        let tip_w = t.width_at(1.0)[0];
        assert!(base_w > tip_w * 3.0, "{base_w} {tip_w}");
    }

    #[test]
    fn a_wave_displaces_midpoints_but_not_ends() {
        let w = Deformation::Wave {
            amplitude: 0.05,
            cycles: 1.5,
            phase: 0.0,
        }
        .apply(&bar());
        let a = w.spine.at(0.0);
        let b = w.spine.at(1.0);
        let m = w.spine.at(0.5);
        assert!((a.y - 0.5).abs() < 0.005);
        assert!((b.y - 0.5).abs() < 0.005);
        assert!((m.y - 0.5).abs() > 0.01);
    }

    #[test]
    fn bulge_widens_the_middle_only() {
        let b = Deformation::Bulge {
            centre: 0.5,
            amount: 1.0,
            width: 0.25,
        }
        .apply(&bar());
        assert!(b.width_at(0.5)[0] > b.width_at(0.0)[0] * 1.5);
    }

    #[test]
    fn deformations_stack_without_pinching_to_zero() {
        let s = stack(
            &bar(),
            &[
                Deformation::Taper {
                    base: 1.0,
                    tip: 0.3,
                    curve: 1.0,
                },
                Deformation::Bend {
                    pivot: 0.5,
                    amount: 0.8,
                },
            ],
        );
        for i in 0..=10 {
            let w = s.width_at(i as f32 / 10.0);
            assert!(w[0] > 1e-4 && w[1] > 1e-4);
        }
        assert!(!s.spine.pts.is_empty());
    }
}
