//! Scalar fields and the CSG operations that compose shapes.
//!
//! A field is a sample grid of signed values over the unit square: negative
//! inside, positive outside, magnitude roughly a distance. Smooth union is the
//! operation that makes separate constructions read as one organic mass instead
//! of stacked ellipses; subtraction is what cuts negative space and holes.

use crate::geom::{Rect, Vec2};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grid {
    pub w: usize,
    pub h: usize,
}

impl Grid {
    pub fn new(w: usize, h: usize) -> Grid {
        Grid {
            w: w.max(2),
            h: h.max(2),
        }
    }

    pub fn cell(&self) -> Vec2 {
        Vec2::new(1.0 / (self.w - 1) as f32, 1.0 / (self.h - 1) as f32)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ScalarField {
    pub grid: Grid,
    pub v: Vec<f32>,
}

impl ScalarField {
    pub fn new(grid: Grid) -> ScalarField {
        ScalarField {
            v: vec![1.0; grid.w * grid.h],
            grid,
        }
    }

    /// Sample `f(x, y)` with `x, y` in the unit square.
    pub fn from_fn(w: usize, h: usize, f: impl Fn(f32, f32) -> f32) -> ScalarField {
        let grid = Grid::new(w, h);
        let mut v = Vec::with_capacity(grid.w * grid.h);
        for j in 0..grid.h {
            for i in 0..grid.w {
                v.push(f(i as f32 / (grid.w - 1) as f32, j as f32 / (grid.h - 1) as f32));
            }
        }
        ScalarField { grid, v }
    }

    pub fn get(&self, i: usize, j: usize) -> f32 {
        self.v[j.min(self.grid.h - 1) * self.grid.w + i.min(self.grid.w - 1)]
    }

    pub fn set(&mut self, i: usize, j: usize, value: f32) {
        let idx = j.min(self.grid.h - 1) * self.grid.w + i.min(self.grid.w - 1);
        self.v[idx] = value;
    }

    pub fn sample(&self, p: Vec2) -> f32 {
        let fx = (p.x * (self.grid.w - 1) as f32).clamp(0.0, (self.grid.w - 1) as f32);
        let fy = (p.y * (self.grid.h - 1) as f32).clamp(0.0, (self.grid.h - 1) as f32);
        let x0 = fx.floor() as usize;
        let y0 = fy.floor() as usize;
        let x1 = (x0 + 1).min(self.grid.w - 1);
        let y1 = (y0 + 1).min(self.grid.h - 1);
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let a = self.get(x0, y0) * (1.0 - tx) + self.get(x1, y0) * tx;
        let b = self.get(x0, y1) * (1.0 - tx) + self.get(x1, y1) * tx;
        a * (1.0 - ty) + b * ty
    }

    /// Central-difference gradient in unit-square coordinates.
    pub fn gradient(&self, p: Vec2) -> Vec2 {
        let e = 0.75 / self.grid.w.max(self.grid.h) as f32;
        let dx = self.sample(Vec2::new(p.x + e, p.y)) - self.sample(Vec2::new(p.x - e, p.y));
        let dy = self.sample(Vec2::new(p.x, p.y + e)) - self.sample(Vec2::new(p.x, p.y - e));
        Vec2::new(dx / (2.0 * e), dy / (2.0 * e))
    }

    /// Polynomial smooth minimum (Inigo Quilez): the union of two masses with a
    /// fillet of radius `k` at the joint.
    pub fn smooth_union(&mut self, other: &ScalarField, k: f32) {
        let k = k.max(1e-6);
        assert_eq!((self.grid.w, self.grid.h), (other.grid.w, other.grid.h));
        for i in 0..self.v.len() {
            let a = self.v[i];
            let b = other.v[i];
            let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
            self.v[i] = b * (1.0 - h) + a * h - k * h * (1.0 - h);
        }
    }

    pub fn union(&mut self, other: &ScalarField) {
        for i in 0..self.v.len() {
            self.v[i] = self.v[i].min(other.v[i]);
        }
    }

    pub fn subtract(&mut self, other: &ScalarField) {
        for i in 0..self.v.len() {
            self.v[i] = self.v[i].max(-other.v[i]);
        }
    }

    pub fn intersect(&mut self, other: &ScalarField) {
        for i in 0..self.v.len() {
            self.v[i] = self.v[i].max(other.v[i]);
        }
    }

    /// Share of cells that are inside.
    pub fn coverage(&self) -> f32 {
        self.v.iter().filter(|v| **v < 0.0).count() as f32 / self.v.len().max(1) as f32
    }

    pub fn bbox(&self) -> Option<Rect> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        for j in 0..self.grid.h {
            for i in 0..self.grid.w {
                if self.get(i, j) < 0.0 {
                    x0 = x0.min(i);
                    y0 = y0.min(j);
                    x1 = x1.max(i);
                    y1 = y1.max(j);
                }
            }
        }
        if x0 == usize::MAX {
            return None;
        }
        let cw = 1.0 / (self.grid.w - 1) as f32;
        let ch = 1.0 / (self.grid.h - 1) as f32;
        Some(Rect::new(
            x0 as f32 * cw,
            y0 as f32 * ch,
            (x1 - x0) as f32 * cw,
            (y1 - y0) as f32 * ch,
        ))
    }

    /// Mean of the norm of the gradient over cells: how fast the boundary moves,
    /// which the silhouette evaluator reads as edge sharpness.
    pub fn edge_energy(&self) -> f32 {
        let mut sum = 0.0;
        let mut n: f32 = 0.0;
        for j in 1..self.grid.h - 1 {
            for i in 1..self.grid.w - 1 {
                let dx = self.get(i + 1, j) - self.get(i - 1, j);
                let dy = self.get(i, j + 1) - self.get(i, j - 1);
                sum += (dx * dx + dy * dy).sqrt();
                n += 1.0;
            }
        }
        sum / n.max(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc(cx: f32, cy: f32, r: f32) -> ScalarField {
        ScalarField::from_fn(64, 64, |x, y| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt() - r)
    }

    #[test]
    fn union_of_two_masses_is_larger_than_either() {
        let mut a = disc(0.4, 0.5, 0.15);
        let b = disc(0.6, 0.5, 0.15);
        let before = a.coverage();
        a.smooth_union(&b, 0.05);
        assert!(a.coverage() > before);
        assert!(a.coverage() < before * 2.0);
    }

    #[test]
    fn subtraction_cuts_a_hole() {
        let mut a = disc(0.5, 0.5, 0.3);
        let before = a.coverage();
        a.subtract(&disc(0.5, 0.5, 0.1));
        let after = a.coverage();
        assert!(after < before, "hole did not remove area: {before} -> {after}");
        // A ring still has most of its area.
        assert!(after > before * 0.6);
    }

    #[test]
    fn the_field_reports_its_own_extent() {
        let a = disc(0.5, 0.5, 0.2);
        let bbox = a.bbox().expect("a disc has a bbox");
        assert!((bbox.center().x - 0.5).abs() < 0.03);
        assert!(bbox.w > 0.3 && bbox.w < 0.5);
    }

    #[test]
    fn sampling_between_cells_is_bilinear_and_bounded() {
        let f = ScalarField::from_fn(8, 8, |x, y| x + y);
        let v = f.sample(Vec2::new(0.5, 0.5));
        assert!((v - 1.0).abs() < 0.02, "got {v}");
        let g = f.gradient(Vec2::new(0.5, 0.5));
        assert!((g.x - 1.0).abs() < 0.05 && (g.y - 1.0).abs() < 0.05);
    }
}
