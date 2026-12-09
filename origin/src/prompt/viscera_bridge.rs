// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: viscera prompt bridge
// @purpose: map semantic intent to viscera lighting/material/stage directives
// @timestamp: 2026-12-08

// [`prompt-to-viscera bridge`]
use serde::{Deserialize, Serialize};

use super::semantic::SemanticIntent;
use super::tags::AttrKey;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VisceraDirective {
    pub original_prompt: String,
    pub key_light_dir: [f32; 3],
    pub rim_light_color: [f32; 3],
    pub shadow_temperature: f32,
    pub edge_sharpness: f32,
    pub detail_focus_entities: Vec<String>,
    pub stage_notes: Vec<String>,
}

pub fn bridge(intent: &SemanticIntent) -> VisceraDirective {
    let dark_bg = intent
        .scene
        .lighting
        .iter()
        .any(|l| l.contains("night") || l.contains("dark") || l.contains("dusk"));
    let rim_light_color = if dark_bg {
        [0.18, 0.62, 0.78]
    } else {
        [0.95, 0.90, 0.82]
    };
    let detail_focus_entities = intent
        .subjects
        .iter()
        .map(|s| s.id.clone())
        .collect::<Vec<_>>();
    let mut stage_notes = vec![
        "1. Composition: solve VisualGraph layout & focal hierarchy".into(),
        "2. Block-in: establish value masses in linear light".into(),
        "3. Underpainting: key light + cool shadow temperature".into(),
        "4. Form development: 2.5D normal & terminator shading".into(),
        "5. Rendering: Clip-Studio-style tapered strokes & Kubelka-Munk pigment".into(),
        "6. Refinement: G-pen focal lineart & specular accents".into(),
        "7. Final pass: edge hierarchy & rim light unification".into(),
    ];
    if let Some(sub) = intent.subjects.first() {
        if let Some(mat) = sub.attr(AttrKey::Material) {
            stage_notes.push(format!("Material focus: {}", mat.value));
        }
    }
    VisceraDirective {
        original_prompt: intent.source.clone(),
        key_light_dir: [-0.45, -0.65, 0.60],
        rim_light_color,
        shadow_temperature: -0.65,
        edge_sharpness: 2.4,
        detail_focus_entities,
        stage_notes,
    }
}
