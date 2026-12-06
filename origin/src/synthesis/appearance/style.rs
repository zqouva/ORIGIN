//! How a `Style` becomes concrete paint decisions.
//!
//! `synthesis::style` holds the style *data*: palette, line width, shading mode.
//! This module holds the translation from those numbers into pixel-scale choices —
//! how wide a stroke is at this frame size, how much hatching the detail setting
//! buys, whether texture is pigment or paper. Keeping the translation here means
//! a new frame size never silently changes the look.

use crate::synthesis::style::{Shading, Style};

use super::color;
use super::materials::Material;

/// Stroke width in pixels, scaled to the frame and to the part's size.
pub fn line_width(style: &Style, frame_w: usize, part_scale: f32) -> f32 {
    if style.line <= 0.01 {
        return 0.0;
    }
    let base = style.line * (frame_w as f32 / 640.0).clamp(0.55, 2.6);
    let vary = 1.0 + (part_scale.clamp(0.4, 3.0) - 1.0) * style.line_weight.clamp(0.0, 1.0) * 0.35;
    (base * vary).max(0.35)
}

pub fn ink(style: &Style) -> [f32; 3] {
    color::ink(style)
}

/// Hatch strength for a material under this style's detail setting.
pub fn hatch_density(style: &Style, material: &Material) -> f32 {
    (material.hatch * style.detail.clamp(0.0, 1.0)).clamp(0.0, 1.0)
}

/// A style is "flat" when it has no meaningful smooth shading; the evaluator uses
/// this to check that the frame matches what was asked for, without duplicating
/// the mapping from words to modes.
pub fn is_flat(style: &Style) -> bool {
    style.shading == Shading::Flat
}

pub fn is_painterly(style: &Style) -> bool {
    style.shading == Shading::Painterly
}

/// The decisions appearance made, for `Painted.notes`. Reported, not scored.
pub fn describe(style: &Style, instances: usize) -> Vec<String> {
    let mut notes = Vec::new();
    if style.names.is_empty() {
        notes.push("style: unspecified (default anime-adjacent)".into());
    } else {
        notes.push(format!("style: {}", style.names.join(" + ")));
    }
    notes.push(format!(
        "shading: {}",
        match style.shading {
            Shading::Flat => "flat",
            Shading::Cel => "cel",
            Shading::Soft => "soft",
            Shading::Painterly => "painterly",
        }
    ));
    notes.push(format!(
        "line: {:.2}px at 640 · weight {:.2}",
        style.line, style.line_weight
    ));
    notes.push(format!(
        "texture: {:.2} · detail: {:.2} · grain: {:.2}",
        style.texture, style.detail, style.grain
    ));
    notes.push(format!("structure: {instances} painted parts"));
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_width_scales_with_the_frame_but_not_linearly_forever() {
        let style = Style::default();
        let small = line_width(&style, 320, 1.0);
        let large = line_width(&style, 1280, 1.0);
        assert!(large > small);
        assert!(large <= style.line * 2.6 + 1e-4);
    }

    #[test]
    fn no_line_means_no_width() {
        let mut style = Style::default();
        style.line = 0.0;
        assert_eq!(line_width(&style, 640, 1.0), 0.0);
    }

    #[test]
    fn detail_controls_hatch_not_material() {
        let m = Material {
            base: [0.5, 0.5, 0.5],
            roughness: 0.5,
            specular: 0.0,
            texture: 0.5,
            hatch: 0.8,
            name: "t",
        };
        let mut style = Style::default();
        style.detail = 0.0;
        assert_eq!(hatch_density(&style, &m), 0.0);
        style.detail = 1.0;
        assert!((hatch_density(&style, &m) - 0.8).abs() < 1e-6);
    }

    #[test]
    fn the_report_says_what_was_decided() {
        let mut style = Style::default();
        style.names = vec!["manga".into()];
        style.shading = Shading::Flat;
        let notes = describe(&style, 12);
        assert!(notes.iter().any(|n| n.contains("manga")));
        assert!(notes.iter().any(|n| n.contains("flat")));
        assert!(notes.iter().any(|n| n.contains("12")));
    }
}
