//! The raster: one place where pixels live.
//!
//! Two buffers, and only two:
//!
//! * `Canvas` — linear-light colour with coverage. Synthesis writes here; tone
//!   mapping and the sRGB encode happen once, at export, never mid-pipeline.
//! * `Field` — one scalar per pixel. Silhouettes, masks, depth, light. Every
//!   structural stage speaks in fields, because a field is what lets a later
//!   stage ask "what is here" without re-deriving the geometry.
//!
//! Buffers are allocated once per stage and passed by mutable reference. Nothing
//! here clones a frame to hand it to the next stage.

pub mod buffer;

pub use buffer::{Canvas, Field};
