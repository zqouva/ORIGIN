//! Curves: arc-length parameterised polylines.
//!
//! A spine is addressed by `s in [0,1]`, the fraction of its own length. That is
//! what lets a construction rule say "the ponytail leaves at 0.86 of the skull"
//! and still be correct after the skull is made wider, or bent.

use serde::{Deserialize, Serialize};

use crate::geom::Vec2;

pub fn lerp(a: Vec2, b: Vec2, t: f32) -> Vec2 {
    Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t)
}

/// Cubic Bézier. `t` is the curve parameter, not arc length.
pub fn cubic(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let u = 1.0 - t;
    let a = u * u * u;
    let b = 3.0 * u * u * t;
    let c = 3.0 * u * t * t;
    let d = t * t * t;
    Vec2::new(
        a * p0.x + b * p1.x + c * p2.x + d * p3.x,
        a * p0.y + b * p1.y + c * p2.y + d * p3.y,
    )
}

/// Catmull–Rom through four control points, `t` in `[0,1]` between `p1` and `p2`.
fn catmull(p0: Vec2, p1: Vec2, p2: Vec2, p3: Vec2, t: f32) -> Vec2 {
    let t2 = t * t;
    let t3 = t2 * t;
    let f = |a: f32, b: f32, c: f32, d: f32| {
        0.5 * ((2.0 * b) + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2
            + (-a + 3.0 * b - 3.0 * c + d) * t3)
    };
    Vec2::new(
        f(p0.x, p1.x, p2.x, p3.x),
        f(p0.y, p1.y, p2.y, p3.y),
    )
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Polyline {
    pub pts: Vec<Vec2>,
    /// Cumulative arc length at each vertex; same length as `pts`.
    pub cum: Vec<f32>,
}

impl Polyline {
    pub fn new(pts: Vec<Vec2>) -> Polyline {
        let mut cum = Vec::with_capacity(pts.len());
        let mut total = 0.0f32;
        for (i, p) in pts.iter().enumerate() {
            if i > 0 {
                total += p.distance(pts[i - 1]);
            }
            cum.push(total);
        }
        Polyline { pts, cum }
    }

    /// Sample a Catmull–Rom spline through `controls`. `per_seg` samples per
    /// control interval; the end points are duplicated so the spline reaches
    /// them.
    pub fn spline(controls: &[Vec2], per_seg: usize) -> Polyline {
        if controls.len() < 2 {
            return Polyline::new(controls.to_vec());
        }
        let n = controls.len();
        let at = |i: isize| -> Vec2 {
            let i = i.clamp(0, n as isize - 1) as usize;
            controls[i]
        };
        let mut pts = Vec::new();
        let steps = per_seg.max(1);
        for i in 0..n - 1 {
            let p0 = at(i as isize - 1);
            let p1 = at(i as isize);
            let p2 = at(i as isize + 1);
            let p3 = at(i as isize + 2);
            for s in 0..steps {
                pts.push(catmull(p0, p1, p2, p3, s as f32 / steps as f32));
            }
        }
        pts.push(controls[n - 1]);
        Polyline::new(pts)
    }

    pub fn length(&self) -> f32 {
        *self.cum.last().unwrap_or(&0.0)
    }

    pub fn is_empty(&self) -> bool {
        self.pts.len() < 2
    }

    /// Point at normalised arc length `s`. Clamped, so a caller can overshoot.
    pub fn at(&self, s: f32) -> Vec2 {
        let total = self.length();
        if total <= 1e-9 || self.pts.is_empty() {
            return self.pts.first().copied().unwrap_or(Vec2::new(0.0, 0.0));
        }
        let target = s.clamp(0.0, 1.0) * total;
        let i = match self
            .cum
            .binary_search_by(|c| c.partial_cmp(&target).unwrap_or(std::cmp::Ordering::Equal))
        {
            Ok(i) => i,
            Err(i) => i.min(self.pts.len() - 1),
        };
        if i == 0 {
            return self.pts[0];
        }
        let seg = (self.cum[i] - self.cum[i - 1]).max(1e-9);
        let f = ((target - self.cum[i - 1]) / seg).clamp(0.0, 1.0);
        lerp(self.pts[i - 1], self.pts[i], f)
    }

    /// Unit tangent at normalised arc length `s`.
    pub fn tangent(&self, s: f32) -> Vec2 {
        let d = 1e-3;
        let a = self.at((s - d).max(0.0));
        let b = self.at((s + d).min(1.0));
        let v = b.sub(a);
        let n = v.length().max(1e-9);
        Vec2::new(v.x / n, v.y / n)
    }

    pub fn normal(&self, s: f32) -> Vec2 {
        let t = self.tangent(s);
        Vec2::new(-t.y, t.x)
    }

    /// `n` points at equal arc length, endpoints included.
    pub fn resample(&self, n: usize) -> Polyline {
        let n = n.max(2);
        let mut pts = Vec::with_capacity(n);
        for i in 0..n {
            pts.push(self.at(i as f32 / (n - 1) as f32));
        }
        Polyline::new(pts)
    }

    /// Nearest point: `(distance, s, side)`, where `side` is the sign of the
    /// perpendicular offset (negative on the left of the tangent).
    pub fn closest(&self, p: Vec2) -> (f32, f32, f32) {
        let total = self.length().max(1e-9);
        let mut best = (f32::MAX, 0.0f32, 1.0f32);
        for i in 1..self.pts.len() {
            let a = self.pts[i - 1];
            let b = self.pts[i];
            let ab = b.sub(a);
            let l2 = ab.x * ab.x + ab.y * ab.y;
            let t = if l2 <= 1e-12 {
                0.0
            } else {
                ((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l2
            }
            .clamp(0.0, 1.0);
            let q = Vec2::new(a.x + ab.x * t, a.y + ab.y * t);
            let d = q.distance(p);
            if d < best.0 {
                let s = (self.cum[i - 1] + t * (self.cum[i] - self.cum[i - 1])) / total;
                // cross(ab, p - a): negative means the point is left of travel.
                let cross = ab.x * (p.y - a.y) - ab.y * (p.x - a.x);
                best = (d, s, if cross >= 0.0 { 1.0 } else { -1.0 });
            }
        }
        best
    }

    /// Polyline vertices with a point inserted wherever an arc-length sample
    /// falls between two vertices. Used to attach children at an exact `s`.
    pub fn sample_points(&self, n: usize) -> Vec<(f32, Vec2)> {
        (0..n)
            .map(|i| {
                let s = i as f32 / (n.max(2) - 1) as f32;
                (s, self.at(s))
            })
            .collect()
    }
}

pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0).max(1e-9)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn rotate(p: Vec2, radians: f32) -> Vec2 {
    let (s, c) = radians.sin_cos();
    Vec2::new(p.x * c - p.y * s, p.x * s + p.y * c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arc_length_beats_index() {
        // Two segments of very different lengths: the midpoint by index is not
        // the midpoint by length.
        let line = Polyline::new(vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(0.1, 0.0),
            Vec2::new(1.0, 0.0),
        ]);
        assert!((line.at(0.5).x - 0.5).abs() < 1e-3);
        assert!((line.at(0.55).x - 0.55).abs() < 1e-3);
    }

    #[test]
    fn closest_point_reports_the_side() {
        let line = Polyline::new(vec![Vec2::new(0.0, 0.0), Vec2::new(1.0, 0.0)]);
        let (d, s, side) = line.closest(Vec2::new(0.25, 0.1));
        assert!((d - 0.1).abs() < 1e-5);
        assert!((s - 0.25).abs() < 1e-5);
        assert_eq!(side, 1.0);
        let (_, _, up) = line.closest(Vec2::new(0.25, -0.1));
        assert_eq!(up, -1.0);
    }

    #[test]
    fn resampling_is_even_in_arc_length() {
        let curve = Polyline::spline(
            &[
                Vec2::new(0.0, 0.0),
                Vec2::new(0.2, 0.6),
                Vec2::new(0.7, 0.2),
                Vec2::new(1.0, 1.0),
            ],
            8,
        );
        let even = curve.resample(9);
        // Chord lengths differ where the curve bends, so evenness is checked in
        // arc length: each resampled point must sit at its own fraction.
        for (i, p) in even.pts.iter().enumerate() {
            let (_, s, _) = curve.closest(*p);
            let want = i as f32 / 8.0;
            assert!(
                (s - want).abs() < 0.02,
                "point {i} at s={s}, wanted {want}"
            );
        }
    }

    #[test]
    fn a_bezier_stays_inside_its_hull() {
        let p = cubic(
            Vec2::new(0.0, 0.0),
            Vec2::new(0.0, 1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            0.5,
        );
        assert!((p.x - 0.5).abs() < 1e-6);
        assert!((p.y - 0.75).abs() < 1e-6);
    }
}
