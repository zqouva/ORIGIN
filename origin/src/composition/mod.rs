//! Composition: deciding how the frame is organised before anything is drawn.
//!
//! This stage consumes the graph and produces placements, a coverage order and a
//! ranked focal list. It never touches a pixel and it is not a camera: there is
//! no 3-D space, no perspective matrix and no virtual scene. A placement is a
//! rectangle in image space plus a depth rank.
//!
//! The planner evaluates several candidate layouts instead of accepting its first
//! guess, because the first guess is exactly what makes a generator look
//! mechanical: everything centred, everything at the same scale.

pub mod evaluation;
pub mod layout;
pub mod planner;

pub use evaluation::{score, PlanScore};
pub use layout::{Anchor, Frame};
pub use planner::{plan, CompositionPlan, Occlusion, Placement};
