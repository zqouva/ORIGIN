//! Typed links between entities.
//!
//! The direction of a link is part of its meaning, and it is not the same for
//! every link: for `Part`, `RidesOn`, `Holds`, `Wears`, `Contains` and `Inside`
//! the first entity is the dependent and the second the host; for `Occludes`,
//! `LayerOver` and `Separated` the first entity is the one in front or the one
//! that must stay clear. Writing that down once here is cheaper than every later
//! stage guessing.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    /// `a` is a part of `b` and inherits its transforms.
    Part,
    /// `a` rides on `b`: it moves with it but is not anatomically part of it.
    RidesOn,
    /// `a` is in front of `b` and covers it where they overlap.
    Occludes,
    /// `a` is drawn after `b` without necessarily covering it.
    LayerOver,
    /// `a` and `b` must remain readable as two silhouettes.
    Separated,
    /// `b` holds `a`.
    Holds,
    /// `b` wears `a`.
    Wears,
    /// The region of `a` contains the region of `b`.
    Contains,
    /// `a` is inside the environment `b`.
    Inside,
}

impl Link {
    /// Is the first entity the dependent one?
    pub fn a_is_dependent(self) -> bool {
        matches!(
            self,
            Link::Part | Link::RidesOn | Link::Holds | Link::Wears | Link::Contains | Link::Inside
        )
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Link::Part => "part",
            Link::RidesOn => "rides_on",
            Link::Occludes => "occludes",
            Link::LayerOver => "layer_over",
            Link::Separated => "separated",
            Link::Holds => "holds",
            Link::Wears => "wears",
            Link::Contains => "contains",
            Link::Inside => "inside",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relationship {
    pub link: Link,
    pub a: String,
    pub b: String,
    pub weight: f32,
    /// The clause or rule that produced it.
    pub origin: String,
}

impl Relationship {
    pub fn involves(&self, id: &str) -> bool {
        self.a == id || self.b == id
    }
}
