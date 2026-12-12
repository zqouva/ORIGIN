// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: 2.5d form & lighting shader
// @purpose: cel+soft terminator shading with fresnel rim light
// @timestamp: 2026-12-11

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

// [`ssao_and_sss`]
impl Surface25D {
    /// 2.5D screen-space ambient occlusion over the depth buffer.
    pub fn compute_ao(&self, radius_px: usize, strength: f32) -> Vec<f32> {
        let mut ao = vec![1.0f32; self.w * self.h];
        let r = radius_px as isize;
        let dirs = [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (-1, 1), (1, -1), (-1, -1)];
        for y in 0..self.h {
            for x in 0..self.w {
                let d0 = self.depth[y * self.w + x];
                let mut occ = 0.0f32;
                for &(dx, dy) in &dirs {
                    let nx = (x as isize + dx * r).clamp(0, self.w as isize - 1) as usize;
                    let ny = (y as isize + dy * r).clamp(0, self.h as isize - 1) as usize;
                    let diff = (self.depth[ny * self.w + nx] - d0).max(0.0);
                    occ += (diff * 4.0).min(1.0);
                }
                ao[y * self.w + x] = (1.0 - (occ / dirs.len() as f32) * strength).clamp(0.2, 1.0);
            }
        }
        ao
    }
}

/// Warm subsurface scattering near the shadow terminator for anime skin.
pub fn subsurface_skin(base_rgb: [f32; 3], ndotl: f32, thickness: f32) -> [f32; 3] {
    let band = (-ndotl * ndotl * 12.0).exp() * thickness.clamp(0.0, 1.0);
    [
        (base_rgb[0] + band * 0.24).clamp(0.0, 1.0),
        (base_rgb[1] + band * 0.07).clamp(0.0, 1.0),
        (base_rgb[2] + band * 0.03).clamp(0.0, 1.0),
    ]
}

/// Edge-weight hierarchy: thick outer silhouettes, medium creases, thin lit edges.
pub fn edge_weight(depth_grad: f32, ndotv: f32) -> f32 {
    let sil = (1.0 - ndotv.abs()).powf(2.0) * 2.2;
    let crease = (depth_grad * 3.0).clamp(0.0, 1.5);
    (0.6 + sil + crease).clamp(0.5, 4.0)
}
