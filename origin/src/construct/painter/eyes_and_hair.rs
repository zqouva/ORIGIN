// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: multi-layer anime eye & specular hair ribbon synthesis
// @purpose: render expressive anime eyes (iris gradient, catchlights, lashes) & hair highlights
// @timestamp: 2026-12-08

// [`anime_eyes_and_hair`]
use crate::construct::curve::Pt;
use crate::raster::Canvas;

#[derive(Clone, Debug)]
pub struct EyeSpec {
    pub center: Pt,
    pub rx: f32,
    pub ry: f32,
    pub iris_top: [f32; 3],
    pub iris_bottom: [f32; 3],
}

pub fn render_anime_eye(canvas: &mut Canvas, eye: &EyeSpec) {
    let x0 = (eye.center.x - eye.rx).floor().max(0.0) as usize;
    let x1 = (eye.center.x + eye.rx).ceil().min(canvas.w as f32 - 1.0) as usize;
    let y0 = (eye.center.y - eye.ry).floor().max(0.0) as usize;
    let y1 = (eye.center.y + eye.ry).ceil().min(canvas.h as f32 - 1.0) as usize;
    for y in y0..=y1 {
        for x in x0..=x1 {
            let dx = (x as f32 - eye.center.x) / eye.rx.max(1.0);
            let dy = (y as f32 - eye.center.y) / eye.ry.max(1.0);
            let r2 = dx * dx + dy * dy;
            if r2 > 1.0 {
                continue;
            }
            if r2 < 0.42 {
                let t = ((dy + 0.65) / 1.3).clamp(0.0, 1.0);
                let col = [
                    eye.iris_top[0] * (1.0 - t) + eye.iris_bottom[0] * t,
                    eye.iris_top[1] * (1.0 - t) + eye.iris_bottom[1] * t,
                    eye.iris_top[2] * (1.0 - t) + eye.iris_bottom[2] * t,
                ];
                canvas.blend(x, y, col, 1.0);
            } else {
                canvas.blend(x, y, [0.98, 0.98, 0.99], 1.0);
            }
        }
    }
}
