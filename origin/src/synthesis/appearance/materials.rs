//! Materials: which surface a part is made of, and what that means for light.
//!
//! Material is the one appearance decision structure deliberately leaves open
//! (`Part.attrs`, `Part.tint`). Resolving it here means the same structure can be
//! painted as a matte flat illustration or a specular one without touching a
//! single spine.

use crate::prompt::Category;
use crate::synthesis::structure::representation::{ColourSlot, Instance, Role};
use crate::synthesis::style::{colour_word, Style};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Display-space base colour.
    pub base: [f32; 3],
    pub roughness: f32,
    /// Strength of the specular term, `0..1`.
    pub specular: f32,
    /// How strongly texture noise modulates the base.
    pub texture: f32,
    /// Hatch density contribution, `0..1`.
    pub hatch: f32,
    pub name: &'static str,
}

impl Material {
    pub fn new(base: [f32; 3], name: &'static str) -> Material {
        Material {
            base,
            roughness: 0.7,
            specular: 0.05,
            texture: 0.25,
            hatch: 0.0,
            name,
        }
    }
}

/// Resolve a part's material from its colour slot, its prompt tint, and the
/// material words the intent attached to it. Nothing is guessed from the part's
/// id: an unknown part is a neutral matte surface, not a preset.
pub fn resolve(inst: &Instance, style: &Style) -> Material {
    let base = style.palette.slot(inst.slot);
    let base = inst
        .tint
        .as_deref()
        .and_then(colour_word)
        .map(|c| super::color::mix(base, c, 0.75))
        .unwrap_or(base);

    let word = inst
        .attrs
        .get("material")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    let words: Vec<String> = style.names.iter().map(|s| s.to_ascii_lowercase()).collect();
    let watercolour = words.iter().any(|s| s.contains("watercolor") || s.contains("watercolour"));
    let ink = words.iter().any(|s| s.contains("manga") || s.contains("ink") || s.contains("lineart"));
    let flat = words.iter().any(|s| s.contains("flat") || s.contains("minimal") || s.contains("clean"));

    let mut m = Material::new(base, "matte");
    match word.as_str() {
        "metal" | "metallic" | "steel" | "silver" | "gold" => {
            m.name = "metal";
            m.roughness = 0.22;
            m.specular = 0.85;
            m.texture = 0.08;
        }
        "glass" => {
            m.name = "glass";
            m.roughness = 0.10;
            m.specular = 0.95;
            m.texture = 0.02;
        }
        "fabric" | "cloth" | "cotton" | "wool" | "silk" => {
            m.name = "fabric";
            m.roughness = 0.85;
            m.specular = 0.04;
            m.texture = 0.45;
            m.hatch = 0.55;
        }
        "wood" => {
            m.name = "wood";
            m.roughness = 0.7;
            m.specular = 0.12;
            m.texture = 0.65;
            m.hatch = 0.20;
        }
        "stone" | "concrete" => {
            m.name = "stone";
            m.roughness = 0.9;
            m.specular = 0.03;
            m.texture = 0.55;
            m.hatch = 0.15;
        }
        "paper" => {
            m.name = "paper";
            m.roughness = 0.95;
            m.specular = 0.0;
            m.texture = 0.35;
        }
        "" => {
            // No material word: the category decides, because a hair mass behaves
            // more like a filament than like skin under any light.
            match (inst.category, inst.slot) {
                (Category::Hair, _) => {
                    m.name = "hair";
                    m.roughness = 0.42;
                    m.specular = 0.35;
                    m.texture = 0.30;
                    m.hatch = 0.45;
                }
                (_, ColourSlot::Skin) => {
                    m.name = "skin";
                    m.roughness = 0.55;
                    m.specular = 0.18;
                    m.texture = 0.08;
                }
                (Category::Garment, _) | (_, ColourSlot::Cloth) => {
                    m.name = "fabric";
                    m.roughness = 0.88;
                    m.specular = 0.04;
                    m.texture = 0.42;
                    m.hatch = 0.50;
                }
                (Category::Environment, _) => {
                    m.name = "scenery";
                    m.roughness = 0.92;
                    m.specular = 0.02;
                    m.texture = 0.30;
                    m.hatch = 0.10;
                }
                (_, ColourSlot::Ink) => {
                    m.name = "ink";
                    m.roughness = 0.6;
                    m.specular = 0.0;
                    m.texture = 0.0;
                }
                _ => {}
            }
        }
        _ => {
            // An unrecognised material word is reported by the caller through
            // `Painted.notes`; here it stays a matte surface.
            m.name = "matte";
        }
    }

    if inst.role == Role::Detail {
        m.specular = 0.0;
        m.texture = 0.0;
        m.hatch = 0.0;
    }
    if watercolour {
        m.texture = (m.texture + 0.45).min(1.0);
        m.specular *= 0.3;
    }
    if ink {
        m.hatch = (m.hatch + 0.35).min(1.0);
    }
    if flat {
        m.texture *= 0.4;
        m.specular *= 0.4;
    }
    m
}

/// A short human-readable description, used in the appearance report.
pub fn describe(inst: &Instance, style: &Style) -> String {
    format!("{}:{}", inst.id, resolve(inst, style).name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Vec2;
    use crate::synthesis::geometry::transforms::Transform;
    use crate::synthesis::structure::representation::Shape;

    fn inst(category: Category, slot: ColourSlot, tint: Option<&str>, attrs: &[(&str, &str)]) -> Instance {
        let mut a = std::collections::BTreeMap::new();
        for (k, v) in attrs {
            a.insert(k.to_string(), v.to_string());
        }
        Instance {
            id: "p".into(),
            label: "part".into(),
            category,
            role: Role::Mass,
            slot,
            world: Transform::identity(),
            shape: Some(Shape::limb(Vec2::new(0.2, 0.2), Vec2::new(0.8, 0.8), 0.1, 0.1)),
            holes: vec![],
            z: 1,
            depth: 0,
            attrs: a,
            tint: tint.map(str::to_string),
        }
    }

    #[test]
    fn a_material_word_changes_the_light_response() {
        let style = Style::default();
        let metal = resolve(&inst(Category::Prop, ColourSlot::Prop, None, &[("material", "metal")]), &style);
        let fabric = resolve(&inst(Category::Garment, ColourSlot::Cloth, None, &[("material", "fabric")]), &style);
        assert!(metal.specular > fabric.specular * 5.0);
        assert!(fabric.texture > metal.texture);
    }

    #[test]
    fn a_tint_word_overrides_the_slot_colour() {
        let style = Style::default();
        let plain = resolve(&inst(Category::Accessory, ColourSlot::Accent, None, &[]), &style);
        let red = resolve(&inst(Category::Accessory, ColourSlot::Accent, Some("red"), &[]), &style);
        assert_ne!(plain.base, red.base);
        assert!(red.base[0] > red.base[2], "red tint is not red: {:?}", red.base);
    }

    #[test]
    fn an_unknown_material_degrades_to_matte_instead_of_inventing_one() {
        let m = resolve(&inst(Category::Prop, ColourSlot::Prop, None, &[("material", "unobtainium")]), &Style::default());
        assert_eq!(m.name, "matte");
    }

    #[test]
    fn detail_marks_carry_no_specular_or_hatch() {
        let mut i = inst(Category::Body, ColourSlot::Ink, None, &[]);
        i.role = Role::Detail;
        let m = resolve(&i, &Style::default());
        assert_eq!(m.specular, 0.0);
        assert_eq!(m.hatch, 0.0);
    }

    #[test]
    fn the_style_changes_material_handling_without_changing_the_material() {
        let i = inst(Category::Garment, ColourSlot::Cloth, None, &[]);
        let mut water = Style::default();
        water.names = vec!["watercolor".into()];
        let mut manga = Style::default();
        manga.names = vec!["manga".into()];
        let w = resolve(&i, &water);
        let m = resolve(&i, &manga);
        assert!(w.texture > m.texture);
        assert!(m.hatch >= w.hatch);
    }
}
