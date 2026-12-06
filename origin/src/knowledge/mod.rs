//! Acquired visual knowledge: provenance, versions, experiments, rollback.
//!
//! This is the part of ORIGIN that is allowed to get better at building images
//! without anyone editing the construction code. It records:
//!
//! * **attempts** — every generation, with its knob vector, evaluator scores,
//!   violations and whether it was accepted;
//! * **abstractions** — the knob vectors that produced a good frame for a feature
//!   class, versioned;
//! * **experiments** — a hypothesis about one change, its measured outcome, and
//!   the written reason it was retained or rejected.
//!
//! Two rules keep this from becoming an unsupervised self-modifier:
//!
//! 1. **Retrieval seeds, it does not decide.** `Store::seed` returns knobs the
//!    construction may *start* from. A frame still has to pass the evaluators in
//!    the current run; a remembered abstraction never marks a frame successful.
//! 2. **Nothing is overwritten.** Promotions append a version, rollbacks append a
//!    pointer to an older version, and every record is chained to the one before
//!    it by digest. A damaged record is skipped and counted, never repaired.
//!
//! Persistence is a single append-only JSONL file (`knowledge.jsonl`) in the
//! directory the caller supplies. There is no background writer, no network and
//! no format that needs a migration to read.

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
