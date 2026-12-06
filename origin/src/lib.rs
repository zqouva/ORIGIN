//! ORIGIN — a reasoning substrate.
//!
//! Generations are layers, not releases. Generation 0 is the substrate; every
//! later generation consumes it and nothing else. If a feature cannot be
//! expressed through `l0`, it is not part of ORIGIN yet.
//!
//! ```text
//!   image pipeline (the target)
//!     prompt        prose  -> semantic intent: subjects, parts, relations
//!     visual_graph  intent -> entities, links, checkable constraints
//!     composition   graph  -> placements, coverage order, focal list
//!     synthesis     structure then appearance          (not built yet)
//!     refinement    evaluate, revise, keep improvements (not built yet)
//!     raster        linear-light canvas and scalar fields
//!
//!   reasoning substrate (retained)
//!     L4 language        text  ->  weighted tags
//!     L3 reasoning       analogy · composition · abduction · refinement
//!     L2 knowledge       claims, each with material evidence
//!     L1 vocabulary      behavioural quotient of what was observed
//!     L0 substrate       terms · check · eval · index · search · ledger · trace
//!     G  grounding       an encoder fitted here, whose output is an observation
//! ```

use std::path::PathBuf;
use std::sync::Arc;

pub mod adapters;
pub mod composition;
pub mod g;
pub mod geom;
pub mod image;
pub mod knowledge;
pub mod l0;
pub mod l1;
pub mod l2;
pub mod l3;
pub mod l4;
pub mod net;
pub mod prompt;
pub mod raster;
pub mod render;
pub mod service;
pub mod state;
pub mod synthesis;
pub mod util;
pub mod visual_graph;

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
