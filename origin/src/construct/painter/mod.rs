//! Painter — Modular Clip-Studio-style mathematical painting engine.
//!
//! Replaces flat polygon fills with:
//! - `color`: temperature-shifted harmony & shadow/highlight hue-shifting
//! - `brush`: arc-length adaptive stroke sampling, pressure/tilt dynamics, bristle tips
//! - `shading`: 2.5D normal/depth fields, cel+soft terminators, subsurface & rim light
//! - `LayerStack`: multi-layer compositing with Multiply/Screen/Overlay/ColorDodge

pub mod brush;
pub mod color;
pub mod shading;

use crate::raster::Canvas;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Multiply,
    Screen,
    Overlay,
    SoftLight,
    ColorDodge,
}

#[derive(Clone, Debug)]
pub struct PaintLayer {
    pub name: String,
    pub canvas: Canvas,
    pub opacity: f32,
    pub mode: BlendMode,
}

impl PaintLayer {
    pub fn new(name: impl Into<String>, w: usize, h: usize, mode: BlendMode, opacity: f32) -> Self {
        PaintLayer {
            name: name.into(),
            canvas: Canvas::new(w, h),
            opacity: opacity.clamp(0.0, 1.0),
            mode,
        }
    }
}

pub struct LayerStack {
    pub w: usize,
    pub h: usize,
    pub layers: Vec<PaintLayer>,
}

impl LayerStack {
    pub fn new(w: usize, h: usize) -> Self {
        LayerStack {
            w: w.max(1),
            h: h.max(1),
            layers: Vec::new(),
        }
    }

    pub fn push(&mut self, layer: PaintLayer) {
        self.layers.push(layer);
    }

    pub fn composite(&self, base_bg: [f32; 3]) -> Canvas {
        let mut out = Canvas::new(self.w, self.h);
        out.fill(base_bg);
        for layer in &self.layers {
            if layer.opacity <= 1e-4 {
                continue;
            }
            for y in 0..self.h.min(layer.canvas.h) {
                for x in 0..self.w.min(layer.canvas.w) {
                    let a = layer.canvas.get_alpha(x, y) * layer.opacity;
                    if a <= 1e-4 {
                        continue;
                    }
                    let dst = out.get(x, y);
                    let src = layer.canvas.get(x, y);
                    let blended = blend_pixel(dst, src, layer.mode);
                    out.blend(x, y, blended, a);
                }
            }
        }
        out
    }
}

fn blend_pixel(dst: [f32; 3], src: [f32; 3], mode: BlendMode) -> [f32; 3] {
    let mut out = [0.0f32; 3];
    for i in 0..3 {
        let d = dst[i].clamp(0.0, 1.0);
        let s = src[i].clamp(0.0, 1.0);
        out[i] = match mode {
            BlendMode::Normal => s,
            BlendMode::Multiply => d * s,
            BlendMode::Screen => 1.0 - (1.0 - d) * (1.0 - s),
            BlendMode::Overlay => {
                if d < 0.5 {
                    2.0 * d * s
                } else {
                    1.0 - 2.0 * (1.0 - d) * (1.0 - s)
                }
            }
            BlendMode::SoftLight => (1.0 - 2.0 * s) * d * d + 2.0 * s * d,
            BlendMode::ColorDodge => {
                if s >= 0.999 {
                    1.0
                } else {
                    (d / (1.0 - s)).min(1.0)
                }
            }
        };
    }
    out
}
