//! Texture: deterministic value noise and hatching.
//!
//! Texture has to stay *under* the linework, so it is applied during the fill
//! pass, per surface sample, and never as a post-process over the finished frame.
//! Everything here is a pure function of position, seed and material, so the same
//! structure paints the same texture on every run and on every machine.

use super::color;
use super::materials::Material;
use crate::synthesis::style::Style;

fn hash2(x: i32, y: i32, seed: u64) -> f32 {
    let mut h = seed
        ^ (x as i64 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)
        ^ (y as i64 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 29;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^= h >> 32;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

/// Bilinear value noise in `0..1`, period `scale` cells across the unit square.
pub fn value_noise(u: f32, v: f32, scale: f32, seed: u64) -> f32 {
    let x = u * scale;
    let y = v * scale;
    let x0 = x.floor();
    let y0 = y.floor();
    let fx = smooth(x - x0);
    let fy = smooth(y - y0);
    let (xi, yi) = (x0 as i32, y0 as i32);
    let a = hash2(xi, yi, seed);
    let b = hash2(xi + 1, yi, seed);
    let c = hash2(xi, yi + 1, seed);
    let d = hash2(xi + 1, yi + 1, seed);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}

pub fn fbm(u: f32, v: f32, scale: f32, seed: u64, octaves: usize) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut total = 0.0;
    let mut s = scale;
    for o in 0..octaves.max(1) {
        sum += value_noise(u, v, s, seed.wrapping_add(o as u64 * 0x9e37)) * amp;
        total += amp;
        amp *= 0.5;
        s *= 2.0;
    }
    sum / total.max(1e-6)
}

/// A hatch line field: `1` on a stroke, `0` between strokes.
pub fn hatch(u: f32, v: f32, spacing: f32, angle: f32, thickness: f32) -> f32 {
    let (s, c) = angle.sin_cos();
    // The +0.5 puts a stroke centre on the line `u*cos + v*sin = 0` instead of
    // half a spacing away from it.
    let d = (u * c + v * s) / spacing.max(1e-4) + 0.5;
    let f = d - d.floor();
    // Distance to the nearest of the two stroke centres in this cell.
    let edge = (f - 0.5).abs() * 2.0;
    let t = thickness.clamp(0.0, 1.0);
    if t <= 0.0 {
        0.0
    } else {
        ((t - edge) / t.max(1e-4)).clamp(0.0, 1.0)
    }
}

/// Total texture intensity at a point, combining noise and hatch. `0` when the
/// style or the material asks for none, which is what makes texture a real switch
/// rather than a cosmetic blur.
pub fn intensity(material: &Material, style: &Style, u: f32, v: f32, seed: u64) -> f32 {
    let amount = (style.texture * material.texture).clamp(0.0, 1.0);
    if amount <= 1e-4 {
        return 0.0;
    }
    let n = fbm(u, v, 22.0, seed, 3) - 0.5;
    let hatch_amount = material.hatch * style.detail.clamp(0.0, 1.0) * 0.6;
    let h = if hatch_amount > 1e-4 {
        hatch(u, v, 0.020, 0.9, 0.45) * hatch_amount
    } else {
        0.0
    };
    (n * amount * 0.55 + h * 0.35).clamp(-0.5, 0.5)
}

/// Apply texture to a base colour. Multiplicative for pigment, additive for
/// highlights, so a dark cloth gets darker in its weave and a lit edge keeps its
/// value instead of turning grey.
pub fn modulate(base: [f32; 3], material: &Material, style: &Style, u: f32, v: f32, seed: u64) -> [f32; 3] {
    let t = intensity(material, style, u, v, seed);
    if t == 0.0 {
        return base;
    }
    let k = 1.0 + t * 0.55;
    color::scale(base, k)
}

/// Paper grain for the whole frame, applied after fills but before lines.
pub fn grain(u: f32, v: f32, seed: u64, amount: f32) -> f32 {
    if amount <= 1e-4 {
        return 0.0;
    }
    (value_noise(u, v, 320.0, seed ^ 0x51ed) - 0.5) * amount * 0.10
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::appearance::materials::Material;

    fn material(texture: f32, hatch: f32) -> Material {
        Material {
            base: [0.5, 0.5, 0.5],
            roughness: 0.7,
            specular: 0.0,
            texture,
            hatch,
            name: "test",
        }
    }

    #[test]
    fn noise_is_deterministic_and_bounded() {
        let a = value_noise(0.31, 0.72, 40.0, 7);
        let b = value_noise(0.31, 0.72, 40.0, 7);
        assert_eq!(a, b);
        for i in 0..200 {
            let v = value_noise(i as f32 * 0.013, i as f32 * 0.007, 31.0, 3);
            assert!((0.0..=1.0).contains(&v), "{v}");
        }
    }

    #[test]
    fn different_seeds_produce_different_noise() {
        let a = value_noise(0.4, 0.6, 20.0, 1);
        let b = value_noise(0.4, 0.6, 20.0, 2);
        assert_ne!(a, b);
    }

    #[test]
    fn a_zero_texture_style_leaves_the_base_colour_alone() {
        let m = material(1.0, 1.0);
        let mut style = Style::default();
        style.texture = 0.0;
        let base = [0.3, 0.2, 0.1];
        for i in 0..20 {
            let c = modulate(base, &m, &style, i as f32 * 0.05, 0.4, 9);
            assert_eq!(c, base);
        }
    }

    #[test]
    fn a_textured_style_moves_the_colour() {
        let m = material(1.0, 1.0);
        let mut style = Style::default();
        style.texture = 0.8;
        style.detail = 1.0;
        let base = [0.5, 0.5, 0.5];
        let moved = (0..50)
            .filter(|i| modulate(base, &m, &style, *i as f32 * 0.02, 0.3, 5) != base)
            .count();
        assert!(moved > 10, "texture never changed a pixel: {moved}");
    }

    #[test]
    fn hatch_is_periodic_and_has_empty_gaps() {
        let a = hatch(0.0, 0.0, 0.05, 0.0, 0.5);
        let b = hatch(0.05, 0.0, 0.05, 0.0, 0.5);
        assert!((a - b).abs() < 1e-5);
        let on = hatch(0.0, 0.0, 0.05, 0.0, 1.0);
        let off = hatch(0.025, 0.0, 0.05, 0.0, 1.0);
        assert!(on > 0.5 && off < 0.01, "{on} {off}");
    }

    #[test]
    fn film_grain_scales_with_its_amount() {
        let quiet = grain(0.3, 0.4, 1, 0.0);
        let loud = grain(0.3, 0.4, 1, 1.0);
        assert_eq!(quiet, 0.0);
        assert!(loud != 0.0);
    }
}
