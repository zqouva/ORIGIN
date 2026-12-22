//! Small C ABI around ORIGIN's actual L0 type checker and fuel-bounded evaluator.
//! This is a deterministic, non-neural trajectory primitive for simulation.
#![allow(dead_code)]
mod l0 {
    pub mod term { include!("l0/term.rs"); }
    pub mod check { include!("l0/check.rs"); }
    pub mod eval { include!("l0/eval.rs"); }
}
use l0::{check, eval, term::{Term, Ty}};

/// Eight symbolic phase states map to a bounded triangular signal 0..4.
/// The return value `u32::MAX` denotes invalid input or an evaluator failure.
#[no_mangle]
pub extern "C" fn origin_motion(phase: u32) -> u32 {
    if phase >= 8 { return u32::MAX; }
    // Every successor arm sees the predecessor in Var(0), exactly as L0 defines it.
    let mut body = Term::nat(2);
    for value in [2, 3, 4, 3, 2, 1, 0, 1].into_iter().rev() {
        body = Term::Match(Box::new(Term::var(0)), vec![Term::nat(value), body]);
    }
    let application = Term::app(Term::lam(Ty::Nat, body), Term::nat(phase as u64));
    if check::check_closed(&application) != Ok(Ty::Nat) { return u32::MAX; }
    match eval::eval(&application, 128).ok().and_then(|value| value.as_nat()) {
        Some(value) if value <= 4 => value as u32,
        _ => u32::MAX,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_phase_signal() {
        assert_eq!((0..8).map(|phase| origin_motion(phase)).collect::<Vec<_>>(), [2, 3, 4, 3, 2, 1, 0, 1]);
        assert_eq!(origin_motion(8), u32::MAX);
        assert_eq!(origin_motion(u32::MAX), u32::MAX);
    }
}
