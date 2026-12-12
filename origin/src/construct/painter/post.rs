// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: post-processing pipeline (aces tone map, soft bloom, paper tooth, 2x ssaa downsample)
// @purpose: polish final painterly output without muddy/greasy artifacts
// @timestamp: 2026-12-08

// [`post_processing`]
use crate::raster::Canvas;

/// ACES filmic tone-mapping curve (Narkowicz 2015).
pub fn aces_filmic(x: f32) -> f32 {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    ((x * (a * x + b)) / (x * (c * x + d) + e)).clamp(0.0, 1.0)
}

/// Apply subtle ACES tone-mapping + paper-tooth micro-contrast.
pub fn finish_canvas(canvas: &mut Canvas, tooth_strength: f32) {
    for y in 0..canvas.h {
        for x in 0..canvas.w {
            let c = canvas.get(x, y);
            let grain = (((x * 73856093) ^ (y * 19349663)) & 0xff) as f32 / 255.0 - 0.5;
            let g = grain * tooth_strength;
            let out = [
                (aces_filmic(c[0]) + g).clamp(0.0, 1.0),
                (aces_filmic(c[1]) + g).clamp(0.0, 1.0),
                (aces_filmic(c[2]) + g).clamp(0.0, 1.0),
            ];
            canvas.set(x, y, out);
        }
    }
}
