//! Composition: deciding how the frame is organised before anything is drawn.
//!
//! This stage consumes the graph and produces placements, a coverage order and a
//! ranked focal list. It never touches a pixel and it is not a camera: there is
//! no 3-D space, no perspective matrix and no virtual scene. A placement is a
//! rectangle in image space plus a depth rank.
//!
//! The planner seeds a bounded coordinate ascent from a handful of starting
//! layouts and keeps the best candidate it actually scored. Seeds are a starting
//! point, not the answer: the search moves the figure in x, y and scale and
//! reports every evaluation, because the first guess is exactly what makes a
//! generator look mechanical — everything centred, everything the same size.

pub mod evaluation;
pub mod layout;
pub mod planner;
pub mod solver;

pub use evaluation::{score, PlanScore};
pub use layout::{Anchor, Frame};
pub use planner::{allocate_for, plan, CompositionPlan, Occlusion, Placement};
pub use solver::{SearchStep, SearchTrace};
