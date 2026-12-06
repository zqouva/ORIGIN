//! Shading: turning a 2-D distance field into a lit surface.
//!
//! There is no 3-D mesh. The surface normal comes from the gradient of the part's
//! own signed-distance field, lifted into a 2.5-D normal; that is enough to give a
//! limb a rounded form and a flat panel a flat one, and it costs four field
//! samples per pixel. The shading *mode* only changes how the resulting Lambert
//! term is mapped to tone — never the shape.

use crate::geom::Vec2;
use crate::synthesis::style::{Lighting, Shading};

use super::color;

/// 2.5-D normal from a signed distance field. `eps` is in world units.
pub fn normal(sdf: impl Fn(Vec2) -> f32, p: Vec2, eps: f32) -> [f32; 3] {
    let gx = sdf(Vec2::new(p.x + eps, p.y)) - sdf(Vec2::new(p.x - eps, p.y));
    let gy = sdf(Vec2::new(p.x, p.y + eps)) - sdf(Vec2::new(p.x, p.y - eps));
    // The distance field's gradient points outwards; the surface normal points
    // out of the screen, tilted by the slope. A field gradient of ~1 is a 45°
    // slope at this lift, which reads as a soft rounded volume.
    let nx = -(gx / (2.0 * eps)) * 0.45;
    let ny = -(gy / (2.0 * eps)) * 0.45;
    let nz = 1.0;
    let len = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
    [nx / len, ny / len, nz / len]
}

pub fn lambert(n: [f32; 3], lighting: &Lighting) -> f32 {
    let l = color::light_vector(lighting);
    (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).clamp(0.0, 1.0)
}

/// Specular term, Blinn-ish without a half vector: the normal's alignment with
/// the light raised to a roughness-controlled power.
pub fn specular(n: [f32; 3], lighting: &Lighting, roughness: f32) -> f32 {
    let l = color::light_vector(lighting);
    let d = (n[0] * l[0] + n[1] * l[1] + n[2] * l[2]).clamp(0.0, 1.0);
    d.powf(8.0 + 90.0 * roughness.clamp(0.0, 1.0))
}

/// Map a Lambert term to a tone multiplier for the requested mode.
pub fn tone(mode: Shading, lam: f32, key: f32, ambient: f32) -> f32 {
    let k = key.clamp(0.0, 1.0);
    let a = ambient.clamp(0.0, 1.0);
    match mode {
        Shading::Flat => {
            // Almost unlit: enough variation that overlapping parts separate,
            // not enough to read as a sphere.
            a + (1.0 - a) * (0.18 + 0.12 * lam) * (0.4 + 0.6 * k)
        }
        Shading::Cel => {
            // Three hard bands. The thresholds are deliberately uneven: the lit
            // band should be the smallest, as in ink-and-colour work.
            let band = if lam > 0.62 {
                1.0
            } else if lam > 0.30 {
                0.80
            } else {
                0.62
            };
            a + (1.0 - a) * band * (0.55 + 0.65 * k)
        }
        Shading::Soft => a + (1.0 - a) * lam * (0.55 + 0.6 * k),
        Shading::Painterly => {
            // Broader falloff plus a soft shoulder, so the result reads as paint
            // rather than plastic.
            let s = lam.powf(0.75);
            a + (1.0 - a) * s * (0.5 + 0.65 * k)
        }
    }
}

/// Full shade for one surface sample.
pub fn shade(
    mode: Shading,
    base: [f32; 3],
    lam: f32,
    ao: f32,
    spec: f32,
    style: &crate::synthesis::style::Style,
) -> [f32; 3] {
    let t = tone(mode, lam, style.lighting.key, style.lighting.ambient) * ao;
    let mut c = color::scale(base, t);
    if spec > 0.0 {
        let warm = style.lighting.warm;
        let spec_col = [
            color::clamp01(1.0 + 0.08 * warm),
            color::clamp01(1.0 - 0.02 * warm),
            color::clamp01(1.0 - 0.10 * warm),
        ];
        c = color::add(c, color::scale(spec_col, spec * 0.55));
    }
    if mode == Shading::Painterly {
        // Painterly keeps shadow colour instead of going neutral black.
        let shadow = color::scale(style.palette.environment, 0.22);
        c = color::mix(c, color::add(c, shadow), 1.0 - lam.min(0.5));
    }
    color::temperature(c, style.lighting.warm)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::style::Style;

    #[test]
    fn a_flat_field_gives_an_upward_normal() {
        let n = normal(|_| 0.5, Vec2::new(0.5, 0.5), 0.01);
        assert!(n[2] > 0.99, "{n:?}");
    }

    #[test]
    fn a_sloped_field_tilts_the_normal_against_the_slope() {
        // Field increases to the right: the surface rises to the left.
        let n = normal(|p| p.x, Vec2::new(0.5, 0.5), 0.005);
        assert!(n[0] < -0.1, "normal should lean left: {n:?}");
    }

    #[test]
    fn cel_shading_has_three_tone_bands_and_soft_does_not() {
        let cel: Vec<f32> = (0..=20)
            .map(|i| tone(Shading::Cel, i as f32 / 20.0, 0.7, 0.4))
            .collect();
        let mut bands: Vec<f32> = cel.iter().map(|v| (v * 1000.0).round()).collect();
        bands.dedup();
        assert!(bands.len() <= 3, "cel produced {} bands: {bands:?}", bands.len());
        let soft: Vec<f32> = (0..=20)
            .map(|i| tone(Shading::Soft, i as f32 / 20.0, 0.7, 0.4))
            .collect();
        assert!(soft.windows(2).all(|w| w[1] >= w[0] - 1e-6));
        let distinct = soft
            .iter()
            .map(|v| (v * 1000.0).round() as i32)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        assert!(distinct > 5, "soft shading collapsed to {distinct} tones");
    }

    #[test]
    fn more_light_makes_more_tone_and_ambient_sets_the_floor() {
        let dark = tone(Shading::Soft, 0.0, 1.0, 0.2);
        let lit = tone(Shading::Soft, 1.0, 1.0, 0.2);
        assert!(lit > dark);
        assert!(dark >= 0.2 - 1e-6);
    }

    #[test]
    fn shading_stays_in_range_and_keeps_hue_relationships() {
        let style = Style::default();
        let base = [0.7, 0.3, 0.2];
        for mode in [Shading::Flat, Shading::Cel, Shading::Soft, Shading::Painterly] {
            for lam in [0.0, 0.5, 1.0] {
                let c = shade(mode, base, lam, 0.95, 0.0, &style);
                assert!(c.iter().all(|v| (0.0..=1.0).contains(v)), "{mode:?} {c:?}");
                assert!(c[0] >= c[2], "hue flipped: {c:?}");
            }
        }
    }

    #[test]
    fn specular_raises_a_surface_above_its_diffuse_tone() {
        let style = Style::default();
        let base = [0.2, 0.2, 0.2];
        let plain = shade(Shading::Soft, base, 0.5, 1.0, 0.0, &style);
        let shiny = shade(Shading::Soft, base, 0.5, 1.0, 0.8, &style);
        assert!(color::luminance(shiny) > color::luminance(plain));
    }
}
