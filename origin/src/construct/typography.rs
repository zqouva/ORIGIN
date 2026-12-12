// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: poster typography & full-body contrapposto rig for viscera
// @purpose: render hand-inked lettering alongside full-body dynamic poses
// @timestamp: 2026-12-08

// [`poster_typography`]
use crate::construct::curve::Pt;

#[derive(Clone, Debug)]
pub struct PosterText {
    pub text: String,
    pub origin: Pt,
    pub size_px: f32,
    pub color: [f32; 3],
    pub ink_jitter: f32,
}

impl PosterText {
    /// Convert each character into stroke segments (drawn with brush, not system fonts).
    pub fn stroke_segments(&self) -> Vec<(Pt, Pt)> {
        let mut segs = Vec::new();
        let s = self.size_px;
        for (idx, ch) in self.text.chars().enumerate() {
            let x = self.origin.x + idx as f32 * s * 0.72;
            let y = self.origin.y;
            match ch.to_ascii_uppercase() {
                'M' => {
                    segs.push((Pt::new(x, y + s), Pt::new(x, y)));
                    segs.push((Pt::new(x, y), Pt::new(x + s * 0.3, y + s * 0.5)));
                    segs.push((Pt::new(x + s * 0.3, y + s * 0.5), Pt::new(x + s * 0.6, y)));
                    segs.push((Pt::new(x + s * 0.6, y), Pt::new(x + s * 0.6, y + s)));
                }
                'E' => {
                    segs.push((Pt::new(x, y), Pt::new(x, y + s)));
                    segs.push((Pt::new(x, y), Pt::new(x + s * 0.5, y)));
                    segs.push((Pt::new(x, y + s * 0.5), Pt::new(x + s * 0.4, y + s * 0.5)));
                    segs.push((Pt::new(x, y + s), Pt::new(x + s * 0.5, y + s)));
                }
                'O' => {
                    segs.push((Pt::new(x, y), Pt::new(x + s * 0.5, y)));
                    segs.push((Pt::new(x + s * 0.5, y), Pt::new(x + s * 0.5, y + s)));
                    segs.push((Pt::new(x + s * 0.5, y + s), Pt::new(x, y + s)));
                    segs.push((Pt::new(x, y + s), Pt::new(x, y)));
                }
                'W' => {
                    segs.push((Pt::new(x, y), Pt::new(x + s * 0.15, y + s)));
                    segs.push((Pt::new(x + s * 0.15, y + s), Pt::new(x + s * 0.3, y + s * 0.5)));
                    segs.push((Pt::new(x + s * 0.3, y + s * 0.5), Pt::new(x + s * 0.45, y + s)));
                    segs.push((Pt::new(x + s * 0.45, y + s), Pt::new(x + s * 0.6, y)));
                }
                _ => {
                    segs.push((Pt::new(x, y + s), Pt::new(x + s * 0.4, y)));
                }
            }
        }
        segs
    }
}

// [`full_body_rig`]
#[derive(Clone, Debug)]
pub struct FullBodyRig {
    pub head_tilt_deg: f32,
    pub shoulder_tilt_deg: f32,
    pub hip_tilt_deg: f32,
    pub left_hand: Pt,
    pub right_hand: Pt,
    pub left_knee: Pt,
    pub right_knee: Pt,
}

impl Default for FullBodyRig {
    fn default() -> Self {
        FullBodyRig {
            head_tilt_deg: -8.0,
            shoulder_tilt_deg: -6.0,
            hip_tilt_deg: 7.0,
            left_hand: Pt::new(0.22, 0.36),
            right_hand: Pt::new(0.68, 0.56),
            left_knee: Pt::new(0.32, 0.78),
            right_knee: Pt::new(0.62, 0.84),
        }
    }
}
