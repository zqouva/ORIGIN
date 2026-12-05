//! Layout geometry: the frame, figure proportions, and anchors.
//!
//! The proportional functions live in `visual_graph` because the graph records a
//! coarse region of influence when it is built, and the planner records a precise
//! placement later. Both call the same function, with different frame aspects, so
//! there is one definition of "how tall is a head" in the system.

use serde::{Deserialize, Serialize};

use crate::geom::Rect;
use crate::prompt::Framing;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Frame {
    pub w: usize,
    pub h: usize,
}

impl Frame {
    pub fn new(w: usize, h: usize) -> Frame {
        Frame {
            w: w.clamp(16, 8192),
            h: h.clamp(16, 8192),
        }
    }

    /// Width divided by height. Every proportional region is expressed in
    /// normalised coordinates, so a head that should look round needs this.
    pub fn aspect(&self) -> f32 {
        self.w as f32 / self.h.max(1) as f32
    }

    pub fn unit(&self) -> Rect {
        Rect::new(0.0, 0.0, 1.0, 1.0)
    }
}

/// A candidate framing: where the figure sits horizontally, and how large.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Anchor {
    pub x: f32,
    pub scale: f32,
}

impl Anchor {
    pub const fn new(x: f32, scale: f32) -> Anchor {
        Anchor { x, scale }
    }
}

/// The three hypotheses the planner tests for every figure frame: centred, and
/// held on either third. A fourth (a deliberately wide, low subject) is added for
/// landscape framings where a centred portrait would waste the frame.
pub fn anchors(framing: Framing) -> Vec<Anchor> {
    match framing {
        Framing::Wide => vec![
            Anchor::new(0.50, 1.00),
            Anchor::new(0.38, 0.92),
            Anchor::new(0.62, 0.92),
        ],
        _ => vec![
            Anchor::new(0.50, 1.00),
            Anchor::new(0.40, 0.98),
            Anchor::new(0.60, 0.98),
        ],
    }
}

/// The figure's rectangle for a candidate anchor.
pub fn figure_region(frame: Frame, framing: Framing, anchor: Anchor, count: u8) -> Rect {
    crate::visual_graph::figure_region(framing, count, anchor.x, anchor.scale, frame.aspect())
}

pub fn head_region(figure: Rect, framing: Framing, frame: Frame) -> Rect {
    crate::visual_graph::head_region(figure, framing, frame.aspect())
}

pub fn torso_region(figure: Rect, head: Rect) -> Rect {
    crate::visual_graph::torso_region(figure, head)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_head_is_taller_than_wide_in_pixels() {
        let f = Frame::new(640, 480);
        let figure = figure_region(f, Framing::Portrait, Anchor::new(0.5, 1.0), 1);
        let head = head_region(figure, Framing::Portrait, f);
        // Normalised width times frame width is the pixel width.
        let px_w = head.w * f.w as f32;
        let px_h = head.h * f.h as f32;
        assert!(px_h > px_w, "head is {px_w}x{px_h} px");
    }

    #[test]
    fn the_frame_rejects_degenerate_sizes() {
        assert_eq!(Frame::new(1, 10_000).w, 16);
    }
}
