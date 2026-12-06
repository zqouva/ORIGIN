//! Appearance: painting a structure.
//!
//! `paint` takes a `Structure` and a `Style` and returns pixels. It never builds,
//! moves or resizes a part: every coordinate comes from the structure. That is the
//! separation the architecture requires — the same structure is the input to a
//! cel-shaded frame, a watercolour frame and a flat vector frame, and the only
//! thing that changes between them is this module's configuration.
//!
//! The pass order matters:
//!
//! 1. background gradient (sky/ground from the palette),
//! 2. fills, back to front, each clipped to its own bounding box,
//! 3. paper grain,
//! 4. linework — silhouette, then visible interior boundaries.

pub mod color;
pub mod linework;
pub mod materials;
pub mod shading;
pub mod style;
pub mod texture;

use std::collections::BTreeSet;

use crate::geom::Vec2;
use crate::image::Rgb;
use crate::synthesis::structure::representation::{Instance, Role, Structure};
use crate::synthesis::style::{Painted, Shading, Style};

/// The appearance report is the painted frame plus its measured facts; there is
/// no second type to keep in sync.
pub use crate::synthesis::style::Painted as AppearanceReport;

/// Paint a structure. Deterministic for a given `(structure, style, w, h, seed)`.
pub fn paint(structure: &Structure, style: &Style, w: usize, h: usize, seed: u64) -> Painted {
    let w = w.max(16);
    let h = h.max(16);
    let mut img = Rgb::new(w, h);
    background(&mut img, style, seed);

    let instances = structure.instances();
    let mut covered = vec![false; w * h];
    let mut material_names: BTreeSet<&'static str> = BTreeSet::new();
    let mut unshaped = 0usize;
    for inst in &instances {
        if inst.shape.is_none() && inst.role != Role::Frame {
            unshaped += 1;
        }
        let m = materials::resolve(inst, style);
        material_names.insert(m.name);
        fill_instance(&mut img, inst, style, seed, &mut covered);
    }

    grain(&mut img, style, seed);

    // The composite silhouette is extracted at a working resolution scaled to the
    // frame, not at pixel resolution: a 1 px contour at 640 px is the same shape
    // as a 1 px contour at 1280 px, and this keeps paint under a second.
    let res = ((w.min(h) as f32) * 0.45).clamp(48.0, 190.0) as usize;
    let field = structure.field(res, 0.012);
    let lines = linework::draw(&mut img, structure, &instances, &field, style, seed);

    let total = (w * h) as f32;
    let coverage = covered.iter().filter(|c| **c).count() as f32 / total.max(1.0);
    let saturation = mean_saturation(&img);

    let mut notes = style::describe(style, instances.len());
    notes.push(format!(
        "materials: {}",
        material_names.iter().copied().collect::<Vec<_>>().join(", ")
    ));
    if unshaped > 0 {
        notes.push(format!("{unshaped} part(s) carry no shape and were not painted"));
    }
    if style.shading == Shading::Flat {
        notes.push("shading is banded: interior lines carry the form".into());
    }

    Painted {
        rgb: img,
        coverage,
        lines,
        saturation,
        notes,
    }
}

fn background(img: &mut Rgb, style: &Style, seed: u64) {
    let (w, h) = (img.w, img.h);
    let horizon = 0.62f32;
    let aspect = w as f32 / h as f32;
    let sky = style.palette.sky;
    let ground = style.palette.ground;
    let horizon_colour = color::mix(sky, style.palette.neutral, 0.28);
    let key = style.lighting.key.clamp(0.0, 1.0);
    for y in 0..h {
        let v = (y as f32 + 0.5) / h as f32;
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let mut c = if v < horizon {
                let t = (v / horizon).clamp(0.0, 1.0);
                color::mix(color::scale(sky, 1.12), horizon_colour, t.powf(0.85))
            } else {
                let t = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
                color::mix(color::scale(ground, 1.15), color::scale(ground, 0.68), t)
            };
            // A soft key glow where the light comes from, so the background and
            // the figures agree about the direction of light.
            let du = (u - 0.42) * aspect;
            let dv = v - 0.30;
            let glow = (-(du * du + dv * dv) / 0.20).exp() * key * 0.30;
            c = color::add(c, color::scale([1.0, 0.95, 0.86], glow * 0.35));
            let g = texture::grain(u, v, seed ^ 0x77, style.grain);
            if g != 0.0 {
                c = [
                    color::clamp01(c[0] + g),
                    color::clamp01(c[1] + g),
                    color::clamp01(c[2] + g),
                ];
            }
            img.setf(x, y, color::temperature(c, style.lighting.warm));
        }
    }
}

fn fill_instance(
    img: &mut Rgb,
    inst: &Instance,
    style: &Style,
    seed: u64,
    covered: &mut [bool],
) {
    if inst.role == Role::Frame || inst.shape.is_none() {
        return;
    }
    let Some(bb) = inst.world_bbox() else {
        return;
    };
    let (w, h) = (img.w, img.h);
    let px = 0.5 * (1.0 / w as f32 + 1.0 / h as f32);
    let pad = px * 2.0;
    let x0 = (((bb.x - pad) * w as f32).floor().max(0.0)) as usize;
    let y0 = (((bb.y - pad) * h as f32).floor().max(0.0)) as usize;
    let x1 = ((((bb.x + bb.w + pad) * w as f32).ceil()) as usize).min(w - 1);
    let y1 = ((((bb.y + bb.h + pad) * h as f32).ceil()) as usize).min(h - 1);
    if x1 <= x0 || y1 <= y0 {
        return;
    }
    let material = materials::resolve(inst, style);
    let mode = style.shading;

    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = Vec2::new((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            let d = inst.sdf(p);
            if d > pad {
                continue;
            }
            let cov = (0.5 - d / px).clamp(0.0, 1.0);
            if cov <= 0.0 {
                continue;
            }
            let shaded = if mode == Shading::Flat && inst.role != Role::Detail {
                // Flat needs no normal: one tone plus a slight edge darkening.
                let edge = (-d / (px * 3.0)).clamp(0.0, 1.0);
                let base = color::scale(material.base, 0.94 + 0.06 * edge);
                texture::modulate(base, &material, style, p.x, p.y, seed)
            } else {
                let n = shading::normal(|q| inst.sdf(q), p, px * 1.25);
                let lam = shading::lambert(n, &style.lighting);
                let spec = shading::specular(n, &style.lighting, material.roughness)
                    * material.specular;
                let ao = 0.86 + 0.14 * ((-d / 0.035).clamp(0.0, 1.0));
                let lit = shading::shade(mode, material.base, lam, ao, spec, style);
                texture::modulate(lit, &material, style, p.x, p.y, seed)
            };
            let base = img.getf(x, y);
            img.setf(x, y, color::mix(base, shaded, cov));
            if cov > 0.5 {
                covered[y * w + x] = true;
            }
        }
    }
}

fn grain(img: &mut Rgb, style: &Style, seed: u64) {
    if style.grain <= 1e-4 {
        return;
    }
    let (w, h) = (img.w, img.h);
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            let g = texture::grain(u, v, seed ^ 0x33, style.grain);
            if g == 0.0 {
                continue;
            }
            let c = img.getf(x, y);
            img.setf(
                x,
                y,
                [
                    color::clamp01(c[0] + g),
                    color::clamp01(c[1] + g),
                    color::clamp01(c[2] + g),
                ],
            );
        }
    }
}

fn mean_saturation(img: &Rgb) -> f32 {
    let mut sum = 0.0f32;
    let n = img.w * img.h;
    for y in 0..img.h {
        for x in 0..img.w {
            sum += color::saturation(img.getf(x, y));
        }
    }
    sum / n.max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt::Category;
    use crate::synthesis::structure::representation::{ColourSlot, Part, Shape};

    fn mass_structure() -> Structure {
        let mut s = Structure::new(160, 160);
        s.root.children.push(
            Part::new("torso", "torso", Category::Body, Role::Mass, ColourSlot::Skin)
                .with_shape(Shape::swept(
                    &[Vec2::new(0.5, 0.30), Vec2::new(0.5, 0.70)],
                    &[(0.0, 0.11, 0.11), (1.0, 0.09, 0.09)],
                    10,
                ))
                .with_z(1),
        );
        s
    }

    fn ring(with_hole: bool) -> Structure {
        let mut s = Structure::new(160, 160);
        let mut part = Part::new(
            "ring",
            "ring",
            Category::Accessory,
            Role::Mass,
            ColourSlot::Accent,
        )
        .with_shape(Shape::swept(
            &[Vec2::new(0.36, 0.5), Vec2::new(0.64, 0.5)],
            &[(0.0, 0.10, 0.10), (1.0, 0.10, 0.10)],
            8,
        ))
        .with_z(1);
        if with_hole {
            part.holes.push(Shape::swept(
                &[Vec2::new(0.40, 0.5), Vec2::new(0.60, 0.5)],
                &[(0.0, 0.035, 0.035), (1.0, 0.035, 0.035)],
                6,
            ));
        }
        s.root.children.push(part);
        s
    }

    #[test]
    fn a_palette_slot_determines_the_mass_colour() {
        let s = mass_structure();
        let mut a = Style::default();
        a.palette.skin = [0.80, 0.20, 0.20];
        let mut b = Style::default();
        b.palette.skin = [0.20, 0.20, 0.80];
        let pa = paint(&s, &a, 160, 160, 1);
        let pb = paint(&s, &b, 160, 160, 1);
        let ca = pa.rgb.getf(80, 80);
        let cb = pb.rgb.getf(80, 80);
        assert!(ca[0] > ca[2] + 0.15, "A is not red: {ca:?}");
        assert!(cb[2] > cb[0] + 0.15, "B is not blue: {cb:?}");
    }

    #[test]
    fn cel_and_flat_differ_on_the_same_structure() {
        let s = mass_structure();
        let mut cel = Style::default();
        cel.shading = Shading::Cel;
        let mut flat = Style::default();
        flat.shading = Shading::Flat;
        let a = paint(&s, &cel, 160, 160, 2);
        let b = paint(&s, &flat, 160, 160, 2);
        let differ = (0..160)
            .flat_map(|y| (0..160).map(move |x| (x, y)))
            .filter(|(x, y)| a.rgb.get(*x, *y) != b.rgb.get(*x, *y))
            .count();
        assert!(differ > 100, "cel and flat produced {differ} differing pixels");
        assert_eq!(a.lines, b.lines, "the line layer is style-independent here");
    }

    #[test]
    fn a_mass_gets_lines_and_measurable_coverage() {
        let p = paint(&mass_structure(), &Style::default(), 160, 160, 3);
        assert!(p.lines > 10, "lines {}", p.lines);
        assert!(p.coverage > 0.01 && p.coverage < 0.6, "coverage {}", p.coverage);
        assert!(p.saturation > 0.0);
        assert!(!p.notes.is_empty());
    }

    #[test]
    fn a_hole_is_not_filled() {
        let solid = paint(&ring(false), &Style::default(), 160, 160, 4);
        let holed = paint(&ring(true), &Style::default(), 160, 160, 4);
        let cs = solid.rgb.getf(80, 80);
        let ch = holed.rgb.getf(80, 80);
        // The solid ring is red; the holed one shows background through.
        assert!(cs[0] > cs[2] + 0.1, "solid fill missing: {cs:?}");
        assert!(ch[0] < 0.75, "hole still filled: {ch:?}");
        assert!(
            (ch[0] - cs[0]).abs() > 0.1,
            "hole did not remove the fill: solid {cs:?} holed {ch:?}"
        );
        assert!(holed.coverage < solid.coverage);
    }

    #[test]
    fn painting_is_deterministic() {
        let s = mass_structure();
        let style = Style::default();
        let a = paint(&s, &style, 128, 128, 9);
        let b = paint(&s, &style, 128, 128, 9);
        assert_eq!(a.rgb, b.rgb);
        assert_eq!(a.lines, b.lines);
        assert_eq!(a.coverage, b.coverage);
    }

    #[test]
    fn texture_changes_pixels_without_changing_structure() {
        let s = mass_structure();
        let mut plain = Style::default();
        plain.texture = 0.0;
        let mut rough = Style::default();
        rough.texture = 1.0;
        rough.detail = 1.0;
        let a = paint(&s, &plain, 160, 160, 5);
        let b = paint(&s, &rough, 160, 160, 5);
        let differ = (0..160)
            .flat_map(|y| (0..160).map(move |x| (x, y)))
            .filter(|(x, y)| a.rgb.get(*x, *y) != b.rgb.get(*x, *y))
            .count();
        assert!(differ > 50, "texture changed {differ} pixels");
    }

    #[test]
    fn the_background_is_not_a_constant_grey() {
        let s = Structure::new(120, 120);
        let p = paint(&s, &Style::default(), 120, 120, 6);
        let top = p.rgb.getf(60, 4);
        let bottom = p.rgb.getf(60, 116);
        assert!(
            (top[2] - bottom[2]).abs() > 0.05 || (top[0] - bottom[0]).abs() > 0.05,
            "sky {top:?} ground {bottom:?}"
        );
    }
}
