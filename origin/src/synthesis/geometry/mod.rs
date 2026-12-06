//! Geometry operators that structure synthesis is built from.
//!
//! Nothing here knows what a character, a tree or a building is. These are the
//! four primitives every constructed shape is made of:
//!
//! * **curves** — polylines with arc-length parameterisation, so a spine can be
//!   addressed by *fraction of its own length* instead of by control index;
//! * **fields** — sampled scalar fields with the CSG operations (smooth union,
//!   subtract, intersect) that turn separate parts into one silhouette;
//! * **boundaries** — marching squares and contour metrics, so a field can be
//!   turned into the closed outlines the line layer draws and the evaluators
//!   measure;
//! * **intersections** — segment and region predicates used by topology and by
//!   the structural evaluators.
//!
//! The operators are representations of *shape*, not of *things*. A ponytail and
//! a tree branch are built from the same four primitives with different numbers.

pub mod boundaries;
pub mod curves;
pub mod fields;
pub mod intersections;
pub mod transforms;

pub use boundaries::{marching_squares, Contour};
pub use curves::{cubic, lerp, Polyline};
pub use fields::{Grid, ScalarField};
pub use transforms::Transform;
