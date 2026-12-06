//! Colour arithmetic for appearance.
//!
//! Palette values are display-space RGB in `0..1`, the same space `image::Rgb`
//! stores. Shading multiplies them; tone mapping clamps them. Doing arithmetic in
//! display space is a deliberate simplification: it is predictable, cheap, and it
//! keeps a stroke's colour exactly what the palette said. Everything that *selects*
//! a colour lives in `materials`, so this module has no opinion about style.

use crate::synthesis::style::{Lighting, Style};

pub fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

pub fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

pub fn scale(c: [f32; 3], k: f32) -> [f32; 3] {
    [clamp01(c[0] * k), clamp01(c[1] * k), clamp01(c[2] * k)]
}

pub fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [clamp01(a[0] + b[0]), clamp01(a[1] + b[1]), clamp01(a[2] + b[2])]
}

pub fn luminance(c: [f32; 3]) -> f32 {
    0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]
}

pub fn saturation(c: [f32; 3]) -> f32 {
    let mx = c[0].max(c[1]).max(c[2]);
    let mn = c[0].min(c[1]).min(c[2]);
    if mx <= 1e-5 {
        0.0
    } else {
        (mx - mn) / mx
    }
}

pub fn saturate(c: [f32; 3], amount: f32) -> [f32; 3] {
    let l = luminance(c);
    [
        clamp01(l + (c[0] - l) * amount),
        clamp01(l + (c[1] - l) * amount),
        clamp01(l + (c[2] - l) * amount),
    ]
}

/// Contrast about mid-grey.
pub fn contrast(c: [f32; 3], amount: f32) -> [f32; 3] {
    [
        clamp01((c[0] - 0.5) * amount + 0.5),
        clamp01((c[1] - 0.5) * amount + 0.5),
        clamp01((c[2] - 0.5) * amount + 0.5),
    ]
}

/// Warm/cool shift from the lighting intent. Positive is warm.
pub fn temperature(c: [f32; 3], warm: f32) -> [f32; 3] {
    [
        clamp01(c[0] * (1.0 + 0.10 * warm)),
        clamp01(c[1] * (1.0 + 0.01 * warm)),
        clamp01(c[2] * (1.0 - 0.12 * warm)),
    ]
}

/// The ink the line layer draws with: the palette's ink, pulled towards the
/// ambient shadow so strokes sit in the frame's light rather than on top of it.
pub fn ink(style: &Style) -> [f32; 3] {
    let base = style.palette.ink;
    let shadow = scale(style.palette.environment, 0.20);
    mix(base, shadow, 0.35)
}

/// A light-direction vector in 2.5-D: `z` gives the normal its lift.
pub fn light_vector(lighting: &Lighting) -> [f32; 3] {
    let x = lighting.dir[0];
    let y = lighting.dir[1];
    let z = 0.62 + 0.3 * (1.0 - lighting.key).clamp(0.0, 1.0);
    let n = (x * x + y * y + z * z).sqrt().max(1e-6);
    [x / n, y / n, z / n]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mixing_endpoints_returns_the_endpoints() {
        let a = [0.1, 0.2, 0.3];
        let b = [0.9, 0.8, 0.7];
        assert_eq!(mix(a, b, 0.0), a);
        assert_eq!(mix(a, b, 1.0), b);
    }

    #[test]
    fn saturation_of_a_grey_is_zero() {
        assert_eq!(saturation([0.4, 0.4, 0.4]), 0.0);
        assert!(saturation([0.9, 0.2, 0.2]) > 0.7);
    }

    #[test]
    fn temperature_moves_red_and_blue_in_opposite_directions() {
        let c = [0.5, 0.5, 0.5];
        let warm = temperature(c, 1.0);
        let cool = temperature(c, -1.0);
        assert!(warm[0] > c[0] && warm[2] < c[2]);
        assert!(cool[0] < c[0] && cool[2] > c[2]);
    }

    #[test]
    fn light_vector_is_normalised_and_points_up_the_frame() {
        let l = light_vector(&Lighting::default());
        let n = (l[0] * l[0] + l[1] * l[1] + l[2] * l[2]).sqrt();
        assert!((n - 1.0).abs() < 1e-5);
        assert!(l[1] < 0.0, "default light comes from above: {l:?}");
        assert!(l[2] > 0.0, "light has a viewer-side component: {l:?}");
    }

    #[test]
    fn every_operation_stays_in_range() {
        let c = [0.98, 0.02, 0.5];
        for v in [
            scale(c, 3.0),
            add(c, c),
            saturate(c, 4.0),
            contrast(c, 3.0),
            temperature(c, 5.0),
        ] {
            assert!(v.iter().all(|x| (0.0..=1.0).contains(x)), "{v:?}");
        }
    }
}
