// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: visual_graph/entity module
// @purpose: core implementation for visual_graph/entity
// @timestamp: 2026-12-08

// [`visual_graph/entity`]
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::prompt::Category;

/// The kind of silhouette an entity promises. Structure synthesis uses this to
/// decide whether to build a closed region, a stroke, or a mark inside another
/// region — three different algorithms, not three presets of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Silhouette {
    /// Fills the frame: sky, ground, a wall.
    Frame,
    /// A closed region with an outline: a head, a torso, a bow lobe.
    Mass,
    /// A stroke with varying width: a hair strand, a fold, a highlight ribbon.
    Filament,
    /// A mark inside another entity: an iris, a seam, a button.
    Detail,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entity {
    pub id: String,
    pub label: String,
    pub category: Category,
    pub parent: Option<String>,
    pub children: Vec<String>,
    /// Attribute values flattened for inspection. The typed copy lives in the
    /// intent; this one exists so an operator can be turned into JSON without a
    /// second traversal.
    pub attributes: BTreeMap<String, String>,
    /// Region of influence. A promise, not a placement.
    pub hint: Rect,
    /// Positive is nearer the viewer; the total order that decides coverage.
    pub depth: i16,
    /// How much prompt adherence depends on this entity being right.
    pub importance: f32,
    pub silhouette: Silhouette,
    /// True when the grammar implied it (a head on a figure) rather than the
    /// prompt naming it.
    pub implied: bool,
}

impl Entity {
    pub fn is_figure(&self) -> bool {
        self.category.is_figure()
    }

    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attributes.get(key).map(String::as_str)
    }

    /// Area of the region of influence, as a share of the frame.
    pub fn area(&self) -> f32 {
        self.hint.area()
    }
}
