//! Colour, paint and the appearance a surface carries.
//!
//! Appearance here is a *function of the surface*, not a global filter: a sleeve
//! is lit from the same direction as the cheek above it, and both are darker on
//! the side away from the light. The shading model is deliberately small — a
//! linear or radial field across a region, plus optional ink — because the thing
//! that was missing was never a shader. A correct silhouette with one gradient
//! reads more like a drawing than a wrong silhouette with ten.

use super::curve::{Bounds, Pt};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgb {
    pub r: f32,
    pub g: f32,
    pub b: f32,
}

impl Rgb {
    pub const fn new(r: f32, g: f32, b: f32) -> Rgb {
        Rgb { r, g, b }
    }

    pub fn hex(s: &str) -> Rgb {
        let h = s.trim_start_matches('#');
        let v = |i: usize| -> f32 {
            u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f32 / 255.0
        };
        if h.len() < 6 {
            return Rgb::new(0.5, 0.5, 0.5);
        }
        Rgb::new(v(0), v(2), v(4))
    }

    pub fn to_bytes(self) -> [u8; 3] {
        [
            (self.r.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.g.clamp(0.0, 1.0) * 255.0).round() as u8,
            (self.b.clamp(0.0, 1.0) * 255.0).round() as u8,
        ]
    }

    pub fn mix(self, o: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        Rgb::new(
            self.r + (o.r - self.r) * t,
            self.g + (o.g - self.g) * t,
            self.b + (o.b - self.b) * t,
        )
    }

    /// Darken by a factor (0 keeps the colour, 1 is black).
    pub fn darken(self, k: f32) -> Rgb {
        self.mul(1.0 - k.clamp(0.0, 1.0))
    }

    pub fn lighten(self, k: f32) -> Rgb {
        self.mix(Rgb::new(1.0, 1.0, 1.0), k.clamp(0.0, 1.0))
    }

    pub fn mul(self, k: f32) -> Rgb {
        Rgb::new(self.r * k, self.g * k, self.b * k)
    }

    pub fn luma(self) -> f32 {
        0.2126 * self.r + 0.7152 * self.g + 0.0722 * self.b
    }

    pub fn sat(self) -> f32 {
        let mx = self.r.max(self.g).max(self.b);
        let mn = self.r.min(self.g).min(self.b);
        if mx <= 1e-6 {
            0.0
        } else {
            (mx - mn) / mx
        }
    }

    pub fn hue(self) -> f32 {
        let (r, g, b) = (self.r, self.g, self.b);
        let mx = r.max(g).max(b);
        let mn = r.min(g).min(b);
        let d = mx - mn;
        if d.abs() < 1e-6 {
            return 0.0;
        }
        let h = if mx == r {
            ((g - b) / d).rem_euclid(6.0)
        } else if mx == g {
            (b - r) / d + 2.0
        } else {
            (r - g) / d + 4.0
        };
        h * 60.0
    }

    /// Rotate the hue while keeping saturation and value. Used to say "make this
    /// the red one" without authoring a second material.
    pub fn hue_rotated(self, degrees: f32) -> Rgb {
        let (h, s, v) = (self.hue(), self.sat(), self.r.max(self.g).max(self.b));
        hsv(h + degrees, s, v)
    }
}

pub fn hsv(h_deg: f32, s: f32, v: f32) -> Rgb {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - ((h % 2.0) - 1.0).abs());
    let (r1, g1, b1) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    Rgb::new(r1 + m, g1 + m, b1 + m)
}

/// A small colour lexicon. Words the prompt layer already bound are turned into
/// a palette entry here; a word absent from the table is reported by the
/// evaluator instead of being silently painted grey.
pub fn named(word: &str) -> Option<Rgb> {
    let w = word.to_ascii_lowercase();
    let c = match w.as_str() {
        "black" => Rgb::hex("#15161a"),
        "white" => Rgb::hex("#f2f0ea"),
        "red" => Rgb::hex("#c6293c"),
        "crimson" => Rgb::hex("#a8162c"),
        "pink" => Rgb::hex("#e08aa8"),
        "orange" => Rgb::hex("#d9752f"),
        "yellow" | "blonde" | "gold" => Rgb::hex("#d9b45a"),
        "green" => Rgb::hex("#3f7d4e"),
        "blue" => Rgb::hex("#3d5f9b"),
        "navy" => Rgb::hex("#22304f"),
        "teal" => Rgb::hex("#2f7a7d"),
        "turquoise" => Rgb::hex("#35c4b5"),
        "cyan" => Rgb::hex("#3fb6c9"),
        "purple" | "violet" => Rgb::hex("#6a4a86"),
        "grey" | "gray" | "silver" => Rgb::hex("#9a9aa0"),
        "brown" => Rgb::hex("#7a4a2c"),
        "tan" | "olive" => Rgb::hex("#b07a4b"),
        "bronze" => Rgb::hex("#8d5a33"),
        "cream" => Rgb::hex("#efe4cf"),
        _ => return None,
    };
    Some(c)
}

/// Skin is not a hue rotation of a generic tone: the three families the lexicon
/// binds carry their own shadow, which is what makes a face read as lit.
pub fn skin(word: &str) -> Option<(Rgb, Rgb)> {
    let w = word.to_ascii_lowercase();
    let pair = match w.as_str() {
        "brown" | "bronze" | "dark" | "deep" => ("#8a5a3b", "#5d3823"),
        "tan" | "olive" | "medium" => ("#c08a5d", "#8a5a38"),
        "pale" | "fair" | "light" | "white" | "porcelain" => ("#f0c9ab", "#c79a7d"),
        _ => return None,
    };
    Some((Rgb::hex(pair.0), Rgb::hex(pair.1)))
}

#[derive(Clone, Copy, Debug)]
pub enum Form {
    Flat,
    /// `dir` is an angle in radians; `span` the projection length in pixels.
    Linear { to: Rgb, dir: f32, span: f32 },
    /// Fades from `fill` at the centre to `edge` at `radius`.
    Radial { edge: Rgb, radius: f32 },
}

#[derive(Clone, Copy, Debug)]
pub struct Outline {
    pub colour: Rgb,
    pub width: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Paint {
    pub fill: Rgb,
    pub form: Form,
    pub alpha: f32,
    /// Strength of the soft contact shadow the surface casts behind itself.
    pub shadow: f32,
    pub outline: Option<Outline>,
}

impl Paint {
    pub fn flat(c: Rgb) -> Paint {
        Paint {
            fill: c,
            form: Form::Flat,
            alpha: 1.0,
            shadow: 0.0,
            outline: None,
        }
    }

    pub fn gradient(a: Rgb, b: Rgb, dir_deg: f32, span: f32) -> Paint {
        Paint {
            fill: a,
            form: Form::Linear {
                to: b,
                dir: dir_deg.to_radians(),
                span,
            },
            alpha: 1.0,
            shadow: 0.0,
            outline: None,
        }
    }

    pub fn radial(c: Rgb, edge: Rgb, radius: f32) -> Paint {
        Paint {
            fill: c,
            form: Form::Radial { edge, radius },
            alpha: 1.0,
            shadow: 0.0,
            outline: None,
        }
    }

    pub fn alpha(mut self, a: f32) -> Paint {
        self.alpha = a.clamp(0.0, 1.0);
        self
    }

    pub fn ink(mut self, colour: Rgb, width: f32) -> Paint {
        self.outline = Some(Outline { colour, width });
        self
    }

    pub fn shadow(mut self, s: f32) -> Paint {
        self.shadow = s.clamp(0.0, 1.0);
        self
    }

    /// The colour at `p`, given the surface's own bounds.
    pub fn sample(&self, p: Pt, b: Bounds) -> Rgb {
        match self.form {
            Form::Flat => self.fill,
            Form::Linear { to, dir, span } => {
                let c = b.center();
                let t = ((p.x - c.x) * dir.cos() + (p.y - c.y) * dir.sin()) / span.max(1.0) + 0.5;
                self.fill.mix(to, t.clamp(0.0, 1.0))
            }
            Form::Radial { edge, radius } => {
                let d = p.dist(b.center()) / radius.max(1.0);
                self.fill.mix(edge, d.clamp(0.0, 1.0))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_gradient_runs_from_the_first_colour_to_the_second() {
        let p = Paint::gradient(Rgb::hex("#000000"), Rgb::hex("#ffffff"), 0.0, 100.0);
        let b = Bounds {
            x0: 0.0,
            y0: 0.0,
            x1: 100.0,
            y1: 10.0,
        };
        let left = p.sample(Pt::new(0.0, 5.0), b);
        let right = p.sample(Pt::new(100.0, 5.0), b);
        assert!(left.luma() < 0.1);
        assert!(right.luma() > 0.9);
    }

    #[test]
    fn named_colours_round_trip_their_hue() {
        let red = named("red").unwrap();
        assert!(red.hue() < 10.0 || red.hue() > 350.0, "hue {}", red.hue());
        assert_eq!(named("chartreuse-9"), None);
    }

    #[test]
    fn brown_skin_is_darker_than_the_light_used_for_a_highlight() {
        let (base, shadow) = skin("brown").unwrap();
        assert!(base.luma() > shadow.luma());
        assert!(base.luma() < 0.6);
    }
}
