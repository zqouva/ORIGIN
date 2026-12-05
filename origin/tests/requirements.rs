//! R1–R5: the five requirements L0 must satisfy before anything may be built on
//! it. These are the gate for Phase C; a failure here means the substrate is not
//! a substrate yet.

use origin::l0::check::{check_closed, infer, TypeError};
use origin::l0::eval::{eval, normalize, Trap, Value};
use origin::l0::index::Index;
use origin::l0::ledger::Ledger;
use origin::l0::search::{induce, Spec};
use origin::l0::term::{nat_fold, Lit, Prim, Term, Ty};

fn add(a: Term, b: Term) -> Term {
    Term::apps(Term::prim(Prim::Add), [a, b])
}

fn double_then_inc() -> Term {
    // fn n. inc (double n)
    Term::lam(
        Ty::Nat,
        Term::app(Term::prim(Prim::Inc), Term::app(Term::prim(Prim::Double), Term::Var(0))),
    )
}

// ------------------------------------------------------------------ R1 ------

/// R1 — evaluation is pure and deterministic, and normal forms are stable.
#[test]
fn r1_determinism() {
    let t = Term::app(double_then_inc(), Term::nat(20));
    let a = eval(&t, 10_000).expect("evaluates");
    let b = eval(&t, 10_000).expect("evaluates");
    assert_eq!(a, Value::Nat(41));
    assert_eq!(a, b, "same term, same fuel, same value");

    // Normalising twice gives the same term; normalising the normal form is a
    // fixed point.
    let n1 = normalize(&t, 10_000).unwrap();
    let n2 = normalize(&t, 10_000).unwrap();
    assert_eq!(n1, n2);
    assert_eq!(normalize(&n1, 10_000).unwrap(), n1);

    // Digests are stable and structure-sensitive.
    assert_eq!(t.digest(), t.clone().digest());
    assert_ne!(n1.digest(), double_then_inc().digest());

    // Evaluation leaves its environment alone: closing over an outer value twice
    // must not leak the first call's binding.
    let app = Term::app(double_then_inc(), Term::nat(2));
    let (v1, s1) = origin::l0::eval::eval_counted(&app, 10_000).unwrap();
    let (v2, s2) = origin::l0::eval::eval_counted(&app, 10_000).unwrap();
    assert_eq!((v1, s1), (v2, s2), "step counts are deterministic too");
}

// ------------------------------------------------------------------ R2 ------

/// R2 — the checker rejects ill-typed terms and admits well-typed ones, and
/// every admitted closed term evaluates to a value rather than getting stuck.
#[test]
fn r2_soundness() {
    // Rejections.
    let bool_add = add(Term::boolean(true), Term::nat(1));
    assert!(matches!(
        check_closed(&bool_add),
        Err(TypeError::Mismatch { .. })
    ));

    let apply_nat = Term::app(Term::nat(3), Term::nat(4));
    assert!(matches!(
        check_closed(&apply_nat),
        Err(TypeError::NotAFunction { .. })
    ));

    let unbound = Term::app(Term::prim(Prim::Inc), Term::Var(0));
    assert!(check_closed(&unbound).is_err());

    let short_match = Term::Match(Box::new(Term::nat(1)), vec![Term::nat(0)]);
    assert!(matches!(
        check_closed(&short_match),
        Err(TypeError::NonExhaustive { .. })
    ));

    let mismatched_arms = Term::Match(
        Box::new(Term::nat(1)),
        vec![Term::nat(0), Term::boolean(true)],
    );
    assert!(matches!(
        check_closed(&mismatched_arms),
        Err(TypeError::ArmMismatch { .. })
    ));

    // Admission: the double-and-inc program is Nat -> Nat.
    assert_eq!(
        check_closed(&double_then_inc()).unwrap(),
        Ty::arrow(Ty::Nat, Ty::Nat)
    );

    // Everything admitted is total on its domain: no stucks for 0..=64.
    for n in 0..=64u64 {
        let v = eval(&Term::app(double_then_inc(), Term::nat(n)), 10_000)
            .expect("checked closed term must not be stuck");
        assert_eq!(v, Value::Nat(n * 2 + 1));
    }

    // A checker error is reported, not panicked on, for a free variable.
    assert!(infer(&Term::Var(7), &mut Vec::new()).is_err());
}

// ------------------------------------------------------------------ R3 ------

/// R3 — recursion is total by shape, and fuel bounds everything else.
#[test]
fn r3_boundedness() {
    // Unguarded recursion is rejected at check time.
    let bad = Term::Fix(Box::new(Term::lam(
        Ty::Nat,
        Term::lam(Ty::Nat, Term::app(Term::Var(1), Term::Var(1))),
    )));
    assert!(
        check_closed(&bad).is_err(),
        "self-application must not typecheck"
    );

    // The guarded shape is admitted: sum of 0..n-1 via add.
    // step: sum of 0..n-1 is pred + sum(pred), where #2 is the fixpoint and #0 is
    // the predecessor (the match binder shadows the argument).
    let sum = nat_fold(
        Term::nat(0),
        add(Term::app(Term::Var(2), Term::Var(0)), Term::Var(0)),
    );
    assert_eq!(check_closed(&sum).unwrap(), Ty::arrow(Ty::Nat, Ty::Nat));
    for n in 0..=20u64 {
        let v = eval(&Term::app(sum.clone(), Term::nat(n)), 200_000).unwrap();
        assert_eq!(v, Value::Nat(n * (n.saturating_sub(1)) / 2), "sum to {n}");
    }

    // The same fold with no fuel is refused rather than looping.
    let tiny = eval(&Term::app(sum.clone(), Term::nat(20)), 8);
    assert_eq!(tiny, Err(Trap::Fuel));

    // Fuel accounting grows with work, and an insufficient budget traps instead
    // of truncating a result.
    let (_, small) = origin::l0::eval::eval_counted(&Term::app(sum.clone(), Term::nat(3)), 10_000).unwrap();
    let (_, big) = origin::l0::eval::eval_counted(&Term::app(sum.clone(), Term::nat(12)), 10_000).unwrap();
    assert!(big > small, "more recursion must cost more steps");

    // A term deep enough to hit the depth guard traps instead of overflowing the
    // stack. 600 is past `MAX_DEPTH` and shallow enough that dropping it is safe.
    let mut deep = Term::nat(0);
    for _ in 0..600 {
        deep = Term::app(Term::prim(Prim::Inc), deep);
    }
    assert!(matches!(
        eval(&deep, 1_000_000),
        Err(Trap::Stuck(_))
    ));
    assert!(origin::l0::eval::MAX_DEPTH < 600);
}

// ------------------------------------------------------------------ R4 ------

/// R4 — a written record cannot be changed without detection, and a crash leaves
/// a recoverable prefix rather than a corrupt file.
#[test]
fn r4_evidence() {
    let dir = std::env::temp_dir().join(format!(
        "origin-r4-{}-{}",
        std::process::id(),
        origin::util::time::now_secs()
    ));
    let path = dir.join("ledger.jsonl");
    let _ = std::fs::remove_dir_all(&dir);

    {
        let mut l = Ledger::open(&path).unwrap();
        l.append("note", serde_json::json!({"text": "first"})).unwrap();
        l.append("note", serde_json::json!({"text": "second"})).unwrap();
        l.append("claim", serde_json::json!({"text": "third", "n": 3}))
            .unwrap();
        l.verify().expect("chain verifies");
        assert_eq!(l.records().len(), 3);
        // The same body appended twice gets different hashes because the chain
        // carries position, not just content.
        let a = l.append("note", serde_json::json!({"text": "same"})).unwrap();
        let b = l.append("note", serde_json::json!({"text": "same"})).unwrap();
        assert_ne!(a.hash, b.hash);
        assert_ne!(a.id, b.id);
    }

    // Reopen: chain still verifies.
    {
        let l = Ledger::open(&path).unwrap();
        assert_eq!(l.records().len(), 5);
        l.verify().unwrap();
        assert_eq!(l.trusted_prefix(), 5);
    }

    // Tampering with one byte of one body is detected.
    let original = std::fs::read_to_string(&path).unwrap();
    let tampered = original.replacen("\"third\"", "\"thief\"", 1);
    assert_ne!(original, tampered, "fixture must actually change");
    std::fs::write(&path, &tampered).unwrap();
    let l = Ledger::open(&path).unwrap();
    assert!(l.verify().is_err(), "edited body must break the chain");
    assert!(l.trusted_prefix() < l.records().len());

    // Restore, then simulate a crash: a half-written final line is discarded and
    // the prefix stays readable.
    std::fs::write(&path, &original).unwrap();
    let mut torn = original.clone();
    torn.push_str("{\"seq\":5,\"id\":\"deadbe");
    std::fs::write(&path, &torn).unwrap();
    let l = Ledger::open(&path).unwrap();
    assert_eq!(l.records().len(), 5, "torn tail is not counted");
    assert_eq!(l.rejected_lines(), 1);
    assert!(l.was_torn());
    l.verify().unwrap();

    // Deleting a record from the middle is a link break, not a silent shrink.
    let lines: Vec<&str> = original.lines().collect();
    let mut removed = String::new();
    for (i, line) in lines.iter().enumerate() {
        if i != 2 {
            removed.push_str(line);
            removed.push('\n');
        }
    }
    std::fs::write(&path, &removed).unwrap();
    let l = Ledger::open(&path).unwrap();
    assert!(matches!(l.verify(), Err(origin::l0::ledger::LedgerError::Tampered { .. })));

    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------ R5 ------

/// R5 — within its bound the search misses nothing: if a program in the space
/// fits the examples, one is returned, and the quotient never hides a distinct
/// behaviour.
#[test]
fn r5_completeness() {
    let spec = Spec {
        budget: 9,
        lits: vec![0, 1, 2],
        probes: vec![0, 1, 2, 3, 4, 5, 6, 7, 9, 11, 17, 40],
        cap: 60_000,
        fuel: 20_000,
    };

    // 2n + 1: reachable at size 4 (inc (add n n)).
    let examples: Vec<(u64, u64)> = (0..6).map(|n| (n, 2 * n + 1)).collect();
    let out = induce(&examples, &spec);
    let program = out.program.clone().expect("2n+1 is in bound");
    for (i, o) in &examples {
        let v = eval(&Term::app(program.clone(), Term::nat(*i)), 10_000).unwrap();
        assert_eq!(v.as_nat(), Some(*o));
    }
    // Held out, never shown to the search.
    for n in [11u64, 42, 1000] {
        let v = eval(&Term::app(program.clone(), Term::nat(n)), 100_000).unwrap();
        assert_eq!(v.as_nat(), Some(2 * n + 1), "generalises to {n}");
    }
    assert!(out.candidates > 0);
    assert!(out.states <= out.candidates, "quotient cannot invent classes");

    // The quotient is not hiding behaviour: two candidates with the same class
    // agree on every probe, so the representative is a faithful stand-in.
    let mut index = Index::new();
    let a = Term::lam(Ty::Nat, add(Term::Var(0), Term::Var(0)));
    let b = Term::lam(
        Ty::Nat,
        Term::app(Term::prim(Prim::Double), Term::Var(0)),
    );
    let (ia, new_a) = index.intern(a.clone());
    index.observe(ia, origin::l0::eval::behaviour(&a, &spec.probes, 10_000).unwrap());
    let (ib, new_b) = index.intern(b.clone());
    index.observe(ib, origin::l0::eval::behaviour(&b, &spec.probes, 10_000).unwrap());
    assert!(new_a && new_b, "structurally different terms stay separate entries");
    assert_eq!(
        index.representative(&origin::l0::eval::behaviour(&b, &spec.probes, 10_000).unwrap()),
        Some(ib),
        "the quotient picks the smaller of two behaviourally equal programs"
    );

    // Structural intern is exact: 2 and 1+1 are different entries until the
    // quotient says otherwise.
    let (i1, _) = index.intern(Term::nat(2));
    let (i2, _) = index.intern(add(Term::nat(1), Term::nat(1)));
    assert_ne!(i1, i2);

    // A function outside the space is refused rather than faked: multiplication
    // needs recursion, which the search space does not contain.
    let square: Vec<(u64, u64)> = (0..6).map(|n| (n, n * n)).collect();
    let out = induce(&square, &spec);
    assert!(
        out.program.is_none(),
        "search must decline instead of returning a near miss: {:?}",
        out.program
    );
    assert_eq!(out.fits, 0, "nothing fits a quadratic on all examples");

    // Boundedness is honest: a smaller budget cannot reach a program that needs
    // the if-then-else shape.
    let ite_examples: Vec<(u64, u64)> = vec![(0, 5), (1, 5), (2, 5), (3, 5), (4, 7), (5, 7)];
    let small = induce(
        &ite_examples,
        &Spec {
            budget: 5,
            ..spec.clone()
        },
    );
    assert!(small.program.is_none(), "budget 5 cannot express the branch");
    let large = induce(&ite_examples, &spec);
    assert!(large.program.is_some(), "budget 9 can");
    for (i, o) in &ite_examples {
        let p = large.program.clone().unwrap();
        assert_eq!(
            eval(&Term::app(p, Term::nat(*i)), 10_000).unwrap().as_nat(),
            Some(*o)
        );
    }
}

/// Guardedness is structural, not a convention: a fix whose recursive call is
/// applied to a literal erases the termination argument and must be refused.
#[test]
fn r3_guard_rejects_constant_recursion() {
    let bad = Term::Fix(Box::new(Term::lam(
        Ty::Nat,
        Term::lam(
            Ty::Nat,
            Term::Match(
                Box::new(Term::Var(0)),
                vec![
                    Term::nat(0),
                    Term::app(Term::Var(2), Term::nat(0)),
                ],
            ),
        ),
    )));
    assert!(check_closed(&bad).is_err());
}

/// The symbol literal exists so encoders can name what they saw without a string
/// table in L0.
#[test]
fn symbols_are_terms() {
    let s = Term::Lit(Lit::Sym(9));
    assert_eq!(check_closed(&s).unwrap(), Ty::Sym);
    assert_eq!(s.size(), 1);
    assert_ne!(s.digest(), Term::Lit(Lit::Sym(10)).digest());
}
