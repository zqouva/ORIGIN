//! Structure: what exists, what shape it is, and how it connects.
//!
//! Structure says nothing about colour, line or shading. It is the half of the
//! system that must survive a change of visual style, and the half the refinement
//! stage is allowed to revise without touching appearance.
//!
//! ```text
//!   representation   parts, sweeps, hierarchy, composite silhouette field
//!   contour          outlines, silhouette metrics, outline -> spine recovery
//!   deformation      bend · taper · wave · bulge · flatten, as operators
//!   hierarchy        attachment frames resolved from a parent's spine
//!   topology         contact graph, components, holes, isolated parts
//!   construction     morphology grammars: semantics -> a concrete structure
//!   solver           constraint projection over named structural parameters
//! ```

pub mod construction;
pub mod contour;
pub mod deformation;
pub mod hierarchy;
pub mod representation;
pub mod solver;
pub mod topology;

pub use construction::{construct, Construction};
pub use representation::{
    Attach, ColourSlot, Instance, Part, Role, Shape, Structure,
};
pub use solver::{solve, SolverReport};
