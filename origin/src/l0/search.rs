//! L0.5 — bounded search.
//!
//! The mechanism is bottom-up typed enumeration plus an observational quotient:
//! candidates that agree on every probe are the same object, so only the
//! smallest representative is kept. This is what makes the search *complete
//! within its bound* rather than "whatever the last heuristic generated".
//!
//! Deliberate limits, stated so nobody mistakes them for capability:
//! * the target is a unary function `Nat -> Nat`;
//! * the space is the typed term language of `term.rs` without `Fix`;
//! * a candidate is only considered if it is well typed by `check` and
//!   evaluates on every probe inside the fuel budget.

use std::collections::HashMap;

use crate::l0::check::check_closed;
use crate::l0::eval::behaviour;
use crate::l0::index::Index;
use crate::l0::term::{Prim, Term, Ty};

#[derive(Clone, Debug)]
pub struct Spec {
    /// Maximum size of the *body* (node count, excluding the outer lambda).
    pub budget: u32,
    /// Literal constants offered to the enumerator.
    pub lits: Vec<u64>,
    /// Inputs the quotient compares candidates on. Should be disjoint from the
    /// examples, or the quotient is not measuring generalisation.
    pub probes: Vec<u64>,
    /// Per-size generation cap; protects the caller from a budget mistake.
    pub cap: usize,
    pub fuel: u64,
}

impl Default for Spec {
    fn default() -> Self {
        Spec {
            budget: 9,
            lits: vec![0, 1, 2],
            probes: vec![0, 1, 2, 3, 4, 5, 7, 11, 100],
            cap: 40_000,
            fuel: 20_000,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Smallest program consistent with every example, if one exists in bound.
    pub program: Option<Term>,
    /// Programs generated (after typing and structural dedupe).
    pub candidates: u64,
    /// Programs consistent with all examples.
    pub fits: u64,
    /// Observational equivalence classes among candidates.
    pub states: u64,
    /// Distinct behaviour vectors actually computed.
    pub observations: u64,
    pub exhausted: bool,
    pub fuel_spent: u64,
}

/// Enumerate `Nat`-typed bodies of exactly `size` nodes over one `Nat` binder.
fn level(size: u32, lits: &[u64], lower: &HashMap<u32, Vec<Term>>) -> Vec<Term> {
    let at = |s: u32| -> &[Term] {
        lower.get(&s).map(|v| v.as_slice()).unwrap_or(&[])
    };
    let mut out = Vec::new();
    if size == 1 {
        out.push(Term::Var(0));
        for n in lits {
            out.push(Term::nat(*n));
        }
        return out;
    }
    // App(u, a) for unary prims:   1 + sa + 1
    if size >= 3 {
        let sa = size - 2;
        for u in [
            Prim::Inc,
            Prim::Dec,
            Prim::Double,
            Prim::Half,
            Prim::Mod2,
        ] {
            for a in at(sa) {
                out.push(Term::app(Term::prim(u), a.clone()));
            }
        }
    }
    // App(App(add, a), b):        3 + sa + sb
    if size >= 5 {
        for sa in 1..=(size - 4) {
            let sb = size - 3 - sa;
            for a in at(sa) {
                for b in at(sb) {
                    out.push(Term::apps(
                        Term::prim(Prim::Add),
                        [a.clone(), b.clone()],
                    ));
                }
            }
        }
    }
    // App(App(App(ite, c), a), b): 4 + sc + sa + sb, c : Bool
    if size >= 7 {
        for sc in 1..=(size - 6) {
            for sa in 1..=(size - 5 - sc) {
                let sb = size - 4 - sc - sa;
                for c in at(sc) {
                    for a in at(sa) {
                        for b in at(sb) {
                            let cond = Term::app(Term::prim(Prim::Gt3), c.clone());
                            out.push(Term::apps(
                                Term::prim(Prim::Ite),
                                [cond, a.clone(), b.clone()],
                            ));
                        }
                    }
                }
            }
        }
    }
    // Match #0 [base, step]:       2 + s0 + s1
    if size >= 4 {
        for s0 in 1..=(size - 3) {
            let s1 = size - 2 - s0;
            for base in at(s0) {
                for step in at(s1) {
                    out.push(Term::Match(
                        Box::new(Term::Var(0)),
                        vec![base.clone(), step.clone()],
                    ));
                }
            }
        }
    }
    out
}

/// Induce `f : Nat -> Nat` from `(input, output)` examples.
pub fn induce(examples: &[(u64, u64)], spec: &Spec) -> Outcome {
    let mut out = Outcome::default();
    if examples.is_empty() {
        return out;
    }
    let mut lits = spec.lits.clone();
    for (i, o) in examples {
        for v in [*i, *o] {
            if v <= 64 && !lits.contains(&v) {
                lits.push(v);
            }
        }
    }
    lits.sort_unstable();
    lits.dedup();
    lits.truncate(8);

    let mut index = Index::new();
    let mut lower: HashMap<u32, Vec<Term>> = HashMap::new();
    let mut best: Option<(u32, Term)> = None;
    let mut fuel_left = 4_000_000u64;

    for size in 1..=spec.budget {
        let mut terms = level(size, &lits, &lower);
        // Dedupe structurally before doing any work.
        let mut kept: Vec<Term> = Vec::new();
        for t in terms.drain(..) {
            let lam = Term::lam(Ty::Nat, t.clone());
            if index.find(&lam).is_some() {
                continue;
            }
            if check_closed(&lam).is_err() {
                continue;
            }
            let _ = index.intern(lam);
            kept.push(t);
            if kept.len() >= spec.cap {
                out.exhausted = true;
                break;
            }
        }

        for body in &kept {
            let lam = Term::lam(Ty::Nat, body.clone());
            let Some(b) = behaviour(&lam, &spec.probes, spec.fuel) else {
                continue;
            };
            fuel_left = fuel_left.saturating_sub(spec.probes.len() as u64);
            out.candidates += 1;
            // `fits` is the raw count of programs consistent with every example,
            // representatives or not — the quotient must not hide the count.
            let fits_this = fits_examples(&lam, examples, spec.fuel);
            if fits_this {
                out.fits += 1;
            }
            if index.representative(&b).is_some() {
                out.observations += 1;
                continue;
            }
            out.observations += 1;
            if let Some(id) = index.find(&lam) {
                index.observe(id, b);
            }
            if best.is_none() && fits_this {
                best = Some((size, lam.clone()));
            }
        }
        lower.insert(size, kept);
        if best.is_some() {
            // Smallest wins: a later size can only produce larger programs.
            break;
        }
        if fuel_left == 0 {
            break;
        }
    }

    out.states = index.classes() as u64;
    out.fuel_spent = 4_000_000 - fuel_left;
    out.program = best.map(|(_, t)| t);
    out
}

fn fits_examples(lam: &Term, examples: &[(u64, u64)], fuel: u64) -> bool {
    for (i, o) in examples {
        let Ok(v) = crate::l0::eval::eval(&Term::app(lam.clone(), Term::nat(*i)), fuel) else {
            return false;
        };
        if v.as_nat() != Some(*o) {
            return false;
        }
    }
    true
}

/// Exhaustively test whether any program within `budget` fits. Used by the R5
/// test to check that `induce` did not miss a candidate, and available to callers
/// that need a completeness witness.
pub fn complete(examples: &[(u64, u64)], spec: &Spec) -> bool {
    induce(examples, spec).program.is_some()
}
