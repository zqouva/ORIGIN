//! The types that carry visual intent.
//!
//! This is the first data contract in the pipeline. Everything after it reads
//! these types and nothing else: the intent graph does not see the prompt string,
//! the composition planner does not see the lexicon, and the synthesis stages do
//! not see the planner's candidates. Each stage can therefore be tested on its
//! own, with a hand-built value of the type before it, which is the only way the
//! later stages can be trusted.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::relations::Proposition;
use super::tags::{AttrKey, Category};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attribute {
    pub value: String,
    /// How strongly the prompt asserted it, in `[0.1, 3.0]`.
    pub weight: f32,
    /// The clause or rule that produced it.
    pub evidence: String,
}

impl Attribute {
    pub fn new(value: &str, weight: f32, evidence: impl Into<String>) -> Attribute {
        Attribute {
            value: value.to_string(),
            weight,
            evidence: evidence.into(),
        }
    }
}

/// An anatomical, hair, garment or accessory part of a subject.
///
/// Components are hierarchical by `parent`. `char-1/hair/ponytail` is not a
/// second subject; it is a part that must move when the head moves, and the
/// structure solver relies on that.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Component {
    pub id: String,
    pub noun: String,
    pub category: Category,
    pub parent: String,
    pub attributes: BTreeMap<AttrKey, Attribute>,
    pub importance: f32,
}

impl Component {
    pub fn attr(&self, key: AttrKey) -> Option<&Attribute> {
        self.attributes.get(&key)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Limb {
    LeftArm,
    RightArm,
    LeftLeg,
    RightLeg,
    Head,
    Torso,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    Raised,
    Extended,
    Bent,
    Resting,
    Waving,
    Reaching,
    Running,
    /// The limb holds a named component.
    Holding(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LimbPose {
    pub limb: Limb,
    pub action: Action,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pose {
    /// `0` is a symmetrical standing pose, `1` is fully asymmetric.
    pub dynamic: f32,
    pub descriptors: Vec<String>,
    pub limbs: Vec<LimbPose>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subject {
    pub id: String,
    pub noun: String,
    pub category: Category,
    pub count: u8,
    pub attributes: BTreeMap<AttrKey, Attribute>,
    pub components: Vec<Component>,
    pub pose: Pose,
    pub importance: f32,
}

impl Subject {
    pub fn attr(&self, key: AttrKey) -> Option<&Attribute> {
        self.attributes.get(&key)
    }

    pub fn component(&self, noun: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.noun == noun)
    }

    /// Components whose category is `category`, in creation order.
    pub fn of(&self, category: Category) -> Vec<&Component> {
        self.components
            .iter()
            .filter(|c| c.category == category)
            .collect()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Framing {
    #[default]
    Unspecified,
    CloseUp,
    Portrait,
    Cowboy,
    FullBody,
    Wide,
    ThreeQuarter,
}

impl Framing {
    /// Share of the frame height the figure should occupy.
    pub fn figure_height(self) -> f32 {
        match self {
            Framing::CloseUp => 0.78,
            Framing::Portrait => 0.62,
            Framing::Cowboy => 0.80,
            Framing::FullBody => 0.92,
            Framing::Wide => 0.50,
            Framing::ThreeQuarter => 0.72,
            Framing::Unspecified => 0.68,
        }
    }

    /// Where the head sits, as a share of the frame height from the top.
    pub fn head_at(self) -> f32 {
        match self {
            Framing::CloseUp => 0.05,
            Framing::FullBody | Framing::Wide => 0.10,
            _ => 0.08,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LineStyle {
    None,
    Clean,
    Sketch,
    Painterly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShadingStyle {
    Flat,
    Cel,
    Soft,
    Painterly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleIntent {
    /// The style words as written, in order.
    pub names: Vec<String>,
    pub line: LineStyle,
    pub shading: ShadingStyle,
    /// `0` is sparse, `1` is dense. Drives detail-operator density.
    pub detail: f32,
}

impl Default for StyleIntent {
    fn default() -> Self {
        StyleIntent {
            names: Vec::new(),
            line: LineStyle::Clean,
            shading: ShadingStyle::Cel,
            detail: 0.5,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SceneIntent {
    pub environment: Option<Component>,
    pub lighting: Vec<String>,
    pub mood: Vec<String>,
    pub effects: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CompositionIntent {
    pub framing: Framing,
    /// The entity the frame is organised around. Usually the subject's head.
    pub focus: Option<String>,
    /// `0` is centred, `1` is fully asymmetric.
    pub balance: f32,
    pub perspective: String,
}

impl Default for CompositionIntent {
    fn default() -> Self {
        CompositionIntent {
            framing: Framing::Unspecified,
            focus: None,
            balance: 0.35,
            perspective: "eye_level".into(),
        }
    }
}

/// The whole of what the prompt meant. Serialisable so every stage can be
/// inspected from the API without a second representation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SemanticIntent {
    pub source: String,
    pub subjects: Vec<Subject>,
    pub scene: SceneIntent,
    pub style: StyleIntent,
    pub composition: CompositionIntent,
    pub relations: Vec<Proposition>,
    pub negatives: Vec<String>,
    /// Noun and property words the lexicon did not contain. Coverage is
    /// measured from this, not estimated.
    pub unplaced: Vec<String>,
    /// Nouns the lexicon did bind, counted per occurrence.
    pub bound_nouns: usize,
    /// Contradictions the normaliser had to resolve.
    pub conflicts: Vec<String>,
    pub note: String,
}

impl SemanticIntent {
    pub fn subject(&self) -> Option<&Subject> {
        self.subjects.first()
    }

    pub fn all_components(&self) -> Vec<&Component> {
        let mut v: Vec<&Component> = Vec::new();
        for s in &self.subjects {
            for c in &s.components {
                v.push(c);
            }
        }
        if let Some(e) = &self.scene.environment {
            v.push(e);
        }
        v
    }

    /// Fraction of the content words the lexicon understood: bound nouns over
    /// bound nouns plus unplaced words. This is the honest prompt-coverage
    /// number — it is computed, not asserted, and it falls when a prompt uses a
    /// word the tables do not contain.
    pub fn coverage(&self) -> f32 {
        let total = self.bound_nouns + self.unplaced.len();
        if total == 0 {
            return 0.0;
        }
        self.bound_nouns as f32 / total as f32
    }
}
