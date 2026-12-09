// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: raster/buffer module
// @purpose: core implementation for raster/buffer
// @timestamp: 2026-12-08

// [`raster/buffer`]
use crate::geom::{Rect, Vec2};
use crate::image::Rgb;

/// Linear-light RGB plus coverage.
///
/// Colour is linear until `to_rgb`. Blending in sRGB is the single most common
/// reason a composited image looks muddy, so the pipeline does not do it.
#[derive(Clone, Debug, PartialEq)]
pub struct Canvas {
    pub w: usize,
    pub h: usize,
    pub linear: Vec<[f32; 3]>,
    pub alpha: Vec<f32>,
}

impl Canvas {
    pub fn new(w: usize, h: usize) -> Canvas {
        let (w, h) = (w.max(1), h.max(1));
        Canvas {
            w,
            h,
            linear: vec![[0.0; 3]; w * h],
            alpha: vec![0.0; w * h],
        }
    }

    pub fn len(&self) -> usize {
        self.linear.len()
    }

    pub fn is_empty(&self) -> bool {
        self.linear.is_empty()
    }

    pub fn in_bounds(&self, x: usize, y: usize) -> bool {
        x < self.w && y < self.h
    }

    pub fn index(&self, x: usize, y: usize) -> usize {
        y * self.w + x
    }

    pub fn get(&self, x: usize, y: usize) -> [f32; 3] {
        self.linear[self.index(x, y)]
    }

    pub fn get_alpha(&self, x: usize, y: usize) -> f32 {
        self.alpha[self.index(x, y)]
    }

    pub fn set(&mut self, x: usize, y: usize, c: [f32; 3]) {
        let i = self.index(x, y);
        self.linear[i] = c;
        self.alpha[i] = 1.0;
    }

    pub fn blend(&mut self, x: usize, y: usize, c: [f32; 3], a: f32) {
        if !self.in_bounds(x, y) {
            return;
        }
        let a = a.clamp(0.0, 1.0);
        let i = self.index(x, y);
        let d = self.linear[i];
        self.linear[i] = [
            d[0] * (1.0 - a) + c[0] * a,
            d[1] * (1.0 - a) + c[1] * a,
            d[2] * (1.0 - a) + c[2] * a,
        ];
        self.alpha[i] = (self.alpha[i] * (1.0 - a) + a).clamp(0.0, 1.0);
    }

    pub fn fill(&mut self, c: [f32; 3]) {
        for i in 0..self.len() {
            self.linear[i] = c;
            self.alpha[i] = 1.0;
        }
    }

    /// Fill a normalised rectangle. A pixel is inside when its centre is.
    pub fn rect(&mut self, r: Rect, c: [f32; 3], a: f32) {
        let x0 = (r.x * self.w as f32).floor().max(0.0) as usize;
        let y0 = (r.y * self.h as f32).floor().max(0.0) as usize;
        let x1 = ((r.x + r.w) * self.w as f32).ceil().min(self.w as f32) as usize;
        let y1 = ((r.y + r.h) * self.h as f32).ceil().min(self.h as f32) as usize;
        for y in y0..y1 {
            for x in x0..x1 {
                self.blend(x, y, c, a);
            }
        }
    }

    /// The frame as sRGB bytes — the only place gamma is applied.
    pub fn to_rgb(&self) -> Rgb {
        let mut out = Rgb::new(self.w, self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let c = self.get(x, y);
                out.setf(x, y, [encode(c[0]), encode(c[1]), encode(c[2])]);
            }
        }
        out
    }
}

fn encode(v: f32) -> f32 {
    let v = v.max(0.0);
    if v <= 0.003_130_8 {
        12.92 * v
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    }
}

/// One scalar per pixel: a signed distance, a mask, a height, a light term.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub w: usize,
    pub h: usize,
    pub v: Vec<f32>,
}

impl Field {
    pub fn new(w: usize, h: usize) -> Field {
        let (w, h) = (w.max(1), h.max(1));
        Field {
            w,
            h,
            v: vec![0.0; w * h],
        }
    }

    pub fn from_fn(w: usize, h: usize, f: impl Fn(f32, f32) -> f32) -> Field {
        let mut out = Field::new(w, h);
        for y in 0..out.h {
            for x in 0..out.w {
                let u = (x as f32 + 0.5) / out.w as f32;
                let v = (y as f32 + 0.5) / out.h as f32;
                out.v[y * out.w + x] = f(u, v);
            }
        }
        out
    }

    pub fn get(&self, x: usize, y: usize) -> f32 {
        self.v[y * self.w + x]
    }

    pub fn set(&mut self, x: usize, y: usize, value: f32) {
        self.v[y * self.w + x] = value;
    }

    /// Bounding box of the pixels above `threshold`, in normalised coordinates.
    pub fn bbox(&self, threshold: f32) -> Option<Rect> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0usize, 0usize);
        let mut any = false;
        for y in 0..self.h {
            for x in 0..self.w {
                if self.v[y * self.w + x] > threshold {
                    any = true;
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        if !any {
            return None;
        }
        Some(Rect::new(
            x0 as f32 / self.w as f32,
            y0 as f32 / self.h as f32,
            (x1 - x0 + 1) as f32 / self.w as f32,
            (y1 - y0 + 1) as f32 / self.h as f32,
        ))
    }

    /// Share of the frame above `threshold`.
    pub fn share(&self, threshold: f32) -> f32 {
        let n = self.v.len().max(1);
        let hits = self.v.iter().filter(|v| **v > threshold).count();
        hits as f32 / n as f32
    }

    pub fn centroid(&self, threshold: f32) -> Option<Vec2> {
        let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for y in 0..self.h {
            for x in 0..self.w {
                let v = self.v[y * self.w + x];
                if v > threshold {
                    sx += (x as f32 + 0.5) / self.w as f32;
                    sy += (y as f32 + 0.5) / self.h as f32;
                    n += 1.0;
                }
            }
        }
        if n <= 0.0 {
            return None;
        }
        Some(Vec2::new(sx / n, sy / n))
    }

    /// Union of two signed distance fields: `min` is the distance to the nearest
    /// boundary, which is what makes overlapping silhouettes merge without a seam.
    pub fn union_min(&mut self, other: &Field) {
        if other.w != self.w || other.h != self.h {
            return;
        }
        for i in 0..self.v.len() {
            self.v[i] = self.v[i].min(other.v[i]);
        }
    }

    pub fn map(&mut self, f: impl Fn(f32) -> f32) {
        for v in self.v.iter_mut() {
            *v = f(*v);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blending_moves_towards_the_new_colour_in_linear_light() {
        let mut c = Canvas::new(4, 4);
        c.fill([0.0, 0.0, 0.0]);
        c.blend(1, 1, [1.0, 1.0, 1.0], 0.5);
        assert!((c.get(1, 1)[0] - 0.5).abs() < 1e-6);
        assert!((c.get(0, 0)[0]).abs() < 1e-6);
        // `fill` marks the buffer opaque, so covering it stays opaque.
        assert!((c.get_alpha(1, 1) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn coverage_accumulates_over_an_empty_buffer() {
        let mut c = Canvas::new(4, 4);
        c.blend(0, 0, [1.0, 1.0, 1.0], 0.5);
        assert!((c.get_alpha(0, 0) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_rect_only_touches_its_pixels() {
        let mut c = Canvas::new(10, 10);
        c.rect(Rect::new(0.0, 0.0, 0.5, 0.5), [1.0, 0.0, 0.0], 1.0);
        assert_eq!(c.get(0, 0), [1.0, 0.0, 0.0]);
        assert_eq!(c.get(9, 9), [0.0, 0.0, 0.0]);
        assert_eq!(c.get(5, 5), [0.0, 0.0, 0.0]);
    }

    #[test]
    fn export_applies_gamma_once() {
        let mut c = Canvas::new(2, 2);
        c.fill([0.5, 0.5, 0.5]);
        let rgb = c.to_rgb();
        let px = rgb.get(0, 0);
        assert!((px[0] as i32 - 188).abs() <= 1, "got {}", px[0]);
    }

    #[test]
    fn fields_report_geometry_in_normalised_space() {
        let f = Field::from_fn(10, 10, |u, v| {
            if u > 0.2 && u < 0.6 && v > 0.2 && v < 0.6 {
                1.0
            } else {
                0.0
            }
        });
        let b = f.bbox(0.5).unwrap();
        assert!((b.x - 0.2).abs() < 1e-6 && (b.w - 0.4).abs() < 1e-6);
        let c = f.centroid(0.5).unwrap();
        assert!((c.x - 0.4).abs() < 1e-6);
        assert!((f.share(0.5) - 0.16).abs() < 1e-6);
    }

    #[test]
    fn union_min_merges_silhouettes() {
        let mut a = Field::from_fn(8, 8, |u, _| if u < 0.5 { -1.0 } else { 1.0 });
        let b = Field::from_fn(8, 8, |u, _| if u > 0.4 { -1.0 } else { 1.0 });
        a.union_min(&b);
        // Inside the union the signed distance is negative everywhere, so no
        // pixel is outside either silhouette.
        assert!(a.v.iter().all(|v| (*v + 1.0).abs() < 1e-6));
        assert_eq!(a.share(0.0), 0.0);
    }
}
