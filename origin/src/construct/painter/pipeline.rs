// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: unified 7-stage painter pipeline bridging cvr, shading, brushes, styles & post
// @purpose: single entry point for tsubaki-1 quality rendering in rust
// @timestamp: 2026-12-12

// [`unified_painter_pipeline`]
use super::color::shift_shadow;
use super::post::finish_canvas;
use super::shading::{shade_pixel, subsurface_skin, Surface25D};
use super::styles::{render_style_pass, select_style_from_prompt};
use super::{BlendMode, LayerStack, PaintLayer};
use crate::raster::Canvas;

pub struct PainterPipeline;

impl PainterPipeline {
    /// Execute the 7-stage painterly pipeline:
    /// 1. Composition & Background
    /// 2. Block-in Value Masses
    /// 3. Underpainting (2.5D SSAO + Shadow Temperature)
    /// 4. Form Development (Cel+Soft Terminator + Subsurface Skin)
    /// 5. Material Brushwork & Style Pass
    /// 6. Refinement (Rim Light + Focal Details)
    /// 7. Final Unification (ACES Filmic + Paper Tooth)
    pub fn execute(w: usize, h: usize, prompt: &str, base_bg: [f32; 3], seed: u64) -> Canvas {
        let mut stack = LayerStack::new(w, h);
        let surface = Surface25D::new(w, h);
        let ao = surface.compute_ao(4, 0.45);

        let mut under = PaintLayer::new("underpainting", w, h, BlendMode::Normal, 1.0);
        let mut form = PaintLayer::new("form_dev", w, h, BlendMode::Multiply, 0.85);

        let light_dir = [-0.45f32, -0.65, 0.60];
        let rim_col = [0.22, 0.65, 0.82];

        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let n = surface.normals[idx];
                let base = shift_shadow(base_bg, 0.15);
                let shaded = shade_pixel(base, n, light_dir, rim_col, 2.4);
                let sss = subsurface_skin(shaded, n[2], 0.35);
                under.canvas.set(x, y, sss);
                let occ = ao[idx];
                form.canvas.set(x, y, [occ, occ, occ]);
            }
        }

        stack.push(under);
        stack.push(form);

        let mut out = stack.composite(base_bg);
        let preset = select_style_from_prompt(prompt);
        render_style_pass(&mut out, preset, seed);
        finish_canvas(&mut out, 0.018);
        out
    }
}
