//! Violations: a named defect with an owner and a repair.
//!
//! A violation is not a low score. It is a claim that a specific thing is wrong,
//! about a specific part of the structure, with the measurement that shows it and
//! — when the defect is structural — the one knob that can move it. A defect with
//! no knob is still reported; pretending it was fixed would be worse than
//! reporting it as unrepairable.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// The seven evaluation questions. They are kept separate because a number that
/// adds them up cannot say which one failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Semantic,
    Structural,
    Geometric,
    Silhouette,
    Composition,
    Style,
    Appearance,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Semantic => "semantic",
            Kind::Structural => "structural",
            Kind::Geometric => "geometric",
            Kind::Silhouette => "silhouette",
            Kind::Composition => "composition",
            Kind::Style => "style",
            Kind::Appearance => "appearance",
        }
    }

    pub const ALL: [Kind; 7] = [
        Kind::Semantic,
        Kind::Structural,
        Kind::Geometric,
        Kind::Silhouette,
        Kind::Composition,
        Kind::Style,
        Kind::Appearance,
    ];

    /// How much this question counts in the weighted mean. Documented, fixed, and
    /// overridden by hard violations: see `Evaluation::passed`.
    pub fn weight(self) -> f32 {
        match self {
            Kind::Semantic => 0.22,
            Kind::Structural => 0.18,
            Kind::Geometric => 0.14,
            Kind::Silhouette => 0.14,
            Kind::Composition => 0.16,
            Kind::Style => 0.08,
            Kind::Appearance => 0.08,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Violation {
    /// Stable within one evaluation: `"{kind}/{what}/{part}"`.
    pub id: String,
    pub kind: Kind,
    /// The structure part the defect belongs to, when there is one.
    pub part: Option<String>,
    /// A knob `construction.rs` actually reads. `None` means "reported, not
    /// repairable by a structural parameter".
    pub knob: Option<String>,
    /// `0..1`; `>= 0.8` is a hard failure that a good average cannot hide.
    pub severity: f32,
    /// What was measured, in the measurement's own units.
    pub evidence: String,
    /// Suggested change to `knob`, in the knob's own units.
    pub delta: f32,
}

impl Violation {
    pub fn new(kind: Kind, what: &str, severity: f32, evidence: impl Into<String>) -> Violation {
        Violation {
            id: format!("{}/{what}", kind.as_str()),
            kind,
            part: None,
            knob: None,
            severity: severity.clamp(0.0, 1.0),
            evidence: evidence.into(),
            delta: 0.0,
        }
    }

    pub fn on(mut self, part: impl Into<String>) -> Violation {
        let p = part.into();
        if !self.id.ends_with(&p) {
            self.id = format!("{}/{p}", self.id);
        }
        self.part = Some(p);
        self
    }

    pub fn fix(mut self, knob: &str, delta: f32) -> Violation {
        self.knob = Some(knob.to_string());
        self.delta = delta;
        self
    }

    pub fn hard(&self) -> bool {
        self.severity >= 0.8
    }
}

/// Knobs the construction stage reads, with the range the solver is allowed to
/// use. The table mirrors `structure::solver::bounds`; it is duplicated here
/// because the solver's table is private, and a revision that ignored the range
/// would push a knob the construction clamps anyway, producing a move that does
/// nothing while claiming a repair.
pub fn knob_bounds(knob: &str) -> Option<(f32, f32)> {
    Some(match knob {
        "figure.dx" | "figure.dy" => (-0.25, 0.25),
        "figure.scale" => (0.5, 1.5),
        "torso.width" => (0.6, 1.5),
        "head.scale" => (0.7, 1.35),
        "arm.l.angle" | "arm.r.angle" | "leg.l.angle" | "leg.r.angle" => (-0.9, 0.9),
        "hair.length" => (0.4, 1.8),
        "hair.turn" => (-1.2, 1.2),
        "prop.scale" => (0.5, 1.6),
        _ => return None,
    })
}

/// Sum of violation severities, saturating at 1. A frame with several moderate
/// defects is not allowed to score like one with none.
pub fn penalty(violations: &[Violation]) -> f32 {
    violations
        .iter()
        .map(|v| v.severity)
        .sum::<f32>()
        .min(1.0)
}

pub fn score_from(violations: &[Violation]) -> f32 {
    1.0 - penalty(violations)
}

pub fn by_kind(violations: &[Violation]) -> BTreeMap<Kind, Vec<Violation>> {
    let mut out: BTreeMap<Kind, Vec<Violation>> = BTreeMap::new();
    for v in violations {
        out.entry(v.kind).or_default().push(v.clone());
    }
    out
}

/// The most severe violation that names a knob, for the revision stage. Ties are
/// broken by id so the choice is deterministic.
pub fn worst_actionable(violations: &[Violation]) -> Option<&Violation> {
    violations
        .iter()
        .filter(|v| v.knob.as_deref().is_some_and(|k| knob_bounds(k).is_some()))
        .max_by(|a, b| {
            a.severity
                .partial_cmp(&b.severity)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.id.cmp(&a.id))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hard_violation_is_hard_at_eight_tenths() {
        let v = Violation::new(Kind::Semantic, "missing/head", 0.85, "no head part");
        assert!(v.hard());
        assert!(!Violation::new(Kind::Style, "line", 0.79, "x").hard());
    }

    #[test]
    fn ids_include_the_part_once() {
        let v = Violation::new(Kind::Structural, "detached", 0.9, "x").on("arm.l");
        assert_eq!(v.id, "structural/detached/arm.l");
        let again = v.clone().on("arm.l");
        assert_eq!(again.id, "structural/detached/arm.l");
    }

    #[test]
    fn only_knobs_construction_reads_are_actionable() {
        let good = Violation::new(Kind::Silhouette, "thin", 0.5, "x").fix("hair.length", 0.2);
        assert!(worst_actionable(&[good]).is_some());
        let bad = Violation::new(Kind::Silhouette, "thin", 0.9, "x").fix("line.width", 0.2);
        assert!(worst_actionable(&[bad]).is_none());
    }

    #[test]
    fn penalties_saturate_and_scores_never_go_negative() {
        let many: Vec<Violation> = (0..5)
            .map(|i| Violation::new(Kind::Appearance, &format!("v{i}"), 0.5, "x"))
            .collect();
        assert_eq!(score_from(&many), 0.0);
    }
}
