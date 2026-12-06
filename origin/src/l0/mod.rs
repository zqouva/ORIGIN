//! L0 — the substrate.
//!
//! Seven modules, one invariant each:
//!
//! | module   | invariant                                                        |
//! |----------|------------------------------------------------------------------|
//! | `term`   | two terms are equal iff their structures are equal                |
//! | `check`  | nothing untyped or unguarded reaches the evaluator                |
//! | `eval`   | evaluation is pure, deterministic and fuel-bounded                |
//! | `index`  | a lookalike is found only if it *is* the same object              |
//! | `search` | a program in bound is never missed because of generation order    |
//! | `ledger` | a record that was written cannot be changed without detection     |
//! | `trace`  | every statement carries the kind of its origin                    |
//!
//! Nothing above L0 is allowed to produce a value that L0 cannot represent.

pub mod check;
pub mod eval;
pub mod index;
pub mod ledger;
pub mod search;
pub mod term;
pub mod trace;

/// Line count of the substrate as it reports itself to `/api/health`. Values are
/// literal so a refactor has to update them deliberately.
pub fn manifest() -> serde_json::Value {
    serde_json::json!({
        "generation": 0,
        "modules": ["term", "check", "eval", "index", "search", "ledger", "trace"],
        "prims": crate::l0::term::Prim::ALL.len(),
        "requirements": ["R1 determinism", "R2 soundness", "R3 boundedness", "R4 evidence", "R5 completeness"],
    })
}
