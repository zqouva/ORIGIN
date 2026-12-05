//! L0.2 — static checking.
//!
//! The checker is the substrate's only gatekeeper: nothing below `eval` may run
//! an unchecked term, and `eval` is allowed to assume the `check` invariants.
//! Two properties are enforced beyond simple typing:
//!
//! * **Totality of recursion.** `Fix` is only legal in the guarded Nat-fold
//!   shape `Lam Nat. Lam Nat. Match #0 [base, step]`, and inside `step` the
//!   recursive variable may appear only applied to the predecessor. Every call
//!   therefore descends on a structurally smaller natural, so evaluation
//!   terminates without relying on fuel.
//! * **Exhaustive matching.** `Match` on `Nat` has exactly two arms, on `Bool`
//!   exactly two; there is no default and no unreachable arm.

use crate::l0::term::{Term, Ty};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TypeError {
    Unbound(u32),
    Mismatch { expected: Ty, found: Ty },
    NotAFunction { found: Ty },
    ArityMismatch { expected: usize, found: usize, prim: &'static str },
    NonExhaustive { ty: Ty, arms: usize },
    ArmMismatch { first: Ty, other: Ty },
    UnguardedFix { why: &'static str },
    FreeVar(u32),
}

impl std::fmt::Display for TypeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            TypeError::Unbound(i) => write!(f, "unbound variable #{i}"),
            TypeError::Mismatch { expected, found } => {
                write!(f, "expected {expected}, found {found}")
            }
            TypeError::NotAFunction { found } => write!(f, "{found} is not a function"),
            TypeError::ArityMismatch {
                expected,
                found,
                prim,
            } => write!(f, "{prim} expects {expected} arguments, got {found}"),
            TypeError::NonExhaustive { ty, arms } => {
                write!(f, "match on {ty} has {arms} arms")
            }
            TypeError::ArmMismatch { first, other } => {
                write!(f, "match arms disagree: {first} vs {other}")
            }
            TypeError::UnguardedFix { why } => write!(f, "unguarded fix: {why}"),
            TypeError::FreeVar(i) => write!(f, "term is not closed: #{i} is free"),
        }
    }
}

impl std::error::Error for TypeError {}

/// Infer the type of `term` in `ctx` (innermost binder last).
pub fn infer(term: &Term, ctx: &mut Vec<Ty>) -> Result<Ty, TypeError> {
    match term {
        Term::Var(i) => {
            let n = ctx.len();
            if (*i as usize) < n {
                Ok(ctx[n - 1 - *i as usize].clone())
            } else {
                Err(TypeError::Unbound(*i))
            }
        }
        Term::Lit(l) => Ok(match l {
            crate::l0::term::Lit::Nat(_) => Ty::Nat,
            crate::l0::term::Lit::Bool(_) => Ty::Bool,
            crate::l0::term::Lit::Sym(_) => Ty::Sym,
        }),
        Term::Prim(p) => Ok(p.ty()),
        Term::Lam(param, body) => {
            ctx.push(param.clone());
            let out = infer(body, ctx);
            ctx.pop();
            Ok(Ty::arrow(param.clone(), out?))
        }
        Term::Let(a, b) => {
            let ta = infer(a, ctx)?;
            ctx.push(ta);
            let tb = infer(b, ctx);
            ctx.pop();
            tb
        }
        Term::App(f, x) => {
            let tf = infer(f, ctx)?;
            let (dom, cod) = match tf {
                Ty::Fun(dom, cod) => (dom, cod),
                other => return Err(TypeError::NotAFunction { found: other }),
            };
            let tx = infer(x, ctx)?;
            if *dom != tx {
                return Err(TypeError::Mismatch {
                    expected: *dom,
                    found: tx,
                });
            }
            Ok(*cod)
        }
        Term::Match(scrut, arms) => {
            let ts = infer(scrut, ctx)?;
            match ts {
                Ty::Nat => {
                    if arms.len() != 2 {
                        return Err(TypeError::NonExhaustive {
                            ty: Ty::Nat,
                            arms: arms.len(),
                        });
                    }
                    let t0 = infer(&arms[0], ctx)?;
                    ctx.push(Ty::Nat);
                    let t1 = infer(&arms[1], ctx);
                    ctx.pop();
                    let t1 = t1?;
                    if t0 != t1 {
                        return Err(TypeError::ArmMismatch { first: t0, other: t1 });
                    }
                    Ok(t0)
                }
                Ty::Bool => {
                    if arms.len() != 2 {
                        return Err(TypeError::NonExhaustive {
                            ty: Ty::Bool,
                            arms: arms.len(),
                        });
                    }
                    let t0 = infer(&arms[0], ctx)?;
                    let t1 = infer(&arms[1], ctx)?;
                    if t0 != t1 {
                        return Err(TypeError::ArmMismatch { first: t0, other: t1 });
                    }
                    Ok(t0)
                }
                other => Err(TypeError::NonExhaustive {
                    ty: other,
                    arms: arms.len(),
                }),
            }
        }
        Term::Fix(inner) => {
            guard(term)?;
            let t = infer(inner, ctx)?;
            let want = Ty::arrow(
                Ty::arrow(Ty::Nat, Ty::Nat),
                Ty::arrow(Ty::Nat, Ty::Nat),
            );
            if t != want {
                return Err(TypeError::UnguardedFix {
                    why: "fix body must be (Nat -> Nat) -> Nat -> Nat",
                });
            }
            Ok(Ty::arrow(Ty::Nat, Ty::Nat))
        }
    }
}

/// Check a closed term.
pub fn check_closed(term: &Term) -> Result<Ty, TypeError> {
    let mut ctx = Vec::new();
    let ty = infer(term, &mut ctx)?;
    if term.is_closed() {
        Ok(ty)
    } else {
        Err(TypeError::FreeVar(term.free_vars(0) - 1))
    }
}

/// Structural guard analysis. Validates the shape of `Fix` and confines the
/// recursive variable to applications against the predecessor.
pub fn guard(term: &Term) -> Result<(), TypeError> {
    let Term::Fix(outer) = term else {
        return Err(TypeError::UnguardedFix {
            why: "not a fixpoint",
        });
    };
    let Term::Lam(param, inner) = outer.as_ref() else {
        return Err(TypeError::UnguardedFix {
            why: "fix must abstract the function itself",
        });
    };
    if *param != Ty::arrow(Ty::Nat, Ty::Nat) {
        return Err(TypeError::UnguardedFix {
            why: "the fixpoint binder must be Nat -> Nat",
        });
    }
    let Term::Lam(Ty::Nat, body) = inner.as_ref() else {
        return Err(TypeError::UnguardedFix {
            why: "fix must abstract a second Nat",
        });
    };
    let Term::Match(scrut, arms) = body.as_ref() else {
        return Err(TypeError::UnguardedFix {
            why: "fix body must destructure its argument",
        });
    };
    if !matches!(scrut.as_ref(), Term::Var(0)) {
        return Err(TypeError::UnguardedFix {
            why: "fix body must match on its argument",
        });
    }
    if arms.len() != 2 {
        return Err(TypeError::UnguardedFix {
            why: "nat match needs two arms",
        });
    }
    // Base arm: the fixpoint is #1 (no predecessor is in scope), and it may not
    // be used at all — there is no smaller argument to give it.
    guard_arm(&arms[0], 1, None)?;
    // Step arm: #0 is the predecessor, #1 the argument, #2 the fixpoint.
    guard_arm(&arms[1], 2, Some(0))?;
    Ok(())
}

fn guard_arm(t: &Term, rec: u32, pred: Option<u32>) -> Result<(), TypeError> {
    match t {
        Term::Var(i) => {
            if *i == rec {
                Err(TypeError::UnguardedFix {
                    why: "recursive call is not applied to the predecessor",
                })
            } else {
                Ok(())
            }
        }
        Term::App(f, x) => {
            if let Term::Var(i) = f.as_ref() {
                if *i == rec {
                    let ok = match (x.as_ref(), pred) {
                        (Term::Var(j), Some(p)) => *j == p,
                        _ => false,
                    };
                    return if ok {
                        Ok(())
                    } else {
                        Err(TypeError::UnguardedFix {
                            why: "recursive call is not applied to the predecessor",
                        })
                    };
                }
            }
            guard_arm(f, rec, pred)?;
            guard_arm(x, rec, pred)
        }
        Term::Lam(_, b) => guard_arm(b, rec + 1, pred.map(|p| p + 1)),
        Term::Fix(outer) => {
            let Term::Lam(_, inner) = outer.as_ref() else {
                return Err(TypeError::UnguardedFix {
                    why: "nested fix must abstract a Nat",
                });
            };
            let Term::Lam(_, body) = inner.as_ref() else {
                return Err(TypeError::UnguardedFix {
                    why: "nested fix must abstract a Nat",
                });
            };
            guard_arm(body, rec + 2, pred.map(|p| p + 2))
        }
        Term::Let(a, b) => {
            guard_arm(a, rec, pred)?;
            guard_arm(b, rec + 1, pred.map(|p| p + 1))
        }
        Term::Match(s, arms) => {
            guard_arm(s, rec, pred)?;
            guard_arm(&arms[0], rec, pred)?;
            guard_arm(&arms[1], rec + 1, pred.map(|p| p + 1))
        }
        Term::Lit(_) | Term::Prim(_) => Ok(()),
    }
}
