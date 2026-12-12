// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: clip studio style brush engine
// @purpose: adaptive bezier sampling & pressure-tapered pigment stamps
// @timestamp: 2026-12-11

// [`brush dynamics & stamping`]
use crate::construct::curve::Pt;
use crate::construct::mse::{OuProcess, StochRng};
use crate::raster::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrushTip {
    GPenSharp,
    SoftRound,
    BristleFlat,
    WatercolorWet,
}

#[derive(Clone, Copy, Debug)]
pub struct BrushSettings {
    pub tip: BrushTip,
    pub base_radius: f32,
    pub opacity: f32,
    pub hardness: f32,
    pub taper_start: f32,
    pub taper_end: f32,
    pub jitter: f32,
}

impl Default for BrushSettings {
    fn default() -> Self {
        BrushSettings {
            tip: BrushTip::SoftRound,
            base_radius: 6.0,
            opacity: 0.75,
            hardness: 0.65,
            taper_start: 0.15,
            taper_end: 0.25,
            jitter: 0.35,
        }
    }
}

// smooth start/end tablet pressure curve
pub fn pressure_at(t: f32, taper_start: f32, taper_end: f32) -> f32 {
    let mut p = 1.0f32;
    if taper_start > 1e-4 && t < taper_start {
        p *= (t / taper_start).clamp(0.05, 1.0).powf(0.65);
    }
    if taper_end > 1e-4 && t > 1.0 - taper_end {
        p *= ((1.0 - t) / taper_end).clamp(0.05, 1.0).powf(0.65);
    }
    p
}

/// Stamp a single brush footprint onto `Canvas`.
pub fn stamp(
    canvas: &mut Canvas,
    center: Pt,
    radius: f32,
    rgb: [f32; 3],
    opacity: f32,
    hardness: f32,
    tip: BrushTip,
) {
    let r = radius.max(0.6);
    let ri = r.ceil() as i32;
    let cx = center.x.round() as i32;
    let cy = center.y.round() as i32;
    let exp = match tip {
        BrushTip::GPenSharp => 0.6,
        BrushTip::SoftRound => 1.8,
        BrushTip::BristleFlat => 1.2,
        BrushTip::WatercolorWet => 2.2,
    };
    for dy in -ri..=ri {
        for dx in -ri..=ri {
            let d = ((dx * dx + dy * dy) as f32).sqrt();
            if d > r {
                continue;
            }
            let norm_d = d / r;
            let falloff = if norm_d <= hardness {
                1.0
            } else {
                let u = (norm_d - hardness) / (1.0 - hardness).max(1e-4);
                (1.0 - u.clamp(0.0, 1.0)).powf(exp)
            };
            let px = cx + dx;
            let py = cy + dy;
            if px >= 0 && py >= 0 && (px as usize) < canvas.w && (py as usize) < canvas.h {
                canvas.blend(px as usize, py as usize, rgb, opacity * falloff);
            }
        }
    }
}

/// Draw a smooth cubic Bezier stroke with adaptive sub-pixel sampling.
pub fn draw_cubic(
    canvas: &mut Canvas,
    p0: Pt,
    p1: Pt,
    p2: Pt,
    p3: Pt,
    rgb: [f32; 3],
    settings: BrushSettings,
    seed: u64,
) {
    let approx_len = p0.dist(p1) + p1.dist(p2) + p2.dist(p3);
    let steps = (approx_len * 2.0).ceil().clamp(8.0, 256.0) as usize;
    let mut rng = StochRng::new(seed);
    let mut ou = OuProcess::new(4.0, settings.jitter);

    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let u = 1.0 - t;
        let x = u * u * u * p0.x
            + 3.0 * u * u * t * p1.x
            + 3.0 * u * t * t * p2.x
            + t * t * t * p3.x;
        let y = u * u * u * p0.y
            + 3.0 * u * u * t * p1.y
            + 3.0 * u * t * t * p2.y
            + t * t * t * p3.y;
        let p = pressure_at(t, settings.taper_start, settings.taper_end);
        let r = (settings.base_radius * p + ou.step(0.04, &mut rng) * 0.3).max(0.6);
        stamp(
            canvas,
            Pt::new(x, y),
            r,
            rgb,
            settings.opacity * p,
            settings.hardness,
            settings.tip,
        );
    }
}

// [`bristle_cluster`]
/// Multi-bristle directional stamp aligned along stroke tangent `(tx, ty)`.
pub fn stamp_bristle_cluster(
    canvas: &mut Canvas,
    center: Pt,
    tangent: Pt,
    radius: f32,
    rgb: [f32; 3],
    opacity: f32,
    bristle_count: usize,
    seed: u64,
) {
    let mut rng = StochRng::new(seed);
    let nx = -tangent.y;
    let ny = tangent.x;
    let n = bristle_count.max(3);
    for i in 0..n {
        let u = (i as f32 / (n - 1) as f32) * 2.0 - 1.0;
        let offset = u * radius * 0.65 + (rng.next_f32() - 0.5) * radius * 0.2;
        let bx = center.x + nx * offset;
        let by = center.y + ny * offset;
        let br = (radius * 0.28 * (1.0 - 0.35 * u.abs())).max(0.6);
        stamp(canvas, Pt::new(bx, by), br, rgb, opacity * (0.7 + 0.3 * rng.next_f32()), 0.5, BrushTip::BristleFlat);
    }
}
