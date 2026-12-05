//! Constraints: what the finished image must satisfy.
//!
//! A constraint is not a quality score. It is a proposition about the image that
//! can be *checked*, with the clause or rule that produced it attached. The
//! refinement engine (stage 5) evaluates these; the composition planner already
//! uses them to reject a layout. Keeping them as data rather than closures means
//! a violation can be reported to a person and traced to a phrase.
//!
//! `objective` says which part of image quality a constraint belongs to. There is
//! deliberately no single total: prompt adherence, structure, composition and
//! style are different questions, and a number that adds them up hides which one
//! failed.

use serde::{Deserialize, Serialize};

use crate::geom::{Axis, Rect};
use crate::prompt::Category;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Objective {
    /// The prompt said it; the image must contain it.
    Adherence,
    /// Anatomy, topology and proportions.
    Structure,
    /// Placement, balance, readability at frame scale.
    Composition,
    /// Palette, line and rendering behaviour.
    Style,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ConstraintKind {
    /// The entity's region must lie inside `region`.
    Within { entity: String, region: Rect },
    /// `outer` must cover `inner`.
    Contains { outer: String, inner: String },
    /// `upper` must be above `lower` by at least `min_gap` (normalised height).
    Above {
        upper: String,
        lower: String,
        min_gap: f32,
    },
    /// `front` must be painted over `back` where they overlap.
    Occludes { front: String, back: String },
    /// `a` and `b` must keep this size relationship along `axis`.
    Ratio {
        a: String,
        b: String,
        axis: Axis,
        min: f32,
        max: f32,
    },
    /// How many entities of a category must be present.
    Count {
        category: Category,
        min: u8,
        max: u8,
    },
    /// The entity's dominant hue must be within `tolerance` degrees of `hue`.
    Hue {
        entity: String,
        hue: f32,
        tolerance: f32,
    },
    /// Share of the frame the entity's silhouette must occupy.
    SilhouetteShare { entity: String, min: f32, max: f32 },
    /// Two entities must not touch: at least `min_gap` of frame between them.
    Separated { a: String, b: String, min_gap: f32 },
}

impl ConstraintKind {
    /// Every entity id the constraint refers to.
    pub fn targets(&self) -> Vec<&str> {
        match self {
            ConstraintKind::Within { entity, .. } => vec![entity.as_str()],
            ConstraintKind::Contains { outer, inner } => vec![outer.as_str(), inner.as_str()],
            ConstraintKind::Above { upper, lower, .. } => vec![upper.as_str(), lower.as_str()],
            ConstraintKind::Occludes { front, back } => vec![front.as_str(), back.as_str()],
            ConstraintKind::Ratio { a, b, .. } => vec![a.as_str(), b.as_str()],
            ConstraintKind::Count { .. } => Vec::new(),
            ConstraintKind::Hue { entity, .. } => vec![entity.as_str()],
            ConstraintKind::SilhouetteShare { entity, .. } => vec![entity.as_str()],
            ConstraintKind::Separated { a, b, .. } => vec![a.as_str(), b.as_str()],
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ConstraintKind::Within { .. } => "within",
            ConstraintKind::Contains { .. } => "contains",
            ConstraintKind::Above { .. } => "above",
            ConstraintKind::Occludes { .. } => "occludes",
            ConstraintKind::Ratio { .. } => "ratio",
            ConstraintKind::Count { .. } => "count",
            ConstraintKind::Hue { .. } => "hue",
            ConstraintKind::SilhouetteShare { .. } => "silhouette_share",
            ConstraintKind::Separated { .. } => "separated",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Constraint {
    pub id: String,
    pub kind: ConstraintKind,
    /// How much a violation matters, in `(0, 3]`.
    pub weight: f32,
    /// The prompt clause or grammar rule that produced it.
    pub origin: String,
    pub objective: Objective,
}

impl Constraint {
    pub fn new(id: impl Into<String>, kind: ConstraintKind, weight: f32, origin: &str) -> Constraint {
        Constraint {
            id: id.into(),
            kind,
            weight,
            origin: origin.to_string(),
            objective: Objective::Structure,
        }
    }

    pub fn with_objective(mut self, objective: Objective) -> Constraint {
        self.objective = objective;
        self
    }
}
