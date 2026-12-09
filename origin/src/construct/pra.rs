// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: painterly rendering architecture
// @purpose: 7-stage speedpaint state & composable style profiles
// @timestamp: 2026-12-08

// [`speedpaint stages & style`]
use serde::{Deserialize, Serialize};

use super::curve::Pt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PaintingStage {
    Composition,
    BlockIn,
    Underpainting,
    FormDevelopment,
    Rendering,
    Refinement,
    FinalPass,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleProfile {
    pub id: String,
    pub brush_roundness: f32,
    pub stroke_length_min: f32,
    pub stroke_length_max: f32,
    pub pressure_falloff: f32,
    pub edge_emphasis: f32,
    pub value_contrast: f32,
    pub detail_density: f32,
}

impl Default for StyleProfile {
    fn default() -> Self {
        StyleProfile {
            id: "hanami-default".into(),
            brush_roundness: 0.35,
            stroke_length_min: 8.0,
            stroke_length_max: 28.0,
            pressure_falloff: 0.7,
            edge_emphasis: 0.75,
            value_contrast: 1.15,
            detail_density: 0.65,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BrushStroke {
    pub spine: Vec<Pt>,
    pub width: f32,
    pub opacity: f32,
    pub color: [f32; 3],
    pub stage: PaintingStage,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StageSnapshot {
    pub stage_index: u8,
    pub strokes: Vec<BrushStroke>,
}
