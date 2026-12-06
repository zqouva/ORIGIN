//! L3 — reasoning mechanisms.
//!
//! Four mechanisms, each one a function over L0 terms or L1 objects and nothing
//! more: analogy, composition, abduction, and refinement. There is no scoring
//! model, no embedding, and no place for a confident sentence — every mechanism
//! returns a term, a ranking, or a refusal.

use crate::l0::eval::{behaviour, eval};
use crate::l0::term::{Prim, Term, Ty};
use crate::l0::trace::Trace;

/// Structural similarity of two terms in `[0, 1]`, by shared node shapes.
pub fn analogy(a: &Term, b: &Term) -> f32 {
    fn shape(t: &Term, out: &mut Vec<u8>) {
        match t {
            Term::Var(_) => out.push(1),
            Term::Lit(_) => out.push(2),
            Term::Prim(p) => {
                out.push(3);
                out.push(*p as u8);
            }
            Term::Lam(_, x) => {
                out.push(4);
                shape(x, out);
            }
            Term::App(x, y) => {
                out.push(5);
                shape(x, out);
                shape(y, out);
            }
            Term::Let(x, y) => {
                out.push(6);
                shape(x, out);
                shape(y, out);
            }
            Term::Match(s, arms) => {
                out.push(7);
                shape(s, out);
                for a in arms {
                    shape(a, out);
                }
            }
            Term::Fix(x) => {
                out.push(8);
                shape(x, out);
            }
        }
    }
    let mut sa = Vec::new();
    let mut sb = Vec::new();
    shape(a, &mut sa);
    shape(b, &mut sb);
    if sa.is_empty() || sb.is_empty() {
        return 0.0;
    }
    // Longest common subsequence over the shape encodings, normalised.
    let mut prev = vec![0usize; sb.len() + 1];
    let mut cur = vec![0usize; sb.len() + 1];
    for i in 1..=sa.len() {
        for j in 1..=sb.len() {
            cur[j] = if sa[i - 1] == sb[j - 1] {
                prev[j - 1] + 1
            } else {
                prev[j].max(cur[j - 1])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
        cur.iter_mut().for_each(|x| *x = 0);
    }
    let lcs = prev[sb.len()] as f32;
    lcs / (sa.len().max(sb.len()) as f32)
}

#[derive(Clone, Debug)]
pub struct Hypothesis {
    pub term: Term,
    pub score: f32,
    pub because: String,
}

/// Abduction: from partial traces, propose programs ranked by how much of the
/// evidence they explain. A hypothesis that explains nothing is not returned.
pub fn abduce(traces: &[Trace], budget: u32, fuel: u64) -> Vec<Hypothesis> {
    let examples: Vec<(u64, u64)> = traces.iter().flat_map(|t| t.pairs()).collect();
    if examples.is_empty() {
        return Vec::new();
    }
    let spec = crate::l0::search::Spec {
        budget,
        lits: vec![0, 1, 2],
        probes: vec![0, 1, 2, 3, 5, 8, 13],
        cap: 20_000,
        fuel,
    };
    let out = crate::l0::search::induce(&examples, &spec);
    let Some(term) = out.program else {
        return Vec::new();
    };
    let mut explained = 0usize;
    for (i, o) in &examples {
        if eval(&Term::app(term.clone(), Term::nat(*i)), fuel)
            .ok()
            .and_then(|v| v.as_nat())
            == Some(*o)
        {
            explained += 1;
        }
    }
    vec![Hypothesis {
        score: explained as f32 / examples.len() as f32,
        because: format!(
            "smallest typed program in bound consistent with {explained}/{} observations",
            examples.len()
        ),
        term,
    }]
}

/// Composition: build `f . g` where both are `Nat -> Nat`.
pub fn compose(outer: &Term, inner: &Term) -> Term {
    Term::lam(
        Ty::Nat,
        Term::app(outer.clone(), Term::app(inner.clone(), Term::Var(0))),
    )
}

/// Refinement: given two candidates, keep the one that survives more probes.
pub fn refine(a: &Term, b: &Term, probes: &[u64], fuel: u64) -> Option<Term> {
    let ba = behaviour(a, probes, fuel)?;
    let bb = behaviour(b, probes, fuel)?;
    let agree = ba.iter().zip(bb.iter()).filter(|(x, y)| x == y).count();
    if agree == probes.len() {
        // Same object; the smaller program is the better description.
        return Some(if a.size() <= b.size() { a.clone() } else { b.clone() });
    }
    None
}

/// A one-line account of what a program does, in the substrate's own terms.
pub fn describe(t: &Term) -> String {
    let mut prims: Vec<&str> = Vec::new();
    fn walk(t: &Term, out: &mut Vec<&'static str>) {
        match t {
            Term::Prim(p) => out.push(p.name()),
            Term::Lam(_, x) | Term::Fix(x) => walk(x, out),
            Term::App(a, b) | Term::Let(a, b) => {
                walk(a, out);
                walk(b, out);
            }
            Term::Match(s, arms) => {
                walk(s, out);
                for a in arms {
                    walk(a, out);
                }
            }
            Term::Var(_) | Term::Lit(_) => {}
        }
    }
    walk(t, &mut prims);
    prims.sort_unstable();
    prims.dedup();
    if prims.is_empty() {
        format!("{t}")
    } else {
        format!("{} using {}", t, prims.join(", "))
    }
}

/// Is this program expressible with primitives only (no recursion)? Used by the
/// search surface to say honestly what it can and cannot reach.
pub fn is_primitive_only(t: &Term) -> bool {
    fn walk(t: &Term) -> bool {
        match t {
            Term::Fix(_) => false,
            Term::Lam(_, x) => walk(x),
            Term::App(a, b) | Term::Let(a, b) => walk(a) && walk(b),
            Term::Match(s, arms) => walk(s) && arms.iter().all(walk),
            _ => true,
        }
    }
    walk(t)
}

/// The identity function, useful as a neutral element for composition.
pub fn identity() -> Term {
    Term::lam(Ty::Nat, Term::Var(0))
}

/// `n -> n + k`
pub fn add_const(k: u64) -> Term {
    Term::apps(
        Term::prim(Prim::Add),
        [Term::Var(0), Term::nat(k)],
    )
    .pipe_lam()
}

trait PipeLam {
    fn pipe_lam(self) -> Term;
}
impl PipeLam for Term {
    fn pipe_lam(self) -> Term {
        Term::lam(Ty::Nat, self)
    }
}
