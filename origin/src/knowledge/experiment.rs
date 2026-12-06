//! Experiments: a hypothesis about a construction, tested against a measurement.
//!
//! The knowledge stage is allowed to try a different set of structural parameters.
//! It is not allowed to install one because it is new. An experiment has a
//! baseline, a candidate, the two measured totals, and a decision with a minimum
//! improvement threshold and a written reason. A rejected candidate leaves the
//! baseline exactly as it was.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Outcome {
    pub baseline_total: f32,
    pub candidate_total: f32,
    pub delta: f32,
    pub min_delta: f32,
    pub retained: bool,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Experiment {
    pub id: String,
    pub key: String,
    /// What the change is supposed to fix, in words.
    pub hypothesis: String,
    pub baseline: BTreeMap<String, f32>,
    pub candidate: BTreeMap<String, f32>,
    pub outcome: Option<Outcome>,
}

impl Experiment {
    pub fn new(
        id: impl Into<String>,
        key: impl Into<String>,
        hypothesis: impl Into<String>,
        baseline: BTreeMap<String, f32>,
        candidate: BTreeMap<String, f32>,
    ) -> Experiment {
        Experiment {
            id: id.into(),
            key: key.into(),
            hypothesis: hypothesis.into(),
            baseline,
            candidate,
            outcome: None,
        }
    }

    /// Measure both parameter sets with the caller's evaluator and decide.
    pub fn run<F>(&mut self, mut score: F, min_delta: f32) -> Outcome
    where
        F: FnMut(&BTreeMap<String, f32>) -> f32,
    {
        let baseline_total = score(&self.baseline);
        let candidate_total = score(&self.candidate);
        let outcome = decide(baseline_total, candidate_total, min_delta);
        self.outcome = Some(outcome.clone());
        outcome
    }

    pub fn retained(&self) -> bool {
        self.outcome.as_ref().map(|o| o.retained).unwrap_or(false)
    }

    /// The baseline is immutable by construction; this returns it for the caller
    /// that continues from the experiment.
    pub fn baseline_after(&self) -> &BTreeMap<String, f32> {
        &self.baseline
    }

    /// The parameters worth carrying forward: the candidate only if it was
    /// actually retained.
    pub fn winner(&self) -> &BTreeMap<String, f32> {
        if self.retained() {
            &self.candidate
        } else {
            &self.baseline
        }
    }
}

/// Retain only a candidate that beats the baseline by at least `min_delta`.
///
/// The threshold exists because the evaluators are deterministic but their
/// scores are not continuous in the parameters: a 0.001 gain is inside the
/// measurement's own resolution, and treating it as knowledge would accumulate
/// noise as if it were skill.
pub fn decide(baseline_total: f32, candidate_total: f32, min_delta: f32) -> Outcome {
    let delta = candidate_total - baseline_total;
    let min_delta = min_delta.max(0.0);
    let retained = delta > min_delta + 1e-9;
    let reason = if retained {
        format!(
            "candidate {:.4} beats baseline {:.4} by {:.4}, above the {:.4} threshold",
            candidate_total, baseline_total, delta, min_delta
        )
    } else if delta.abs() <= 1e-9 {
        format!(
            "no change: both measured {:.4}; a tie is not evidence",
            baseline_total
        )
    } else if delta > 0.0 {
        format!(
            "candidate better by only {:.4}, inside the {:.4} threshold; rejected as noise",
            delta, min_delta
        )
    } else {
        format!(
            "candidate worse by {:.4} ({:.4} vs {:.4}); rejected",
            -delta, candidate_total, baseline_total
        )
    };
    Outcome {
        baseline_total,
        candidate_total,
        delta,
        min_delta,
        retained,
        reason,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knobs(v: f32) -> BTreeMap<String, f32> {
        let mut m = BTreeMap::new();
        m.insert("hair.length".to_string(), v);
        m
    }

    #[test]
    fn a_real_improvement_is_retained() {
        let o = decide(0.60, 0.68, 0.02);
        assert!(o.retained, "{}", o.reason);
        assert!((o.delta - 0.08).abs() < 1e-6);
    }

    #[test]
    fn a_tiny_improvement_is_rejected_as_noise() {
        let o = decide(0.60, 0.601, 0.01);
        assert!(!o.retained);
        assert!(o.reason.contains("noise"), "{}", o.reason);
    }

    #[test]
    fn a_tie_is_not_evidence() {
        let o = decide(0.55, 0.55, 0.0);
        assert!(!o.retained);
        assert!(o.reason.contains("tie"), "{}", o.reason);
    }

    #[test]
    fn a_worse_candidate_is_rejected_and_the_baseline_survives() {
        let mut e = Experiment::new("e1", "k1", "longer hair reads better", knobs(1.0), knobs(0.2));
        let before = e.baseline.clone();
        let outcome = e.run(|k| if k[&"hair.length".to_string()] > 0.5 { 0.4 } else { 0.3 }, 0.02);
        assert!(!outcome.retained);
        assert_eq!(e.baseline, before);
        assert_eq!(e.winner(), &before);
        assert!(e.outcome.is_some());
    }

    #[test]
    fn a_retained_candidate_becomes_the_winner() {
        let mut e = Experiment::new("e2", "k1", "scale up", knobs(1.0), knobs(1.2));
        e.run(|k| k[&"hair.length".to_string()] * 0.5, 0.01);
        assert!(e.retained());
        assert_eq!(e.winner()[&"hair.length".to_string()], 1.2);
    }
}
