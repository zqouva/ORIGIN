//! Shared 2-D geometry.
//!
//! Image space is normalised: `x` and `y` are both in `[0, 1]`, `y` points down.
//! Every stage between the intent graph and the raster speaks this vocabulary, so
//! a region proposed by the composition planner means the same thing to the
//! structure solver and to the evaluator.
//!
//! This module is deliberately named `geom` and not `core`: a module called
//! `core` shadows the `core` crate inside this crate, and the confusion is not
//! worth the tidier name.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

impl Vec2 {
    pub const fn new(x: f32, y: f32) -> Vec2 {
        Vec2 { x, y }
    }

    pub fn length(self) -> f32 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn add(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x + o.x, self.y + o.y)
    }

    pub fn sub(self, o: Vec2) -> Vec2 {
        Vec2::new(self.x - o.x, self.y - o.y)
    }

    pub fn scale(self, s: f32) -> Vec2 {
        Vec2::new(self.x * s, self.y * s)
    }

    pub fn distance(self, o: Vec2) -> f32 {
        self.sub(o).length()
    }
}

/// An axis-aligned rectangle in normalised image space.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn from_center(c: Vec2, w: f32, h: f32) -> Rect {
        Rect::new(c.x - w * 0.5, c.y - h * 0.5, w, h)
    }

    pub fn center(self) -> Vec2 {
        Vec2::new(self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn top(self) -> f32 {
        self.y
    }

    pub fn bottom(self) -> f32 {
        self.y + self.h
    }

    pub fn area(self) -> f32 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    /// Clamp into the unit square. A region outside the frame is a bug in the
    /// planner, not something the rasteriser should paper over.
    pub fn clamped(self) -> Rect {
        let x0 = self.x.clamp(0.0, 1.0);
        let y0 = self.y.clamp(0.0, 1.0);
        let x1 = (self.x + self.w).clamp(0.0, 1.0);
        let y1 = (self.y + self.h).clamp(0.0, 1.0);
        Rect::new(x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }

    /// Slide a region into the unit square **without collapsing it**.
    ///
    /// `clamped` is right for "this must lie inside" — a constraint. `confine` is
    /// right for "this must be visible" — a placement. Clamping a region that
    /// extends above the frame reduces it to nothing; confining it keeps its
    /// size and moves it down, which is what a hair mass over the top margin
    /// should do.
    pub fn confine(self) -> Rect {
        let w = self.w.clamp(0.0, 1.0);
        let h = self.h.clamp(0.0, 1.0);
        let x = if w >= 1.0 {
            0.0
        } else {
            self.x.clamp(0.0, 1.0 - w)
        };
        let y = if h >= 1.0 {
            0.0
        } else {
            self.y.clamp(0.0, 1.0 - h)
        };
        Rect::new(x, y, w, h)
    }

    pub fn inset(self, m: f32) -> Rect {
        Rect::new(
            self.x + m,
            self.y + m,
            (self.w - 2.0 * m).max(0.0),
            (self.h - 2.0 * m).max(0.0),
        )
    }

    /// Grow or shrink about the centre by absolute amounts.
    pub fn grow(self, m: f32) -> Rect {
        Rect::new(
            self.x - m,
            self.y - m,
            (self.w + 2.0 * m).max(0.0),
            (self.h + 2.0 * m).max(0.0),
        )
    }

    pub fn contains(self, p: Vec2) -> bool {
        p.x >= self.x && p.x <= self.x + self.w && p.y >= self.y && p.y <= self.y + self.h
    }

    pub fn overlaps(self, o: Rect) -> bool {
        self.intersection_area(o) > 0.0
    }

    pub fn intersection_area(self, o: Rect) -> f32 {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        ((x1 - x0).max(0.0)) * ((y1 - y0).max(0.0))
    }

    /// Share of a region covered by another, in `[0, 1]`.
    pub fn covered_by(self, other: Rect) -> f32 {
        let a = self.area();
        if a <= 1e-9 {
            return 0.0;
        }
        (self.intersection_area(other) / a).clamp(0.0, 1.0)
    }

    pub fn union(self, o: Rect) -> Rect {
        let x0 = self.x.min(o.x);
        let y0 = self.y.min(o.y);
        let x1 = (self.x + self.w).max(o.x + o.w);
        let y1 = (self.y + self.h).max(o.y + o.h);
        Rect::new(x0, y0, x1 - x0, y1 - y0)
    }

    /// A child rectangle expressed in this rectangle's normalised space.
    pub fn sub(self, rel: Rect) -> Rect {
        Rect::new(
            self.x + rel.x * self.w,
            self.y + rel.y * self.h,
            rel.w * self.w,
            rel.h * self.h,
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Axis {
    Horizontal,
    Vertical,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_maps_a_unit_child_into_the_parent() {
        let parent = Rect::new(0.2, 0.4, 0.4, 0.2);
        let child = parent.sub(Rect::new(0.5, 0.0, 0.5, 1.0));
        assert!((child.x - 0.4).abs() < 1e-6);
        assert!((child.w - 0.2).abs() < 1e-6);
        assert!((child.y - 0.4).abs() < 1e-6);
    }

    #[test]
    fn coverage_is_a_share_not_a_boolean() {
        let a = Rect::new(0.0, 0.0, 0.5, 0.5);
        assert!((a.covered_by(Rect::new(0.0, 0.0, 0.25, 0.5)) - 0.5).abs() < 1e-6);
        assert_eq!(a.covered_by(Rect::new(0.6, 0.6, 0.1, 0.1)), 0.0);
    }

    #[test]
    fn confine_keeps_a_region_whole_instead_of_collapsing_it() {
        let r = Rect::new(0.4, -0.2, 0.2, 0.3).confine();
        assert!((r.h - 0.3).abs() < 1e-6);
        assert!((r.y - 0.0).abs() < 1e-6);
        // Clamping the same rectangle would have destroyed it.
        assert!(Rect::new(0.4, -0.2, 0.2, 0.3).clamped().h < 0.11);
    }

    #[test]
    fn clamped_never_leaves_the_frame() {
        let r = Rect::new(-0.5, 0.8, 2.0, 0.9).clamped();
        assert_eq!(r.x, 0.0);
        assert_eq!(r.y, 0.8);
        assert!((r.w - 1.0).abs() < 1e-6);
        assert!((r.h - 0.2).abs() < 1e-6);
    }
}
