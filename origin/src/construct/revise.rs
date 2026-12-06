//! Revision: a failed requirement is repaired by changing the construction that
//! caused it.
//!
//! The loop is coordinate ascent over a small set of geometric controls. It is
//! not a random search and it does not tune a score: each failing requirement has
//! a repair that acts on the abstraction responsible for it, the frame is
//! rebuilt and re-evaluated from scratch, and the change is kept only if the set
//! of satisfied requirements grows (or, at equal count, the measured error
//! falls). When no repair exists for a failure, the loop stops and says which
//! failure it could not act on — a bounded, inspectable failure rather than an
//! unbounded search pretending to be optimisation.

use serde::Serialize;

use super::evaluate::Evaluation;
use super::figure::Controls;
use super::Raster;

#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub round: usize,
    /// The requirement that triggered the change.
    pub requirement: String,
    /// The control and its new value.
    pub repair: String,
    pub satisfied_before: usize,
    pub satisfied_after: usize,
    pub kept: bool,
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Trace {
    pub steps: Vec<Step>,
    pub kept: usize,
    pub rejected: usize,
    pub grade_start: f32,
    pub grade_end: f32,
    /// The requirement the loop could not act on, if it stopped early.
    pub stuck_on: Option<String>,
}

/// One repair: the controls to try, and a description of what changed.
fn repair(failure: &str, measured: f32, c: &Controls) -> Option<(Controls, String)> {
    let mut n = c.clone();
    let what = if failure.ends_with("/ponytail") || failure.ends_with("/tail-distinct") {
        n.ponytail_length = (n.ponytail_length * 1.28).min(2.6);
        format!("ponytail_length -> {:.2}", n.ponytail_length)
    } else if failure.contains("/arms") {
        n.arm_lift_r = (n.arm_lift_r + 0.22).min(2.6);
        n.arm_bend = (n.arm_bend + 0.10).min(1.6);
        format!("arm_lift_r -> {:.2}, arm_bend -> {:.2}", n.arm_lift_r, n.arm_bend)
    } else if failure.ends_with("/scale") {
        if measured < 0.06 {
            n.size = (n.size * 1.14).min(2.2);
        } else {
            n.size = (n.size * 0.90).max(0.35);
        }
        format!("size -> {:.2}", n.size)
    } else if failure.ends_with("/in-frame") {
        n.size = (n.size * 0.92).max(0.35);
        n.lean = (n.lean * 0.6).clamp(-0.12, 0.12);
        format!("size -> {:.2}, lean -> {:.2}", n.size, n.lean)
    } else if failure.ends_with("/covers") {
        n.looseness = (n.looseness * 1.30).min(3.0);
        format!("looseness -> {:.2}", n.looseness)
    } else if failure.ends_with("/bow") {
        n.bow_scale = (n.bow_scale * 1.25).min(2.6);
        format!("bow_scale -> {:.2}", n.bow_scale)
    } else if failure.ends_with("/mass") || failure.ends_with("/on-head") {
        n.hair_length = (n.hair_length * 1.15).min(2.4);
        format!("hair_length -> {:.2}", n.hair_length)
    } else {
        return None;
    };
    Some((n, what))
}

/// Rebuild and re-evaluate at most `rounds` times.
pub fn refine<T, B>(
    controls: &mut Controls,
    rounds: usize,
    mut build: B,
) -> (T, Raster, Evaluation, Trace)
where
    B: FnMut(&Controls) -> (T, Raster, Evaluation),
{
    let (mut current, mut raster, mut eval) = build(controls);
    let mut trace = Trace {
        grade_start: eval.grade(),
        ..Trace::default()
    };
    for round in 0..rounds {
        // The first failure that has a repair, not the first failure outright:
        // a missing abstraction cannot be fixed by a parameter, so the loop must
        // look past it instead of stopping on it.
        let mut choice = None;
        for f in eval.requirements.iter().filter(|r| !r.satisfied) {
            if let Some((next, what)) = repair(&f.id, f.measured, controls) {
                if next != *controls {
                    choice = Some((f.id.clone(), next, what));
                    break;
                }
            }
        }
        let Some((id, next, what)) = choice else {
            trace.stuck_on = eval.first_failure().map(|f| f.id.clone());
            break;
        };
        let (candidate, candidate_raster, candidate_eval) = build(&next);
        let before = eval.satisfied;
        let after = candidate_eval.satisfied;
        let improves = after > before
            || (after == before && candidate_eval.error() < eval.error() - 1e-3);
        trace.steps.push(Step {
            round,
            requirement: id.clone(),
            repair: what,
            satisfied_before: before,
            satisfied_after: after,
            kept: improves,
        });
        if improves {
            *controls = next;
            current = candidate;
            raster = candidate_raster;
            eval = candidate_eval;
            trace.kept += 1;
        } else {
            // The controls did not move, so trying the same repair again would
            // repeat an experiment that has already failed. Stop and report.
            trace.rejected += 1;
            trace.stuck_on = Some(id);
            break;
        }
    }
    trace.grade_end = eval.grade();
    (current, raster, eval, trace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell as StdCell;

    #[test]
    fn a_repair_that_does_not_improve_is_rejected() {
        let calls = StdCell::new(0);
        let mut c = Controls::default();
        let (_v, _r, eval, trace) = refine(&mut c, 2, |_c| {
            calls.set(calls.get() + 1);
            let mut e = Evaluation::default();
            e.total = 2;
            e.satisfied = 1;
            e.requirements = vec![super::super::evaluate::Requirement {
                id: "hair/x/ponytail".into(),
                kind: "presence",
                satisfied: false,
                measured: 0.0,
                target: "a tail".into(),
                evidence: "none".into(),
                origin: "test".into(),
            }];
            ((), Raster { w: 1, h: 1, rgb: vec![0, 0, 0], coverage: Default::default() }, e)
        });
        assert_eq!(trace.rejected, 1);
        assert_eq!(trace.kept, 0);
        assert!(calls.get() == 2);
        assert_eq!(eval.satisfied, 1);
    }

    #[test]
    fn a_repair_that_adds_a_satisfied_requirement_is_kept_and_moves_the_control() {
        let mut c = Controls::default();
        let before = c.ponytail_length;
        let (_v, _r, _e, trace) = refine(&mut c, 1, |k| {
            let mut e = Evaluation::default();
            e.total = 1;
            e.satisfied = if k.ponytail_length > before { 1 } else { 0 };
            e.requirements = vec![super::super::evaluate::Requirement {
                id: "hair/x/ponytail".into(),
                kind: "presence",
                satisfied: k.ponytail_length > before,
                measured: 10.0,
                target: "a tail".into(),
                evidence: "measured".into(),
                origin: "test".into(),
            }];
            ((), Raster { w: 1, h: 1, rgb: vec![0, 0, 0], coverage: Default::default() }, e)
        });
        assert_eq!(trace.kept, 1);
        assert!(c.ponytail_length > before);
    }
}
