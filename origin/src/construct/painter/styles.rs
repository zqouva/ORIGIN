// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: multi-style rendering passes (cel anime, oil, watercolor, ink, gouache, pastel)
// @purpose: support all major illustration styles in viscera
// @timestamp: 2026-12-12

// [`style_presets`]
use crate::construct::mse::StochRng;
use crate::raster::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StylePreset {
    CelAnime,
    PainterlyOil,
    WatercolorWash,
    InkSketch,
    GouacheMatte,
    StorybookPastel,
}

#[derive(Clone, Copy, Debug)]
pub struct StyleParams {
    pub cel_bands: u8,
    pub line_weight: f32,
    pub grain: f32,
    pub wet_bleed: f32,
}

pub fn cel_anime_params() -> StyleParams {
    StyleParams { cel_bands: 3, line_weight: 2.2, grain: 0.01, wet_bleed: 0.05 }
}

pub fn painterly_oil_params() -> StyleParams {
    StyleParams { cel_bands: 0, line_weight: 0.5, grain: 0.04, wet_bleed: 0.45 }
}

pub fn watercolor_wash_params() -> StyleParams {
    StyleParams { cel_bands: 0, line_weight: 1.1, grain: 0.06, wet_bleed: 0.85 }
}

pub fn ink_sketch_params() -> StyleParams {
    StyleParams { cel_bands: 2, line_weight: 2.8, grain: 0.05, wet_bleed: 0.0 }
}

pub fn gouache_matte_params() -> StyleParams {
    StyleParams { cel_bands: 4, line_weight: 1.0, grain: 0.03, wet_bleed: 0.15 }
}

pub fn storybook_pastel_params() -> StyleParams {
    StyleParams { cel_bands: 3, line_weight: 1.6, grain: 0.04, wet_bleed: 0.25 }
}

// [`style_passes`]
pub fn apply_cel_quantize(rgb: [f32; 3], bands: u8) -> [f32; 3] {
    if bands <= 1 {
        return rgb;
    }
    let b = bands as f32;
    [
        (rgb[0] * b).round() / b,
        (rgb[1] * b).round() / b,
        (rgb[2] * b).round() / b,
    ]
}

pub fn apply_oil_impasto(canvas: &mut Canvas, x: usize, y: usize, dx: isize, dy: isize) {
    let nx = (x as isize + dx).clamp(0, canvas.w as isize - 1) as usize;
    let ny = (y as isize + dy).clamp(0, canvas.h as isize - 1) as usize;
    let c0 = canvas.get(x, y);
    let c1 = canvas.get(nx, ny);
    let diff = (c0[0] - c1[0]) + (c0[1] - c1[1]) + (c0[2] - c1[2]);
    let boost = (diff * 0.08).clamp(-0.06, 0.06);
    canvas.set(x, y, [(c0[0] + boost).clamp(0.0, 1.0), (c0[1] + boost).clamp(0.0, 1.0), (c0[2] + boost).clamp(0.0, 1.0)]);
}

pub fn apply_watercolor_bloom(canvas: &mut Canvas, cx: f32, cy: f32, r: f32, rgb: [f32; 3]) {
    let ri = r.ceil() as i32;
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d = ((dx * dx + dy * dy) as f32).sqrt() / r.max(1.0);
            if d > 1.0 { continue; }
            let edge = (d * d).powf(2.0) * 0.35;
            let px = cx as i32 + dx;
            let py = cy as i32 + dy;
            if px >= 0 && py >= 0 && (px as usize) < canvas.w && (py as usize) < canvas.h {
                canvas.blend(px as usize, py as usize, rgb, edge);
            }
        }
    }
}

pub fn apply_ink_crosshatch(canvas: &mut Canvas, x0: i32, y0: i32, x1: i32, y1: i32, spacing: i32, rgb: [f32; 3]) {
    let step = spacing.max(2);
    for y in (y0..=y1).step_by(step as usize) {
        for x in x0..=x1 {
            if x >= 0 && y >= 0 && (x as usize) < canvas.w && (y as usize) < canvas.h {
                canvas.blend(x as usize, y as usize, rgb, 0.45);
            }
        }
    }
}

pub fn apply_gouache_drybrush(canvas: &mut Canvas, cx: usize, cy: usize, r: usize, rgb: [f32; 3], seed: u64) {
    let mut rng = StochRng::new(seed);
    for dy in 0..=r {
        for dx in 0..=r {
            if rng.next_f32() > 0.45 {
                let px = (cx + dx).min(canvas.w - 1);
                let py = (cy + dy).min(canvas.h - 1);
                canvas.blend(px, py, rgb, 0.55);
            }
        }
    }
}

pub fn apply_pastel_grain(canvas: &mut Canvas, strength: f32) {
    for y in 0..canvas.h {
        for x in 0..canvas.w {
            let c = canvas.get(x, y);
            let n = (((x * 374761393) ^ (y * 668265263)) & 0xff) as f32 / 255.0 - 0.5;
            let g = n * strength;
            canvas.set(x, y, [(c[0] + g).clamp(0.0, 1.0), (c[1] + g).clamp(0.0, 1.0), (c[2] + g).clamp(0.0, 1.0)]);
        }
    }
}

pub fn select_style_from_prompt(prompt: &str) -> StylePreset {
    let p = prompt.to_lowercase();
    if p.contains("watercolor") { StylePreset::WatercolorWash }
    else if p.contains("oil") || p.contains("impasto") { StylePreset::PainterlyOil }
    else if p.contains("ink") || p.contains("sketch") { StylePreset::InkSketch }
    else if p.contains("gouache") { StylePreset::GouacheMatte }
    else if p.contains("storybook") || p.contains("pastel") { StylePreset::StorybookPastel }
    else { StylePreset::CelAnime }
}

pub fn render_style_pass(canvas: &mut Canvas, preset: StylePreset, _seed: u64) {
    let params = match preset {
        StylePreset::CelAnime => cel_anime_params(),
        StylePreset::PainterlyOil => painterly_oil_params(),
        StylePreset::WatercolorWash => watercolor_wash_params(),
        StylePreset::InkSketch => ink_sketch_params(),
        StylePreset::GouacheMatte => gouache_matte_params(),
        StylePreset::StorybookPastel => storybook_pastel_params(),
    };
    if params.grain > 0.0 {
        apply_pastel_grain(canvas, params.grain);
    }
}
