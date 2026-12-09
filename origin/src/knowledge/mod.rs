// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: knowledge/mod module
// @purpose: core implementation for knowledge/mod
// @timestamp: 2026-12-08

// [`knowledge/mod`]
pub mod abstraction;
pub mod experiment;
pub mod provenance;
pub mod store;

pub use abstraction::{feature_key, Abstraction};
pub use experiment::{decide, Experiment, Outcome};
pub use provenance::{Envelope, Provenance};
pub use store::{Stats, Store, VersionInfo};

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// One generation attempt, as the knowledge stage records it.
///
/// `accepted` means the frame survived refinement in that run. `violations` keeps
/// the identifiers of what was still wrong when it did not, which is what makes a
/// rejected attempt useful evidence later.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttemptRecord {
    pub key: String,
    pub prompt_digest: String,
    pub knobs: BTreeMap<String, f32>,
    pub scores: BTreeMap<String, f32>,
    pub total: f32,
    pub accepted: bool,
    pub violations: Vec<String>,
    pub duration_ms: u64,
    pub generation: u8,
}

impl AttemptRecord {
    pub fn new(key: impl Into<String>, prompt_digest: impl Into<String>) -> AttemptRecord {
        AttemptRecord {
            key: key.into(),
            prompt_digest: prompt_digest.into(),
            knobs: BTreeMap::new(),
            scores: BTreeMap::new(),
            total: 0.0,
            accepted: false,
            violations: Vec::new(),
            duration_ms: 0,
            generation: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_attempt_round_trips_through_json() {
        let mut a = AttemptRecord::new("k1", "digest");
        a.knobs.insert("head.scale".into(), 1.1);
        a.scores.insert("structure".into(), 0.8);
        a.total = 0.8;
        a.accepted = true;
        let text = serde_json::to_string(&a).unwrap();
        let back: AttemptRecord = serde_json::from_str(&text).unwrap();
        assert_eq!(a, back);
    }
}
