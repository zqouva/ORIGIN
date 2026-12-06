//! Revision: one defect, one named parameter, one bounded move.
//!
//! A revision is not a re-render with different global settings and it is not a
//! random restart. It applies the change the violation asked for to the knob the
//! violation named, clamped to the range the construction actually reads. If it
//! cannot name a knob, it refuses — and the defect stays on the report.

use crate::synthesis::structure::construction::Knobs;

use super::violations::{knob_bounds, Violation};

/// Largest single move. A repair should be visible but should not be able to
/// teleport a structure to a different composition between two attempts.
fn max_step(knob: &str) -> f32 {
    match knob {
        "hair.length" | "torso.width" | "figure.scale" | "head.scale" | "prop.scale" => 0.22,
        "figure.dx" | "figure.dy" => 0.12,
        _ => 0.30,
    }
}

/// Apply `violation`'s suggested delta to `knobs`. Returns whether anything
/// changed; `false` means the defect is not reachable by a structural parameter.
pub fn revise(knobs: &mut Knobs, violation: &Violation) -> bool {
    let Some(knob) = violation.knob.as_deref() else {
        return false;
    };
    let Some((lo, hi)) = knob_bounds(knob) else {
        return false;
    };
    if violation.delta.abs() < 1e-6 {
        return false;
    }
    let current = *knobs.get(knob).unwrap_or(&0.0);
    let step = violation.delta.clamp(-max_step(knob), max_step(knob));
    let next = (current + step).clamp(lo, hi);
    if (next - current).abs() < 1e-6 {
        return false;
    }
    knobs.insert(knob.to_string(), next);
    true
}

/// Apply a sequence of moves without evaluating them. Used to replay a recorded
/// attempt onto a fresh knob set (export, provenance, tests).
pub fn replay(knobs: &mut Knobs, moves: &[(String, f32)]) {
    for (k, v) in moves {
        if let Some((lo, hi)) = knob_bounds(k) {
            knobs.insert(k.clone(), v.clamp(lo, hi));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::synthesis::refinement::violations::Kind;
    use crate::synthesis::structure::construction::default_knobs;

    #[test]
    fn revise_changes_exactly_the_named_knob() {
        let mut k = default_knobs();
        let before = k.clone();
        let v = Violation::new(Kind::Silhouette, "thin", 0.6, "x").fix("hair.length", 0.15);
        assert!(revise(&mut k, &v));
        assert!((k["hair.length"] - 1.15).abs() < 1e-5);
        for (name, value) in before {
            if name != "hair.length" {
                assert!((k[&name] - value).abs() < 1e-6, "{name} changed");
            }
        }
    }

    #[test]
    fn revise_clamps_to_the_construction_range_and_step() {
        let mut k = default_knobs();
        let v = Violation::new(Kind::Geometric, "head-ratio", 0.7, "x")
            .fix("head.scale", 5.0);
        assert!(revise(&mut k, &v));
        assert!(k["head.scale"] <= 1.22 + 1e-5, "step not bounded: {}", k["head.scale"]);
        // Drive it to the top and verify it stops at the bound.
        for _ in 0..20 {
            let _ = revise(&mut k, &v);
        }
        assert!(k["head.scale"] <= 1.35 + 1e-6);
    }

    #[test]
    fn a_defect_without_a_knob_is_not_repaired() {
        let mut k = default_knobs();
        let before = k.clone();
        let v = Violation::new(Kind::Style, "texture", 0.4, "x");
        assert!(!revise(&mut k, &v));
        assert_eq!(k, before);
    }

    #[test]
    fn an_unknown_knob_name_is_refused() {
        let mut k = default_knobs();
        let v = Violation::new(Kind::Appearance, "line", 0.4, "x").fix("renderer.line", 0.2);
        assert!(!revise(&mut k, &v));
    }

    #[test]
    fn a_zero_delta_does_not_claim_a_repair() {
        let mut k = default_knobs();
        let v = Violation::new(Kind::Semantic, "x", 0.5, "x").fix("figure.dy", 0.0);
        assert!(!revise(&mut k, &v));
    }
}
