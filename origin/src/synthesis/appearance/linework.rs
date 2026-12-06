//! Linework: the stroke layer.
//!
//! Two kinds of line are drawn, and they mean different things:
//!
//! * the **silhouette** — the zero crossing of the composite field. One closed
//!   outline per mass, extracted by marching squares, so a figure reads as one
//!   object instead of a pile of overlapping capsules.
//! * the **interior boundary** — a part's own outline, kept only where no nearer
//!   part covers it. This is what separates an arm from the torso it overlaps
//!   without turning every overlap into a seam.
//!
//! Visibility is decided by the *geometry*, not by paint order alone: a line is
//! dropped when its midpoint lies inside a higher-`z` part. That is the same test
//! the occlusion constraint uses, so a line and the constraint can never disagree
//! about what is in front.

use crate::geom::Vec2;
use crate::image::Rgb;
use crate::synthesis::geometry::boundaries::{marching_squares, Contour};
use crate::synthesis::geometry::fields::ScalarField;
use crate::synthesis::structure::contour::OUTLINE_SAMPLES;
use crate::synthesis::structure::representation::{Instance, Role, Structure};
use crate::synthesis::style::Style;

use super::color;

/// Stroke a polyline. Points are in unit-square coordinates; the stroke width is
/// in pixels. Returns the number of pixels actually laid down.
pub fn stroke(
    img: &mut Rgb,
    pts: &[Vec2],
    width: f32,
    colour: [f32; 3],
    alpha: f32,
    closed: bool,
) -> usize {
    if pts.len() < 2 || width <= 0.0 || alpha <= 0.0 {
        return 0;
    }
    let w = img.w as f32;
    let h = img.h as f32;
    let half = (width * 0.5).max(0.35);
    let mut written = 0usize;
    let n = if closed { pts.len() } else { pts.len() - 1 };
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        let ax = a.x * w;
        let ay = a.y * h;
        let bx = b.x * w;
        let by = b.y * h;
        let x0 = ((ax.min(bx) - half - 1.0).floor().max(0.0)) as usize;
        let y0 = ((ay.min(by) - half - 1.0).floor().max(0.0)) as usize;
        let x1 = ((ax.max(bx) + half + 1.0).ceil() as usize).min(img.w.saturating_sub(1));
        let y1 = ((ay.max(by) + half + 1.0).ceil() as usize).min(img.h.saturating_sub(1));
        if x1 <= x0 || y1 <= y0 {
            continue;
        }
        let dax = bx - ax;
        let day = by - ay;
        let l2 = (dax * dax + day * day).max(1e-6);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = (((px - ax) * dax + (py - ay) * day) / l2).clamp(0.0, 1.0);
                let qx = ax + dax * t;
                let qy = ay + day * t;
                let d = ((px - qx).powi(2) + (py - qy).powi(2)).sqrt();
                let cov = ((half + 0.7 - d) / 1.4).clamp(0.0, 1.0) * alpha;
                if cov <= 0.0 {
                    continue;
                }
                let base = img.getf(x, y);
                img.setf(x, y, color::mix(base, colour, cov));
                if cov > 0.45 {
                    written += 1;
                }
            }
        }
    }
    written
}

fn stroke_contour(img: &mut Rgb, c: &Contour, width: f32, colour: [f32; 3], alpha: f32) -> usize {
    if c.pts.len() < 3 {
        return 0;
    }
    stroke(img, &c.pts, width, colour, alpha, true)
}

/// Is a world-space point visible, i.e. not inside a nearer part?
pub fn visible(instances: &[Instance], self_id: &str, self_z: i16, p: Vec2) -> bool {
    !instances.iter().any(|o| {
        o.id != self_id
            && o.z > self_z
            && o.role != Role::Frame
            && o.shape.is_some()
            && o.sdf(p) < -0.0015
    })
}

fn px_width(style: &Style, frame_w: usize, scale: f32) -> f32 {
    let base = style.line * (frame_w as f32 / 640.0).clamp(0.55, 2.4);
    let vary = 1.0 + (scale.clamp(0.4, 3.0) - 1.0) * style.line_weight.clamp(0.0, 1.0) * 0.35;
    (base * vary).max(0.0)
}

/// Draw the whole line layer. Returns the number of stroke pixels written.
pub fn draw(
    img: &mut Rgb,
    _structure: &Structure,
    instances: &[Instance],
    field: &ScalarField,
    style: &Style,
    seed: u64,
) -> usize {
    if style.line <= 0.01 {
        return 0;
    }
    let ink = color::ink(style);
    let mut written = 0usize;

    // Silhouette: the composite boundary. This is the strongest line in the
    // frame, so it is drawn a touch heavier and fully opaque.
    let base = px_width(style, img.w, 1.0);
    for c in marching_squares(field, 0.0) {
        written += stroke_contour(img, &c, base * 1.25, ink, 0.92);
    }

    // Interior boundaries, back to front, each kept only where visible.
    for inst in instances {
        if matches!(inst.role, Role::Frame | Role::Detail) || inst.shape.is_none() {
            continue;
        }
        let Some(shape) = &inst.shape else {
            continue;
        };
        let outline = shape.outline(OUTLINE_SAMPLES);
        let world: Vec<Vec2> = outline.pts.iter().map(|p| inst.world.apply(*p)).collect();
        let width = match inst.role {
            Role::Filament => base * 0.7,
            _ => base,
        } * (1.0 + 0.4 * style.line_weight);
        let alpha = if inst.role == Role::Filament { 0.72 } else { 0.80 };

        // Stroke contiguous runs of visible segments, so a partly hidden outline
        // keeps its visible half instead of disappearing.
        let mut run: Vec<Vec2> = Vec::new();
        for i in 0..world.len() {
            let a = world[i];
            let b = world[(i + 1) % world.len()];
            let mid = Vec2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5);
            let vis = visible(instances, &inst.id, inst.z, mid)
                && mid.x > -0.05
                && mid.y > -0.05
                && mid.x < 1.05
                && mid.y < 1.05;
            if vis {
                if run.is_empty() {
                    run.push(a);
                }
                run.push(b);
            } else if run.len() >= 2 {
                let jitter = 0.06 * ((seed ^ inst.z as u64 ^ run.len() as u64) & 7) as f32;
                written += stroke(img, &run, width + jitter, ink, alpha, false);
                run.clear();
            } else {
                run.clear();
            }
        }
        if run.len() >= 2 {
            written += stroke(img, &run, width, ink, alpha, false);
        }
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::Category;
    use crate::synthesis::structure::representation::{ColourSlot, Part, Shape};

    fn mass(id: &str, x: f32, z: i16) -> Part {
        Part::new(id, "mass", Category::Body, Role::Mass, ColourSlot::Skin)
            .with_shape(Shape::limb(
                Vec2::new(x, 0.35),
                Vec2::new(x, 0.65),
                0.05,
                0.05,
            ))
            .with_z(z)
    }

    #[test]
    fn a_stroke_writes_pixels_and_reports_them() {
        let mut img = Rgb::filled(64, 64, [255, 255, 255]);
        let n = stroke(
            &mut img,
            &[Vec2::new(0.1, 0.1), Vec2::new(0.9, 0.5)],
            3.0,
            [0.0, 0.0, 0.0],
            1.0,
            false,
        );
        assert!(n > 10, "{n}");
        assert!(img.get(8, 8)[0] < 200);
    }

    #[test]
    fn a_stroke_outside_the_canvas_changes_nothing() {
        let mut img = Rgb::filled(32, 32, [120, 120, 120]);
        let before = img.clone();
        let n = stroke(
            &mut img,
            &[Vec2::new(1.4, 1.4), Vec2::new(2.0, 2.0)],
            4.0,
            [0.0, 0.0, 0.0],
            1.0,
            false,
        );
        assert_eq!(n, 0);
        assert_eq!(img, before);
    }

    #[test]
    fn visibility_follows_z_and_geometry() {
        let mut s = crate::synthesis::structure::Structure::new(80, 80);
        s.root.children.push(mass("behind", 0.4, 1));
        s.root.children.push(mass("front", 0.4, 5));
        let inst = s.instances();
        let behind = inst.iter().find(|i| i.z == 1).unwrap();
        let front = inst.iter().find(|i| i.z == 5).unwrap();
        let p = Vec2::new(0.4, 0.5);
        assert!(!visible(&inst, &behind.id, behind.z, p), "lower part should be hidden");
        assert!(visible(&inst, &front.id, front.z, p), "top part should be visible");
    }

    #[test]
    fn a_mass_gets_a_silhouette_and_interior_lines() {
        let mut s = crate::synthesis::structure::Structure::new(120, 120);
        s.root.children.push(mass("only", 0.5, 1));
        let field = s.field(80, 0.015);
        let mut img = Rgb::filled(120, 120, [245, 245, 245]);
        let n = draw(&mut img, &s, &s.instances(), &field, &Style::default(), 3);
        assert!(n > 20, "no lines drawn: {n}");
        // The frame is no longer uniform.
        let dark = (0..120)
            .flat_map(|y| (0..120).map(move |x| (x, y)))
            .filter(|(x, y)| img.get(*x, *y)[0] < 120)
            .count();
        assert!(dark > 20, "no dark pixels: {dark}");
    }

    #[test]
    fn a_painterly_style_with_no_line_draws_nothing() {
        let mut s = crate::synthesis::structure::Structure::new(80, 80);
        s.root.children.push(mass("only", 0.5, 1));
        let field = s.field(64, 0.01);
        let mut img = Rgb::filled(80, 80, [200, 200, 200]);
        let before = img.clone();
        let mut style = Style::default();
        style.line = 0.0;
        let n = draw(&mut img, &s, &s.instances(), &field, &style, 1);
        assert_eq!(n, 0);
        assert_eq!(img, before);
    }
}
