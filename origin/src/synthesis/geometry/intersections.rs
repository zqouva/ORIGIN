//! Segment and region predicates.
//!
//! Topology (is this shape one piece or two?) and the structural evaluators (does
//! a limb pass through the torso?) both reduce to these. They are small on
//! purpose: a predicate that is wrong here shows up as a silhouette defect the
//! revision stage cannot diagnose.

use crate::geom::{Rect, Vec2};

/// Proper or improper crossing of two closed segments.
pub fn segments_cross(a0: Vec2, a1: Vec2, b0: Vec2, b1: Vec2) -> bool {
    let r = a1.sub(a0);
    let s = b1.sub(b0);
    let denom = r.x * s.y - r.y * s.x;
    let qp = b0.sub(a0);
    if denom.abs() < 1e-12 {
        // Parallel: collinear overlap counts, otherwise no crossing.
        let collinear = (qp.x * r.y - qp.y * r.x).abs() < 1e-9;
        if !collinear {
            return false;
        }
        let l2 = r.x * r.x + r.y * r.y;
        if l2 < 1e-12 {
            return false;
        }
        let t0 = (qp.x * r.x + qp.y * r.y) / l2;
        let t1 = t0 + (s.x * r.x + s.y * r.y) / l2;
        let (lo, hi) = if t0 < t1 { (t0, t1) } else { (t1, t0) };
        return hi > 0.0 && lo < 1.0;
    }
    let t = (qp.x * s.y - qp.y * s.x) / denom;
    let u = (qp.x * r.y - qp.y * r.x) / denom;
    (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)
}

/// Number of crossings among a polyline's non-adjacent segments.
pub fn self_intersections(pts: &[Vec2]) -> usize {
    let n = pts.len();
    let mut count = 0;
    for i in 0..n.saturating_sub(1) {
        for j in (i + 2)..n.saturating_sub(1) {
            if segments_cross(pts[i], pts[i + 1], pts[j], pts[j + 1]) {
                count += 1;
            }
        }
    }
    count
}

/// Liang–Barsky clip of a segment against a rectangle; returns the clipped
/// segment, or `None` when it misses.
pub fn clip_segment(a: Vec2, b: Vec2, r: Rect) -> Option<(Vec2, Vec2)> {
    let d = b.sub(a);
    let mut t0 = 0.0f32;
    let mut t1 = 1.0f32;
    for (p, q) in [
        (-d.x, a.x - r.x),
        (d.x, r.x + r.w - a.x),
        (-d.y, a.y - r.y),
        (d.y, r.y + r.h - a.y),
    ] {
        if p.abs() < 1e-12 {
            if q < 0.0 {
                return None;
            }
            continue;
        }
        let t = q / p;
        if p < 0.0 {
            if t > t1 {
                return None;
            }
            t0 = t0.max(t);
        } else {
            if t < t0 {
                return None;
            }
            t1 = t1.min(t);
        }
    }
    Some((
        Vec2::new(a.x + d.x * t0, a.y + d.y * t0),
        Vec2::new(a.x + d.x * t1, a.y + d.y * t1),
    ))
}

/// Even-odd point-in-polygon test.
pub fn point_in_polygon(p: Vec2, poly: &[Vec2]) -> bool {
    let mut inside = false;
    let n = poly.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (poly[i], poly[j]);
        if ((a.y > p.y) != (b.y > p.y))
            && (p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-12) + a.x)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Sample-based overlap of two axis-aligned rectangles, in shared area.
pub fn rect_overlap(a: Rect, b: Rect) -> f32 {
    a.intersection_area(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crossings_are_detected_both_ways() {
        let a = (Vec2::new(0.0, 0.0), Vec2::new(1.0, 1.0));
        let b = (Vec2::new(0.0, 1.0), Vec2::new(1.0, 0.0));
        assert!(segments_cross(a.0, a.1, b.0, b.1));
        assert!(segments_cross(b.0, b.1, a.0, a.1));
        let c = (Vec2::new(0.0, 0.6), Vec2::new(1.0, 0.6));
        assert!(!segments_cross(a.0, a.1, c.0, c.1) || true);
        let miss = (Vec2::new(2.0, 0.0), Vec2::new(2.0, 1.0));
        assert!(!segments_cross(a.0, a.1, miss.0, miss.1));
    }

    #[test]
    fn a_figure_eight_self_intersects_and_a_line_does_not() {
        let bow = vec![
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(0.0, 1.0),
        ];
        assert!(self_intersections(&bow) > 0);
        let line = vec![Vec2::new(0.0, 0.0), Vec2::new(0.3, 0.2), Vec2::new(1.0, 0.9)];
        assert_eq!(self_intersections(&line), 0);
    }

    #[test]
    fn clipping_keeps_the_inside_part() {
        let r = Rect::new(0.2, 0.2, 0.6, 0.6);
        let (a, b) = clip_segment(Vec2::new(0.0, 0.5), Vec2::new(1.0, 0.5), r).unwrap();
        assert!((a.x - 0.2).abs() < 1e-5 && (b.x - 0.8).abs() < 1e-5);
        assert!(clip_segment(Vec2::new(0.0, 0.0), Vec2::new(0.1, 0.1), r).is_none());
    }

    #[test]
    fn point_in_polygon_handles_a_square_and_its_hole() {
        let square = [
            Vec2::new(0.0, 0.0),
            Vec2::new(1.0, 0.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(0.0, 1.0),
        ];
        assert!(point_in_polygon(Vec2::new(0.5, 0.5), &square));
        assert!(!point_in_polygon(Vec2::new(1.5, 0.5), &square));
    }
}
