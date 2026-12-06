//! The contract between structure and appearance.
//!
//! Structure answers *what is there and what shape it is*. Appearance answers
//! *how that shape is drawn*. The two are joined by exactly the types in this
//! file: a palette, a line and shading description, and a painted frame.
//!
//! This is the seam that makes "anime → watercolour" a change of appearance with
//! byte-identical structure. The revision stage reuses the same `Style` when it
//! decides whether a frame is consistent, so a style is data, not a branch in the
//! renderer.

use crate::image::Rgb;
use crate::prompt::{SemanticIntent, ShadingStyle};
use crate::synthesis::structure::representation::ColourSlot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shading {
    Flat,
    Cel,
    Soft,
    Painterly,
}

impl Shading {
    pub fn from_intent(s: ShadingStyle) -> Shading {
        match s {
            ShadingStyle::Flat => Shading::Flat,
            ShadingStyle::Cel => Shading::Cel,
            ShadingStyle::Soft => Shading::Soft,
            ShadingStyle::Painterly => Shading::Painterly,
        }
    }
}

/// Linear-light colours. Appearance chooses them; structure never does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub skin: [f32; 3],
    pub hair: [f32; 3],
    pub cloth: [f32; 3],
    pub accent: [f32; 3],
    pub prop: [f32; 3],
    pub environment: [f32; 3],
    pub neutral: [f32; 3],
    pub ink: [f32; 3],
    pub sky: [f32; 3],
    pub ground: [f32; 3],
}

impl Palette {
    pub fn slot(&self, slot: ColourSlot) -> [f32; 3] {
        match slot {
            ColourSlot::Skin => self.skin,
            ColourSlot::Hair => self.hair,
            ColourSlot::Cloth => self.cloth,
            ColourSlot::Accent => self.accent,
            ColourSlot::Prop => self.prop,
            ColourSlot::Environment => self.environment,
            ColourSlot::Neutral => self.neutral,
            ColourSlot::Ink => self.ink,
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Palette {
            skin: [0.62, 0.44, 0.34],
            hair: [0.18, 0.12, 0.10],
            cloth: [0.22, 0.26, 0.38],
            accent: [0.68, 0.16, 0.16],
            prop: [0.45, 0.40, 0.34],
            environment: [0.30, 0.33, 0.40],
            neutral: [0.72, 0.70, 0.66],
            ink: [0.06, 0.05, 0.06],
            sky: [0.36, 0.44, 0.62],
            ground: [0.24, 0.22, 0.20],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lighting {
    /// Direction *towards* the light, in image space (`y` down).
    pub dir: [f32; 2],
    /// `0` flat, `1` a hard key.
    pub key: f32,
    pub ambient: f32,
    /// Positive is warm.
    pub warm: f32,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting {
            dir: [-0.45, -0.85],
            key: 0.62,
            ambient: 0.42,
            warm: 0.0,
        }
    }
}

/// Everything appearance needs that is not structure.
#[derive(Clone, Debug, PartialEq)]
pub struct Style {
    /// The style words that were recognised, for reporting and for the
    /// style-consistency evaluator.
    pub names: Vec<String>,
    pub palette: Palette,
    pub shading: Shading,
    /// Stroke width in pixels at 640 px wide.
    pub line: f32,
    /// How much the stroke varies with part scale.
    pub line_weight: f32,
    /// Texture energy, `0..1`.
    pub texture: f32,
    /// Detail density, `0..1`.
    pub detail: f32,
    pub grain: f32,
    pub lighting: Lighting,
}

impl Default for Style {
    fn default() -> Self {
        Style {
            names: Vec::new(),
            palette: Palette::default(),
            shading: Shading::Cel,
            line: 1.4,
            line_weight: 0.5,
            texture: 0.2,
            detail: 0.5,
            grain: 0.0,
            lighting: Lighting::default(),
        }
    }
}

impl Style {
    /// A stable description of the style's own target numbers, so an evaluator
    /// can ask "is the frame drawn in this style?" without knowing the renderer.
    pub fn signature(&self) -> Vec<(String, f32)> {
        vec![
            ("line".into(), self.line),
            ("texture".into(), self.texture),
            ("detail".into(), self.detail),
            ("grain".into(), self.grain),
            ("key".into(), self.lighting.key),
            ("warm".into(), self.lighting.warm),
        ]
    }
}

/// The result of painting a structure.
#[derive(Clone, Debug)]
pub struct Painted {
    pub rgb: Rgb,
    /// Share of pixels touched by any mass.
    pub coverage: f32,
    /// Number of stroke pixels laid down.
    pub lines: usize,
    /// Mean saturation, measured from the frame rather than assumed.
    pub saturation: f32,
    pub notes: Vec<String>,
}

/// Style words the system recognises. Anything else is reported as unplaced
/// rather than silently mapped to a default.
pub const STYLE_WORDS: [&str; 16] = [
    "anime",
    "manga",
    "watercolor",
    "watercolour",
    "painterly",
    "flat",
    "minimal",
    "clean",
    "sketch",
    "lineart",
    "ink",
    "digital",
    "concept",
    "photoreal",
    "retro",
    "vintage",
];

/// Resolve the appearance parameters. Kept here rather than in a renderer so the
/// transform plane and the generation plane share one definition of a style.
pub fn style_from(intent: &SemanticIntent, look: &serde_json::Value) -> Style {
    let mut style = Style::default();
    style.shading = Shading::from_intent(intent.style.shading);
    style.detail = intent.style.detail.clamp(0.0, 1.0);
    style.names = intent.style.names.clone();

    let words: Vec<String> = intent
        .style
        .names
        .iter()
        .map(|s| s.to_ascii_lowercase())
        .collect();
    let has = |w: &str| words.iter().any(|s| s.contains(w));
    if has("watercolor") || has("watercolour") {
        style.texture = 0.72;
        style.line = 0.7;
        style.shading = Shading::Soft;
        style.grain = 0.25;
    }
    if has("manga") || has("lineart") || has("ink") {
        style.line = 2.2;
        style.texture = 0.35;
        style.shading = Shading::Flat;
    }
    if has("flat") || has("minimal") || has("clean") {
        style.texture = 0.06;
        style.line = 1.1;
        style.shading = Shading::Flat;
    }
    if has("painterly") || has("concept") {
        style.texture = 0.55;
        style.line = 0.0;
        style.shading = Shading::Painterly;
    }
    if has("sketch") {
        style.line = 1.6;
        style.texture = 0.45;
    }

    // Palette words become colours; unbound words stay recorded but do not
    // invent a look.
    let mut palette = Palette::default();
    let mut skin: Option<[f32; 3]> = None;
    let mut hair: Option<[f32; 3]> = None;
    for subject in &intent.subjects {
        if let Some(a) = subject.attr(crate::prompt::AttrKey::SkinTone) {
            skin = colour_word(&a.value);
        }
        if let Some(a) = subject.attr(crate::prompt::AttrKey::HairColor) {
            hair = colour_word(&a.value);
        }
        for part in &subject.components {
            let Some(a) = part.attr(crate::prompt::AttrKey::Color) else {
                continue;
            };
            let Some(c) = colour_word(&a.value) else {
                continue;
            };
            if part.category == crate::prompt::Category::Hair {
                hair = Some(c);
            } else if part.category == crate::prompt::Category::Accessory
                || part.category == crate::prompt::Category::Garment
            {
                palette.accent = c;
            }
        }
    }
    if let Some(c) = skin {
        palette.skin = c;
    }
    if let Some(c) = hair {
        palette.hair = c;
    }
    if let Some(v) = look.get("palette").and_then(|p| p.as_array()) {
        let cols: Vec<[f32; 3]> = v
            .iter()
            .filter_map(|s| s.as_str().and_then(hex))
            .collect();
        if cols.len() >= 3 {
            palette.environment = cols[0];
            palette.cloth = cols[1];
            palette.accent = cols[2];
        }
    }
    style.palette = palette;
    style
}

pub fn hex(s: &str) -> Option<[f32; 3]> {
    let s = s.trim().trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ])
}

/// The colour vocabulary the lexicon can produce, as linear-light RGB.
pub fn colour_word(word: &str) -> Option<[f32; 3]> {
    let w = word.trim().to_ascii_lowercase();
    if let Some(c) = hex(&w) {
        return Some(c);
    }
    Some(match w.as_str() {
        "red" | "crimson" => [0.62, 0.10, 0.10],
        "blue" | "cobalt" => [0.12, 0.20, 0.55],
        "green" | "emerald" => [0.10, 0.38, 0.18],
        "yellow" | "gold" | "golden" => [0.72, 0.58, 0.14],
        "orange" | "amber" => [0.70, 0.34, 0.08],
        "purple" | "violet" | "lavender" => [0.36, 0.20, 0.55],
        "pink" | "rose" => [0.72, 0.34, 0.44],
        "brown" => [0.28, 0.18, 0.11],
        "black" => [0.04, 0.04, 0.05],
        "white" | "pale" => [0.90, 0.89, 0.86],
        "grey" | "gray" | "silver" => [0.44, 0.44, 0.46],
        "tan" | "beige" | "cream" => [0.74, 0.66, 0.55],
        "teal" => [0.08, 0.36, 0.38],
        "navy" => [0.07, 0.10, 0.24],
        "olive" => [0.28, 0.30, 0.12],
        "scarlet" => [0.70, 0.08, 0.12],
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_colour_word_is_a_valid_linear_colour() {
        for w in ["red", "blue", "green", "brown", "white", "grey", "gold", "teal"] {
            let c = colour_word(w).unwrap();
            for v in c {
                assert!((0.0..=1.0).contains(&v), "{w} -> {c:?}");
            }
        }
        assert!(colour_word("chartreuse-quasar").is_none());
    }

    #[test]
    fn style_words_change_appearance_not_structure() {
        let mut intent = SemanticIntent {
            source: String::new(),
            subjects: vec![],
            scene: Default::default(),
            style: Default::default(),
            composition: Default::default(),
            relations: vec![],
            negatives: vec![],
            unplaced: vec![],
            bound_nouns: 0,
            conflicts: vec![],
            note: String::new(),
        };
        intent.style.names = vec!["watercolor".into()];
        let water = style_from(&intent, &serde_json::json!({}));
        intent.style.names = vec!["flat".into()];
        let flat = style_from(&intent, &serde_json::json!({}));
        // These are appearance values only; no structure type is involved.
        assert_ne!(water.texture, flat.texture);
        assert_ne!(water.line, flat.line);
    }

    #[test]
    fn a_palette_slot_always_resolves() {
        let p = Palette::default();
        for s in [
            ColourSlot::Skin,
            ColourSlot::Hair,
            ColourSlot::Cloth,
            ColourSlot::Accent,
            ColourSlot::Prop,
            ColourSlot::Environment,
            ColourSlot::Neutral,
            ColourSlot::Ink,
        ] {
            let c = p.slot(s);
            assert!(c.iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
