// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: 2.5d form & lighting shader
// @purpose: cel+soft terminator shading with fresnel rim light
// @timestamp: 2026-12-08

// [`2.5d normal & rim shading`]
use super::color::{rim_tint, shift_highlight, shift_shadow};

#[derive(Clone, Debug)]
pub struct Surface25D {
    pub w: usize,
    pub h: usize,
    pub depth: Vec<f32>,
    pub normals: Vec<[f32; 3]>,
}

impl Surface25D {
    pub fn new(w: usize, h: usize) -> Self {
        let n = w.max(1) * h.max(1);
        Surface25D {
            w: w.max(1),
            h: h.max(1),
            depth: vec![0.0; n],
            normals: vec![[0.0, 0.0, 1.0]; n],
        }
    }
}

// cel + soft terminator with warm light, cool shadow, and fresnel rim (1 - |n.z|)^2.5 (optics)
pub fn shade_pixel(
    base_rgb: [f32; 3],
    normal: [f32; 3],
    light_dir: [f32; 3],
    rim_color: [f32; 3],
    cel_sharpness: f32,
) -> [f32; 3] {
    let ndotl = (normal[0] * light_dir[0] + normal[1] * light_dir[1] + normal[2] * light_dir[2])
        .clamp(-1.0, 1.0);
    // Smooth-stepped cel terminator
    let t = ((ndotl + 0.1) * cel_sharpness).clamp(0.0, 1.0);
    let lit = if ndotl > 0.0 {
        shift_highlight(base_rgb, ndotl * 0.45)
    } else {
        shift_shadow(base_rgb, (-ndotl) * 0.75)
    };
    let shaded = [
        base_rgb[0] * (1.0 - t) + lit[0] * t,
        base_rgb[1] * (1.0 - t) + lit[1] * t,
        base_rgb[2] * (1.0 - t) + lit[2] * t,
    ];
    let fresnel = (1.0 - normal[2].abs()).powf(2.5) * 0.45;
    rim_tint(shaded, rim_color, fresnel)
}
