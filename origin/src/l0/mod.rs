// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: l0/mod module
// @purpose: core implementation for l0/mod
// @timestamp: 2026-12-08

// [`l0/mod`]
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
