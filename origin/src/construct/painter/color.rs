// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: color harmony & temperature shifting
// @purpose: shift shadows cool and highlights warm
// @timestamp: 2026-12-08

// [`temperature & rim tint`]
pub fn shift_shadow(rgb: [f32; 3], strength: f32) -> [f32; 3] {
    let s = strength.clamp(0.0, 1.0);
    let cool = [0.18, 0.22, 0.42];
    [
        (rgb[0] * (1.0 - 0.55 * s) + cool[0] * 0.25 * s).clamp(0.0, 1.0),
        (rgb[1] * (1.0 - 0.50 * s) + cool[1] * 0.25 * s).clamp(0.0, 1.0),
        (rgb[2] * (1.0 - 0.30 * s) + cool[2] * 0.35 * s).clamp(0.0, 1.0),
    ]
}

pub fn shift_highlight(rgb: [f32; 3], strength: f32) -> [f32; 3] {
    let s = strength.clamp(0.0, 1.0);
    let warm = [1.0, 0.97, 0.90];
    [
        (rgb[0] + (warm[0] - rgb[0]) * s * 0.65).clamp(0.0, 1.0),
        (rgb[1] + (warm[1] - rgb[1]) * s * 0.60).clamp(0.0, 1.0),
        (rgb[2] + (warm[2] - rgb[2]) * s * 0.45).clamp(0.0, 1.0),
    ]
}

pub fn rim_tint(base: [f32; 3], rim_color: [f32; 3], fresnel: f32) -> [f32; 3] {
    let f = fresnel.clamp(0.0, 1.0);
    [
        (base[0] * (1.0 - f) + rim_color[0] * f).clamp(0.0, 1.0),
        (base[1] * (1.0 - f) + rim_color[1] * f).clamp(0.0, 1.0),
        (base[2] * (1.0 - f) + rim_color[2] * f).clamp(0.0, 1.0),
    ]
}
