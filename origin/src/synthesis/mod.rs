//! Synthesis: the part of ORIGIN that builds an image from a description.
//!
//! The subsystem is split along one boundary, and only one:
//!
//! ```text
//!   structure   what exists, what shape it has, what it is attached to
//!   appearance  how that shape is drawn: line, colour, shading, texture
//!   refinement  measure the result, name the defect, revise the structure
//! ```
//!
//! Geometry is the vocabulary all three share: curves, fields, boundaries and
//! transforms. Nothing here is a 3-D scene, a camera, a neural network or a
//! library of finished objects. A part is a swept spine with a width profile; a
//! figure is a kinematic construction over those; a frame is a field composite of
//! the parts plus a paint of that composite.

pub mod appearance;
pub mod geometry;
pub mod pipeline;
pub mod refinement;
pub mod structure;
pub mod style;

pub use appearance::{paint, AppearanceReport};
pub use pipeline::{render, run, Rendered};
pub use refinement::{refine, RefinementReport};
pub use structure::{construct, Construction, Structure};
pub use style::{Painted, Style, style_from};
