//! L0.7 — traces and provenance.
//!
//! Every downstream claim has to be able to say *where it came from*. The
//! vocabulary is deliberately small so that "the model told me" can never be
//! laundered into "it is true": an encoder observation is a different kind of
//! statement from a derivation, and the types keep them apart.

use serde::{Deserialize, Serialize};

/// Where a statement came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Provenance {
    /// Given by the operator: an axiom for this session, not a fact.
    Asserted { by: String },
    /// Produced by evaluation or search inside the substrate.
    Derived { mechanism: String, fuel: u64 },
    /// Produced by the grounding encoder. Never ground truth; the encoder is a
    /// transducer, and its outputs are hypotheses about what it saw.
    Observed { encoder: String, version: String },
    /// Produced by a human-facing surface (a published style, a forum post).
    Published { by: String },
}

impl Provenance {
    pub fn label(&self) -> &'static str {
        match self {
            Provenance::Asserted { .. } => "asserted",
            Provenance::Derived { .. } => "derived",
            Provenance::Observed { .. } => "observed",
            Provenance::Published { .. } => "published",
        }
    }
}

/// One supervised episode: inputs and the outputs a teacher gave for them.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Trace {
    #[serde(default)]
    pub inputs: Vec<u64>,
    #[serde(default)]
    pub outputs: Vec<u64>,
}

impl Trace {
    pub fn pairs(&self) -> impl Iterator<Item = (u64, u64)> + '_ {
        self.inputs
            .iter()
            .copied()
            .zip(self.outputs.iter().copied())
    }

    pub fn is_consistent(&self) -> bool {
        self.inputs.len() == self.outputs.len() && !self.inputs.is_empty()
    }
}

/// A trace plus the account of how it was obtained.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Observation {
    pub at: String,
    pub provenance: Provenance,
    pub trace: Trace,
}

/// A single measured fact about a frame, as the perception plane reports it.
/// Numbers are `f32` because they come from pixels, and calling them exact would
/// be a lie.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Reading {
    pub name: String,
    pub value: f32,
    #[serde(default)]
    pub note: String,
}

pub fn reading(name: &str, value: f32) -> Reading {
    Reading {
        name: name.to_string(),
        value,
        note: String::new(),
    }
}
