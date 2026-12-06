//! From a spine and a width profile to an outline, and back to a spine.
//!
//! The `Shape` in `representation` carries the outline implicitly. This module is
//! the explicit direction: it builds outlines for the line layer, measures how
//! well they read, and recovers a spine from an outline so an imported or
//! discovered contour can be reused as a structure.

use crate::geom::Vec2;
use crate::synthesis::geometry::boundaries::Contour;
use crate::synthesis::geometry::curves::Polyline;

use super::representation::Shape;

/// Outline samples per side. Enough for a 4 px line at 1024 px wide, cheap
/// enough to call for every part on every revision.
pub const OUTLINE_SAMPLES: usize = 28;

pub fn outline_of(shape: &Shape) -> Contour {
    shape.outline(OUTLINE_SAMPLES)
}

/// The silhouette quality of one part, in the terms an illustrator uses:
/// is it one closed mass, is it smooth, is it thick enough to read at the
/// requested line weight?
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContourQuality {
    pub area: f32,
    pub perimeter: f32,
    pub compactness: f32,
    pub turning: f32,
    pub min_width: f32,
    /// Thinnest extent in units of the frame's short side; a silhouette below
    /// this is a smudge, not a shape.
    pub readability: f32,
}

pub fn quality(shape: &Shape, frame_short_side: f32) -> ContourQuality {
    let outline = outline_of(shape);
    let widths = shape.half_widths.iter();
    let min_width = widths
        .clone()
        .map(|w| (w[0] + w[1]).min(w[0] * 2.0).min(w[1] * 2.0))
        .fold(f32::MAX, f32::min);
    let min_width = if min_width.is_finite() { min_width } else { 0.0 };
    ContourQuality {
        area: outline.area(),
        perimeter: outline.perimeter(),
        compactness: outline.compactness(),
        turning: outline.turning_energy(),
        min_width,
        readability: if frame_short_side > 0.0 {
            min_width / frame_short_side
        } else {
            0.0
        },
    }
}

/// Recover a spine and a width profile from an arbitrary polygon.
///
/// The medial axis is approximated by pairing boundary samples with their
/// farthest counterpart along the normal, which is enough for a swept shape and
/// cheap enough to run inside a revision loop. This is the path by which an
/// externally supplied outline becomes reusable structure, instead of being
/// pasted in as a preset.
pub fn spine_from_outline(outline: &Contour, samples: usize) -> Shape {
    let n = outline.pts.len();
    let samples = samples.clamp(4, n / 2);
    let contour = Polyline::new(outline.pts.clone());
    let mut spine_pts = Vec::with_capacity(samples);
    let mut radii: Vec<(f32, f32, f32)> = Vec::with_capacity(samples);
    for i in 0..samples {
        let s = i as f32 / (samples - 1) as f32;
        let p = contour.at(s);
        let t = contour.tangent(s);
        let nrm = Vec2::new(-t.y, t.x);
        // Walk outwards on both sides until the boundary is crossed.
        let reach = |dir: Vec2| -> f32 {
            let mut last: f32 = 0.0;
            let mut d = 0.002;
            while d < 0.6 {
                let q = Vec2::new(p.x + dir.x * d, p.y + dir.y * d);
                if !outline.contains(q) {
                    return last.max(0.001);
                }
                last = d;
                d += 0.004;
            }
            last.max(0.001)
        };
        let left = reach(nrm);
        let right = reach(Vec2::new(-nrm.x, -nrm.y));
        let mid = Vec2::new(p.x + (left - right) * 0.5 * nrm.x, p.y + (left - right) * 0.5 * nrm.y);
        spine_pts.push(mid);
        radii.push((s, left, right));
    }
    let mut shape = Shape::swept(&spine_pts, &radii, 4);
    shape.cap_start = 0.4;
    shape.cap_end = 0.4;
    shape
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a_limb() -> Shape {
        Shape::limb(Vec2::new(0.2, 0.3), Vec2::new(0.8, 0.7), 0.09, 0.03)
    }

    #[test]
    fn the_outline_encloses_the_spine() {
        let s = a_limb();
        let c = outline_of(&s);
        assert!(c.area() > 0.0);
        for i in 0..=10 {
            let p = s.spine.at(i as f32 / 10.0);
            assert!(c.contains(p), "spine point {p:?} outside its own outline");
        }
    }

    #[test]
    fn quality_reports_a_thin_tail_as_less_readable() {
        let thick = Shape::swept(
            &[Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5)],
            &[(0.0, 0.12, 0.12), (1.0, 0.12, 0.12)],
            8,
        );
        let q = quality(&thick, 200.0);
        let thin = Shape::swept(
            &[Vec2::new(0.2, 0.5), Vec2::new(0.8, 0.5)],
            &[(0.0, 0.12, 0.12), (1.0, 0.004, 0.004)],
            8,
        );
        let q2 = quality(&thin, 200.0);
        assert!(q.readability > q2.readability);
        assert!(q.compactness > q2.compactness);
    }

    #[test]
    fn a_spine_recovered_from_an_outline_reproduces_the_shape() {
        let original = Shape::swept(
            &[Vec2::new(0.25, 0.5), Vec2::new(0.5, 0.5), Vec2::new(0.75, 0.5)],
            &[(0.0, 0.08, 0.03), (0.5, 0.11, 0.05), (1.0, 0.03, 0.02)],
            8,
        );
        let outline = outline_of(&original);
        let recovered = spine_from_outline(&outline, 12);
        // Every point of the original interior is still inside the new outline.
        let back = outline_of(&recovered);
        let mut inside = 0;
        for i in 0..20 {
            let s = i as f32 / 19.0;
            let p = original.spine.at(s);
            if back.contains(p) {
                inside += 1;
            }
        }
        assert!(inside >= 18, "recovered outline lost the spine: {inside}/20");
    }
}
