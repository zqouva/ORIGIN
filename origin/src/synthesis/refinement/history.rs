//! History: every attempt, and the best one to fall back to.
//!
//! The revision loop is allowed to make things worse locally — a single knob can
//! fix one violation and introduce another. History is what keeps that survivable:
//! each attempt is recorded with its full score vector and the reason it was kept
//! or rejected, and rollback restores the best state, not the last one. The same
//! record is what leaves the refinement stage as evidence for the knowledge store.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::synthesis::structure::construction::Knobs;
use crate::synthesis::structure::Structure;
use crate::synthesis::style::Painted;

use super::evaluation::Evaluation;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Attempt {
    pub round: usize,
    /// `(knob, from, to)` for each move applied in this attempt.
    pub moves: Vec<(String, f32, f32)>,
    pub total: f32,
    pub scores: BTreeMap<String, f32>,
    pub accepted: bool,
    pub hard_violations: usize,
    pub violations: Vec<String>,
    /// Why the loop accepted or rejected it, in one sentence.
    pub reason: String,
}

/// A complete state worth restoring.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub round: usize,
    pub knobs: Knobs,
    pub structure: Structure,
    pub painted: Painted,
    pub evaluation: Evaluation,
}

#[derive(Clone, Debug, Default)]
pub struct History {
    pub attempts: Vec<Attempt>,
    best: Option<Snapshot>,
}

impl History {
    pub fn new() -> History {
        History::default()
    }

    pub fn record(&mut self, attempt: Attempt) {
        self.attempts.push(attempt);
    }

    /// Keep a state only if it is at least as good as the best so far. Ties keep
    /// the earlier state, which makes the outcome independent of iteration order.
    pub fn keep(&mut self, snapshot: Snapshot) -> bool {
        let better = match &self.best {
            None => true,
            Some(b) => snapshot.evaluation.total > b.evaluation.total + 1e-6,
        };
        if better {
            self.best = Some(snapshot);
        }
        better
    }

    pub fn best(&self) -> Option<&Snapshot> {
        self.best.as_ref()
    }

    /// Restore the best state seen. Returns `None` if no attempt was kept, so a
    /// caller cannot silently treat "nothing to roll back to" as success.
    pub fn rollback(&self) -> Option<(Knobs, Structure, Painted, Evaluation)> {
        self.best.as_ref().map(|b| {
            (
                b.knobs.clone(),
                b.structure.clone(),
                b.painted.clone(),
                b.evaluation.clone(),
            )
        })
    }

    pub fn accepted(&self) -> usize {
        self.attempts.iter().filter(|a| a.accepted).count()
    }

    pub fn rejected(&self) -> usize {
        self.attempts.iter().filter(|a| !a.accepted).count()
    }

    /// A compact trail for the API and for the learning record.
    pub fn trail(&self) -> Vec<Attempt> {
        self.attempts.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Rgb;
    use crate::synthesis::refinement::evaluation::Evaluation;

    fn painted() -> Painted {
        Painted {
            rgb: Rgb::filled(8, 8, [200, 200, 200]),
            coverage: 0.2,
            lines: 4,
            saturation: 0.2,
            notes: Vec::new(),
        }
    }

    fn evaluation(total: f32) -> Evaluation {
        Evaluation {
            scores: BTreeMap::new(),
            measures: BTreeMap::new(),
            violations: Vec::new(),
            total,
            passed: total > 0.62,
            limitations: BTreeMap::new(),
        }
    }

    fn snapshot(round: usize, total: f32, structure: Structure) -> Snapshot {
        Snapshot {
            round,
            knobs: Knobs::new(),
            structure,
            painted: painted(),
            evaluation: evaluation(total),
        }
    }

    fn attempt(round: usize, total: f32, accepted: bool) -> Attempt {
        Attempt {
            round,
            moves: vec![("hair.length".into(), 1.0, 1.1)],
            total,
            scores: BTreeMap::new(),
            accepted,
            hard_violations: 0,
            violations: Vec::new(),
            reason: if accepted { "improved" } else { "no improvement" }.into(),
        }
    }

    #[test]
    fn rollback_returns_the_best_attempt_not_the_last() {
        let mut h = History::new();
        h.keep(snapshot(0, 0.50, Structure::new(32, 32)));
        h.keep(snapshot(1, 0.70, Structure::new(32, 32)));
        h.keep(snapshot(2, 0.62, Structure::new(32, 32)));
        h.record(attempt(0, 0.50, true));
        h.record(attempt(1, 0.70, true));
        h.record(attempt(2, 0.62, false));
        let (_, _, _, ev) = h.rollback().expect("a best state exists");
        assert_eq!(ev.total, 0.70);
        assert_eq!(h.accepted(), 2);
        assert_eq!(h.rejected(), 1);
        assert_eq!(h.trail().len(), 3);
    }

    #[test]
    fn a_worse_state_never_replaces_the_best() {
        let mut h = History::new();
        assert!(h.keep(snapshot(0, 0.40, Structure::new(32, 32))));
        assert!(!h.keep(snapshot(1, 0.39, Structure::new(32, 32))));
        assert_eq!(h.best().unwrap().evaluation.total, 0.40);
    }

    #[test]
    fn an_empty_history_rolls_back_to_nothing() {
        let h = History::new();
        assert!(h.rollback().is_none());
    }
}
