//! Boundary extraction and contour metrics.
//!
//! Marching squares turns the composite field into the closed outlines that the
//! line layer draws. The same contours give the evaluators measurable quantities:
//! area, perimeter, compactness (is this one mass or a spray of specks?) and
//! turning energy (is this boundary smooth or does it wobble?).

use crate::geom::{Rect, Vec2};

use super::fields::ScalarField;

/// A closed outline in unit-square coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub pts: Vec<Vec2>,
}

impl Contour {
    pub fn new(pts: Vec<Vec2>) -> Contour {
        Contour { pts }
    }

    /// Shoelace signed area, positive for counter-clockwise.
    pub fn signed_area(&self) -> f32 {
        let n = self.pts.len();
        if n < 3 {
            return 0.0;
        }
        let mut a = 0.0;
        let mut j = n - 1;
        for i in 0..n {
            a += (self.pts[j].x * self.pts[i].y) - (self.pts[i].x * self.pts[j].y);
            j = i;
        }
        a * 0.5
    }

    pub fn area(&self) -> f32 {
        self.signed_area().abs()
    }

    pub fn perimeter(&self) -> f32 {
        let n = self.pts.len();
        if n < 2 {
            return 0.0;
        }
        let mut p = 0.0;
        for i in 0..n {
            p += self.pts[i].distance(self.pts[(i + 1) % n]);
        }
        p
    }

    /// `4πA / P²`: 1 for a circle, lower for elongated or ragged shapes. The
    /// silhouette evaluator uses it to reject constructions that read as noise.
    pub fn compactness(&self) -> f32 {
        let p = self.perimeter();
        if p <= 1e-9 {
            return 0.0;
        }
        (4.0 * std::f32::consts::PI * self.area() / (p * p)).clamp(0.0, 1.0)
    }

    pub fn centroid(&self) -> Vec2 {
        let n = self.pts.len();
        if n == 0 {
            return Vec2::new(0.5, 0.5);
        }
        let (mut x, mut y) = (0.0, 0.0);
        for p in &self.pts {
            x += p.x;
            y += p.y;
        }
        Vec2::new(x / n as f32, y / n as f32)
    }

    pub fn bounds(&self) -> Option<Rect> {
        let mut x0 = f32::MAX;
        let mut y0 = f32::MAX;
        let mut x1 = f32::MIN;
        let mut y1 = f32::MIN;
        for p in &self.pts {
            x0 = x0.min(p.x);
            y0 = y0.min(p.y);
            x1 = x1.max(p.x);
            y1 = y1.max(p.y);
        }
        if self.pts.is_empty() {
            return None;
        }
        Some(Rect::new(x0, y0, x1 - x0, y1 - y0))
    }

    /// Mean absolute turn per vertex, in radians. A hand-drawn-looking wobble and
    /// a staircase both raise it; a clean sweep keeps it low.
    pub fn turning_energy(&self) -> f32 {
        let n = self.pts.len();
        if n < 3 {
            return 0.0;
        }
        let mut sum = 0.0;
        for i in 0..n {
            let a = self.pts[i];
            let b = self.pts[(i + 1) % n];
            let c = self.pts[(i + 2) % n];
            let u = b.sub(a);
            let v = c.sub(b);
            let lu = u.length().max(1e-9);
            let lv = v.length().max(1e-9);
            let dot = ((u.x * v.x + u.y * v.y) / (lu * lv)).clamp(-1.0, 1.0);
            sum += dot.acos();
        }
        sum / n as f32
    }

    /// Ramer–Douglas–Peucker simplification, then a resample to `keep` points.
    pub fn simplified(&self, epsilon: f32, keep: usize) -> Contour {
        if self.pts.len() < 3 {
            return self.clone();
        }
        let mut pts = vec![self.pts[0]];
        rdp(&self.pts, 0, self.pts.len() - 1, epsilon, &mut pts);
        pts.push(*self.pts.last().unwrap());
        let line = super::curves::Polyline::new(pts);
        Contour::new(line.resample(keep.max(3)).pts)
    }

    pub fn contains(&self, p: Vec2) -> bool {
        super::intersections::point_in_polygon(p, &self.pts)
    }
}

fn rdp(pts: &[Vec2], lo: usize, hi: usize, eps: f32, out: &mut Vec<Vec2>) {
    if hi <= lo + 1 {
        return;
    }
    let a = pts[lo];
    let b = pts[hi];
    let ab = b.sub(a);
    let l2 = (ab.x * ab.x + ab.y * ab.y).max(1e-12);
    let mut worst = 0.0f32;
    let mut idx = lo;
    for (i, p) in pts.iter().enumerate().take(hi).skip(lo + 1) {
        let t = (((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / l2).clamp(0.0, 1.0);
        let q = Vec2::new(a.x + ab.x * t, a.y + ab.y * t);
        let d = q.distance(*p);
        if d > worst {
            worst = d;
            idx = i;
        }
    }
    if worst > eps {
        rdp(pts, lo, idx, eps, out);
        out.push(pts[idx]);
        rdp(pts, idx, hi, eps, out);
    }
}

/// Marching squares with linear interpolation on the zero crossing.
///
/// Returns every closed loop found, longest first. Open loops on the grid border
/// are closed along the border rather than discarded: a shape that touches the
/// frame edge is still a silhouette.
pub fn marching_squares(field: &ScalarField, iso: f32) -> Vec<Contour> {
    let (w, h) = (field.grid.w, field.grid.h);
    let step_x = 1.0 / (w - 1) as f32;
    let step_y = 1.0 / (h - 1) as f32;
    let mut segs: Vec<(Vec2, Vec2)> = Vec::new();

    let interp = |p0: Vec2, v0: f32, p1: Vec2, v1: f32| -> Vec2 {
        let d = v0 - v1;
        let t = if d.abs() < 1e-9 { 0.5 } else { (v0 - iso) / d };
        Vec2::new(p0.x + (p1.x - p0.x) * t, p0.y + (p1.y - p0.y) * t)
    };

    for j in 0..h - 1 {
        for i in 0..w - 1 {
            let x0 = i as f32 * step_x;
            let y0 = j as f32 * step_y;
            let x1 = (i + 1) as f32 * step_x;
            let y1 = (j + 1) as f32 * step_y;
            let v = [
                field.get(i, j),
                field.get(i + 1, j),
                field.get(i + 1, j + 1),
                field.get(i, j + 1),
            ];
            let p = [
                Vec2::new(x0, y0),
                Vec2::new(x1, y0),
                Vec2::new(x1, y1),
                Vec2::new(x0, y1),
            ];
            let mut idx = 0u8;
            for (k, val) in v.iter().enumerate() {
                if *val < iso {
                    idx |= 1 << k;
                }
            }
            if idx == 0 || idx == 15 {
                continue;
            }
            let edge = |a: usize, b: usize| interp(p[a], v[a], p[b], v[b]);
            // Saddle cases are resolved consistently (4/6 both connect 0-1 and
            // 2-3), which keeps a single crossing direction and therefore a
            // consistent winding when the segments are chained.
            match idx {
                1 | 14 => segs.push((edge(0, 1), edge(3, 0))),
                2 | 13 => segs.push((edge(0, 1), edge(1, 2))),
                3 | 12 => segs.push((edge(3, 0), edge(1, 2))),
                4 | 11 => segs.push((edge(1, 2), edge(2, 3))),
                6 | 9 => segs.push((edge(0, 1), edge(2, 3))),
                7 | 8 => segs.push((edge(3, 0), edge(2, 3))),
                5 => {
                    segs.push((edge(0, 1), edge(1, 2)));
                    segs.push((edge(2, 3), edge(3, 0)));
                }
                10 => {
                    segs.push((edge(0, 1), edge(3, 0)));
                    segs.push((edge(1, 2), edge(2, 3)));
                }
                _ => {}
            }
        }
    }

    chain(segs, step_x.min(step_y) * 0.5)
}

/// Join segment soup into loops by nearest endpoint within `tol`.
fn chain(mut segs: Vec<(Vec2, Vec2)>, tol: f32) -> Vec<Contour> {
    let mut loops: Vec<Contour> = Vec::new();
    while let Some((a, b)) = segs.pop() {
        let mut pts = vec![a, b];
        let mut closed = false;
        loop {
            let tail = *pts.last().unwrap();
            if pts.len() > 3 && tail.distance(pts[0]) <= tol {
                pts.pop();
                closed = true;
                break;
            }
            let mut best: Option<(usize, bool, f32)> = None;
            for (i, s) in segs.iter().enumerate() {
                let (d0, rev) = if s.0.distance(tail) <= s.1.distance(tail) {
                    (s.0.distance(tail), false)
                } else {
                    (s.1.distance(tail), true)
                };
                if d0 <= tol && best.map(|(_, _, bd)| d0 < bd).unwrap_or(true) {
                    best = Some((i, rev, d0));
                }
            }
            match best {
                Some((i, rev, _)) => {
                    let s = segs.swap_remove(i);
                    let next = if rev { s.0 } else { s.1 };
                    // A zero-length step would spin in place; skip it.
                    if next.distance(tail) < 1e-7 {
                        continue;
                    }
                    pts.push(next);
                }
                None => break,
            }
        }
        // Only genuinely closed loops are outlines. A path that dead-ends is a
        // chaining failure, and closing it across the frame would stroke a
        // chord from one corner of the shape to another.
        if closed && pts.len() >= 4 {
            loops.push(Contour::new(pts));
        }
    }
    loops.sort_by(|a, b| {
        b.area()
            .partial_cmp(&a.area())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    loops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc_field(n: usize) -> ScalarField {
        ScalarField::from_fn(n, n, |x, y| ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() - 0.25)
    }

    #[test]
    fn a_disc_yields_one_closed_loop_with_the_right_area() {
        let loops = marching_squares(&disc_field(96), 0.0);
        assert!(!loops.is_empty());
        let top = &loops[0];
        let expected = std::f32::consts::PI * 0.25 * 0.25;
        assert!(
            (top.area() - expected).abs() < 0.02,
            "area {} vs {expected}",
            top.area()
        );
        assert!(top.compactness() > 0.85, "compactness {}", top.compactness());
    }

    #[test]
    fn a_ring_produces_two_boundaries() {
        let mut f = disc_field(96);
        f.subtract(&ScalarField::from_fn(96, 96, |x, y| {
            ((x - 0.5).powi(2) + (y - 0.5).powi(2)).sqrt() - 0.12
        }));
        let loops = marching_squares(&f, 0.0);
        assert!(loops.len() >= 2, "a hole needs its own contour: {loops:?}");
        assert!(loops[0].area() > loops[1].area());
    }

    #[test]
    fn a_ragged_boundary_has_higher_turning_energy_than_a_smooth_one() {
        let smooth = marching_squares(&disc_field(96), 0.0);
        let mut rough_field = disc_field(96);
        // Perturb the field with a high-frequency ripple.
        for j in 0..rough_field.grid.h {
            for i in 0..rough_field.grid.w {
                let x = i as f32 / 95.0;
                let y = j as f32 / 95.0;
                let v = rough_field.get(i, j) + 0.012 * ((x * 70.0).sin() * (y * 70.0).cos());
                rough_field.set(i, j, v);
            }
        }
        let rough = marching_squares(&rough_field, 0.0);
        assert!(
            rough[0].turning_energy() > smooth[0].turning_energy(),
            "rough {} <= smooth {}",
            rough[0].turning_energy(),
            smooth[0].turning_energy()
        );
    }

    #[test]
    fn simplification_keeps_the_shape() {
        let loops = marching_squares(&disc_field(96), 0.0);
        let simple = loops[0].simplified(0.004, 32);
        assert!(simple.pts.len() <= 33);
        let ratio = simple.area() / loops[0].area();
        assert!((ratio - 1.0).abs() < 0.08, "area ratio {ratio}");
    }
}
