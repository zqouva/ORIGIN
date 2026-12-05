//! ORIGIN — a reasoning substrate.
//!
//! Generations are layers, not releases. Generation 0 is the substrate; every
//! later generation consumes it and nothing else. If a feature cannot be
//! expressed through `l0`, it is not part of ORIGIN yet.
//!
//! ```text
//!   L4 language        text  ->  weighted tags -> scene
//!   L3 reasoning       analogy · composition · abduction · refinement
//!   L2 knowledge       claims, each with material evidence
//!   L1 vocabulary      behavioural quotient of what was observed
//!   L0 substrate       terms · check · eval · index · search · ledger · trace
//!   G  grounding       an encoder fitted here, whose output is an observation
//! ```

use std::path::PathBuf;
use std::sync::Arc;

pub mod g;
pub mod image;
pub mod l0;
pub mod l1;
pub mod l2;
pub mod l3;
pub mod l4;
pub mod net;
pub mod render;
pub mod service;
pub mod state;
pub mod util;

pub use state::App;

/// Version string reported by `/api/health`.
pub const VERSION: &str = "origin/0.0.0";

fn find_web() -> Result<PathBuf, String> {
    if let Ok(p) = std::env::var("ORIGIN_WEB") {
        return Ok(PathBuf::from(p));
    }
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for candidate in [here.join("../web"), here.join("web"), PathBuf::from("web")] {
        if candidate.join("index.html").exists() {
            return Ok(candidate);
        }
    }
    Err("cannot find the interface directory (set ORIGIN_WEB)".into())
}

pub fn serve(port: u16) -> Result<(), String> {
    let web = find_web()?;
    let state_dir = std::env::var("ORIGIN_STATE")
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("state"));
    let app = Arc::new(App::open(state_dir, web)?);
    eprintln!("origind: interface {}", app.web.display());
    net::http::serve(port, move |req| service::handle(&app, req))
        .map_err(|e| format!("cannot listen on :{port}: {e}"))
}
