//! The figure abstraction: a skeleton, a silhouette, and the parts that hang on
//! it.
//!
//! This is one operator, not a catalogue of people. Everything it draws is
//! derived from four things: the framing (how many head-heights the frame
//! shows), the subject's attributes (skin, hair colour and length, garments,
//! accessories), the pose (limb angles), and the controls the revision loop can
//! turn. Change the hair style and the silhouette changes because a different
//! path is emitted from a different port — not because a different preset was
//! selected by a noun table.
//!
//! The anatomy is authored prior knowledge, and it is labelled as such in the
//! trace: `figure.anatomy/1` owns the proportions below. What is *not* authored
//! is a finished picture of a girl. There is no path in this file that was traced
//! from an image, and no per-prompt geometry: the same code draws a bust, a
//! cowboy shot and a full body, with the same limb count and different numbers.

use std::collections::BTreeMap;

use crate::prompt::{AttrKey, Category, Subject};

use super::anatomy::{self, profile};
use super::curve::{Affine, Path, Pt};
use super::paint::{named, skin, Paint, Rgb};
use super::{Cell, Scene};

/// Knobs the revision loop may turn. Every one of them changes geometry, not a
/// score.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Controls {
    pub hair_length: f32,
    pub ponytail_length: f32,
    pub bow_scale: f32,
    pub arm_lift_r: f32,
    pub arm_lift_l: f32,
    pub arm_bend: f32,
    pub looseness: f32,
    pub size: f32,
    pub lean: f32,
}

impl Default for Controls {
    fn default() -> Controls {
        Controls {
            hair_length: 1.0,
            ponytail_length: 1.0,
            bow_scale: 1.0,
            arm_lift_r: 0.45,
            arm_lift_l: -0.18,
            arm_bend: 0.55,
            looseness: 1.0,
            size: 1.0,
            lean: 0.0,
        }
    }
}

/// Proportions, in head-heights from the crown.
mod a {
    pub const CHIN: f32 = 1.02;
    pub const NECK: f32 = 1.16;
    pub const SHOULDER_Y: f32 = 1.40;
    pub const SHOULDER_X: f32 = 0.66;
    pub const BUST_Y: f32 = 1.95;
    pub const BUST_X: f32 = 0.50;
    pub const WAIST_Y: f32 = 2.45;
    pub const WAIST_X: f32 = 0.34;
    pub const HIP_Y: f32 = 2.90;
    pub const HIP_X: f32 = 0.50;
    pub const CROTCH_Y: f32 = 3.10;
    pub const KNEE_Y: f32 = 4.55;
    pub const ANKLE_Y: f32 = 6.05;
    pub const SOLE_Y: f32 = 6.45;
    pub const UPPER_ARM: f32 = 1.28;
    pub const FOREARM: f32 = 1.12;
    /// Total height of the construction, in head-heights.
    pub const TOTAL: f32 = SOLE_Y;
    pub const HEAD_HALF: f32 = 0.31;
}

/// Height of the construction in head-heights, so a caller can size a cell from
/// the frame without knowing any of the proportions above.
pub fn units_tall() -> f32 {
    a::TOTAL
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HairStyle {
    Loose,
    Ponytail,
    Twintails,
    Braid,
    Bun,
    Short,
}

impl HairStyle {
    fn from_word(noun: &str, attrs: &BTreeMap<AttrKey, crate::prompt::Attribute>) -> HairStyle {
        let n = noun.to_ascii_lowercase();
        if n.contains("ponytail") || n.contains("pigtail-and-tail") {
            return HairStyle::Ponytail;
        }
        if n.contains("twintail") {
            return HairStyle::Twintails;
        }
        if n.contains("braid") {
            return HairStyle::Braid;
        }
        if n.contains("bun") {
            return HairStyle::Bun;
        }
        if let Some(style) = attrs.get(&AttrKey::HairStyle) {
            let s = style.value.to_ascii_lowercase();
            if s.contains("ponytail") {
                return HairStyle::Ponytail;
            }
            if s.contains("twin") {
                return HairStyle::Twintails;
            }
            if s.contains("braid") {
                return HairStyle::Braid;
            }
            if s.contains("bun") {
                return HairStyle::Bun;
            }
            if s.contains("short") || s.contains("bob") {
                return HairStyle::Short;
            }
        }
        if let Some(len) = attrs.get(&AttrKey::HairLength) {
            if len.value.to_ascii_lowercase().contains("short") {
                return HairStyle::Short;
            }
        }
        HairStyle::Loose
    }
}

pub struct FigureSpec<'a> {
    pub id: &'a str,
    pub subject: &'a Subject,
    pub cell: Cell,
    pub controls: &'a Controls,
}

#[derive(Clone, Debug, Default)]
pub struct FigureTrace {
    /// (role, provenance) for every surface emitted.
    pub parts: Vec<(String, String)>,
    pub ports: Vec<String>,
    pub notes: Vec<String>,
}

struct Fig {
    id: String,
    unit: f32,
    cell: Cell,
    xf: Affine,
    skin: (Rgb, Rgb),
    hair: (Rgb, Rgb),
    eye: Rgb,
    garment: Option<(Rgb, Rgb)>,
    /// Long cut (robe/coat/dress/kimono/cloak): below-knee shell, wide
    /// sleeves, sash. Selected by the garment noun, not by a preset figure.
    garment_long: bool,
    umbrella: Option<Rgb>,
    umbrella_translucent: bool,
    bow: Option<Rgb>,
    style: HairStyle,
    c: Controls,
}

/// Build one figure into the scene. The cell's origin is the crown, `unit` is the
/// head height in pixels; every landmark below is expressed in head-heights.
pub fn build(scene: &mut Scene, spec: FigureSpec) -> FigureTrace {
    let attrs = &spec.subject.attributes;
    let skin_pair = attrs
        .get(&AttrKey::SkinTone)
        .and_then(|a| skin(&a.value))
        .unwrap_or_else(|| skin("tan").unwrap());
    let hair_base = attrs
        .get(&AttrKey::HairColor)
        .and_then(|a| named(&a.value))
        .unwrap_or_else(|| Rgb::hex("#241d1c"));
    let eye = attrs
        .get(&AttrKey::EyeColor)
        .and_then(|a| named(&a.value))
        .unwrap_or_else(|| Rgb::hex("#4a2c1c"));

    let garment = spec
        .subject
        .of(Category::Garment)
        .first()
        .map(|g| {
            let base = g
                .attributes
                .get(&AttrKey::Color)
                .and_then(|a| named(&a.value))
                .unwrap_or_else(|| Rgb::hex("#efe9dc"));
            (base, base.darken(0.22))
        });

    // Garment cut follows the noun: a robe is not a longer shirt, it is a
    // different shell (hem, sleeve, neckline, sash all change in draw_clothes).
    let garment_long = spec
        .subject
        .of(Category::Garment)
        .first()
        .map(|g| {
            let n = g.noun.to_ascii_lowercase();
            n.contains("robe")
                || n.contains("kimono")
                || n.contains("coat")
                || n.contains("cloak")
                || n.contains("dress")
        })
        .unwrap_or(false);

    // An umbrella accessory is constructed geometry with its own translucency
    // property, not an ignored noun (see draw_umbrella). The accessories are
    // bound to a local so the found part outlives the lookup it came from.
    let accessories = spec.subject.of(Category::Accessory);
    let umbrella_part = accessories
        .iter()
        .find(|c| c.noun.to_ascii_lowercase().contains("umbrella"));
    let umbrella = umbrella_part.map(|c| {
        c.attributes
            .get(&AttrKey::Color)
            .and_then(|a| named(&a.value))
            .unwrap_or_else(|| Rgb::hex("#8d6b7a"))
    });
    let umbrella_translucent = umbrella_part
        .map(|c| {
            c.attributes
                .get(&AttrKey::Material)
                .map(|a| {
                    let v = a.value.to_ascii_lowercase();
                    v.contains("translucent") || v.contains("transparent") || v.contains("sheer")
                })
                .unwrap_or(false)
        })
        .unwrap_or(false);

    let bow = spec
        .subject
        .of(Category::Accessory)
        .iter()
        .find(|c| c.noun.contains("bow") || c.noun.contains("ribbon"))
        .map(|c| {
            c.attributes
                .get(&AttrKey::Color)
                .and_then(|a| named(&a.value))
                .unwrap_or_else(|| Rgb::hex("#c6293c"))
        });

    let hair_component = spec.subject.of(Category::Hair);
    let style = if hair_component
        .iter()
        .any(|c| c.noun.contains("ponytail"))
    {
        HairStyle::Ponytail
    } else if hair_component.is_empty() {
        HairStyle::Loose
    } else {
        HairStyle::from_word(&hair_component[0].noun, attrs)
    };

    let hair_len = attrs
        .get(&AttrKey::HairLength)
        .map(|a| a.value.to_ascii_lowercase())
        .map(|v| {
            if v.contains("long") {
                1.35
            } else if v.contains("short") {
                0.45
            } else if v.contains("very") {
                1.8
            } else {
                1.0
            }
        })
        .unwrap_or(1.0);

    let mut c = spec.controls.clone();
    c.hair_length = (c.hair_length * hair_len).clamp(0.35, 2.0);
    // "loose" and "tight" are properties of the garment, and they change the
    // contour it is cut on rather than its colour.
    if let Some(g) = spec.subject.of(Category::Garment).first() {
        match g.attributes.get(&AttrKey::Material).map(|a| a.value.as_str()) {
            Some("loose") => c.looseness = (c.looseness * 1.6).clamp(1.0, 3.0),
            Some("tight") => c.looseness = 0.45,
            _ => {}
        }
    }
    if spec.subject.pose.dynamic > 0.4 {
        c.lean = (c.lean + 0.05 * spec.subject.pose.dynamic.signum()).clamp(-0.12, 0.12);
    }

    let fig = Fig {
        id: spec.id.to_string(),
        unit: spec.cell.unit,
        cell: spec.cell,
        xf: Affine::about(
            spec.cell.at(0.0, a::HIP_Y),
            c.lean,
        ),
        skin: skin_pair,
        hair: (hair_base, hair_base.lighten(0.22)),
        eye,
        garment,
        garment_long,
        umbrella,
        umbrella_translucent,
        bow,
        style,
        c,
    };
    fig.draw(scene)
}

impl Fig {
    fn px(&self, x: f32, y: f32) -> Pt {
        self.xf.apply(self.cell.at(x, y))
    }

    fn path(&self, pts: &[(f32, f32)], closed: bool, tension: f32) -> Path {
        let v: Vec<Pt> = pts.iter().map(|(x, y)| self.px(*x, *y)).collect();
        Path::smooth(&v, closed, tension)
    }

    fn ribbon(&self, pts: &[(f32, f32)], w0: f32, w1: f32) -> Path {
        let v: Vec<Pt> = pts.iter().map(|(x, y)| self.px(*x, *y)).collect();
        Path::smooth(&v, false, 1.0).tapered(w0 * self.unit, w1 * self.unit)
    }

    fn ellipse(&self, x: f32, y: f32, rx: f32, ry: f32) -> Path {
        Path::ellipse(self.px(x, y), rx * self.unit, ry * self.unit)
    }

    fn add(&self, scene: &mut Scene, role: &str, path: Path, layer: i32, paint: Paint) {
        scene.add(&self.id, role, path, layer, paint);
    }

    fn draw(&self, scene: &mut Scene) -> FigureTrace {
        let mut trace = FigureTrace::default();
        let group_before = scene.surfaces.len();

        self.draw_hair_back(scene, &mut trace);
        self.draw_body(scene, &mut trace);
        self.draw_head(scene, &mut trace);
        self.draw_hair_front(scene, &mut trace);
        self.draw_clothes(scene, &mut trace);
        self.draw_bow(scene, &mut trace);
        self.draw_umbrella(scene, &mut trace);

        trace
            .ports
            .extend(scene.ports.keys().filter(|k| k.starts_with(&self.id)).cloned());
        trace
            .notes
            .push(format!("{} surfaces for {}", scene.surfaces.len() - group_before, self.id));
        trace
    }

    fn joint(&self, shoulder: (f32, f32), theta: f32, len: f32) -> (f32, f32) {
        (
            shoulder.0 + theta.sin() * len,
            shoulder.1 + theta.cos() * len,
        )
    }

    // ------------------------------------------------------------------ body ---

    fn draw_body(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let (light, dark) = self.skin;
        let body = Paint::gradient(light, dark, 200.0, self.unit * 2.2)
            .ink(dark.darken(0.45), (self.unit * 0.022).max(0.9))
            .shadow(0.25);

        // Torso. One contour from the trapezius to the crotch, so the waist and
        // the hips are curves of the same path rather than two stacked shapes.
        let torso = self.path(
            &[
                (0.00, a::NECK - 0.02),
                (0.24, a::SHOULDER_Y - 0.10),
                (a::SHOULDER_X, a::SHOULDER_Y),
                (a::BUST_X, a::BUST_Y),
                (a::WAIST_X + 0.04, a::WAIST_Y - 0.10),
                (a::WAIST_X, a::WAIST_Y),
                (a::HIP_X, a::HIP_Y - 0.05),
                (a::HIP_X * 0.92, a::HIP_Y + 0.10),
                (a::HIP_X * 0.55, a::CROTCH_Y),
                (0.00, a::CROTCH_Y + 0.04),
                (-a::HIP_X * 0.55, a::CROTCH_Y),
                (-a::HIP_X * 0.92, a::HIP_Y + 0.10),
                (-a::HIP_X, a::HIP_Y - 0.05),
                (-a::WAIST_X, a::WAIST_Y),
                (-a::WAIST_X - 0.04, a::WAIST_Y - 0.10),
                (-a::BUST_X, a::BUST_Y),
                (-a::SHOULDER_X, a::SHOULDER_Y),
                (-0.24, a::SHOULDER_Y - 0.10),
            ],
            true,
            1.0,
        );
        self.add(scene, "figure.torso", torso, 112, body);
        trace.parts.push(("figure.torso".into(), "figure.anatomy/1".into()));

        // Legs: separate contours, so the negative space between the thighs is
        // frame, not an artefact of a union. The outer line carries the
        // anatomical stations — thigh mass, knee, calf bulge below the knee,
        // narrow ankle — instead of a straight taper.
        for (side, sx) in [(-1.0f32, -1.0f32), (1.0, 1.0)] {
            let knee_x = sx * 0.32;
            let ankle_x = sx * 0.28;
            let leg = self.path(
                &[
                    (sx * a::HIP_X * 0.82, a::HIP_Y + 0.02),
                    (sx * a::HIP_X * 0.76, a::HIP_Y + 0.45),
                    (sx * 0.42, a::KNEE_Y - 0.55),
                    (knee_x + sx * 0.07, a::KNEE_Y),
                    (knee_x + sx * 0.03, a::KNEE_Y + 0.30),
                    (sx * 0.36, a::KNEE_Y + 0.78), // calf bulge
                    (ankle_x + sx * 0.06, a::ANKLE_Y - 0.30),
                    (ankle_x, a::ANKLE_Y),
                    (sx * 0.19, a::ANKLE_Y + 0.12),
                    (sx * 0.16, a::ANKLE_Y + 0.02),
                    (sx * 0.09, a::KNEE_Y + 0.10),
                    (sx * 0.10, a::CROTCH_Y - 0.08),
                ],
                true,
                1.0,
            );
            self.add(scene, "figure.leg", leg, 110, body);
            // Shoe: a heel-to-toe contour pointing outward, not an ellipse.
            let shoe_pts = anatomy::foot_outline((ankle_x, a::ANKLE_Y), sx, a::SOLE_Y - a::ANKLE_Y);
            let shoe = self.path(&shoe_pts, true, 1.0);
            self.add(
                scene,
                "figure.shoe",
                shoe,
                111,
                Paint::flat(Rgb::hex("#241c19")),
            );
            if side > 0.0 {
                trace.parts.push(("figure.leg".into(), "figure.anatomy/1".into()));
            }
        }

        // Arms: profile outlines (anatomy::profiled_limb), not linear tapers.
        // Each segment is a closed contour whose width follows the muscle
        // profile — deltoid bulge, forearm bulge, narrow wrist — and the
        // forearm overlaps the elbow so the limb reads as one continuous form.
        // The hand is a single palm-to-fingertip contour with a thumb wedge.
        for (side, lift) in [(1.0f32, self.c.arm_lift_r), (-1.0, self.c.arm_lift_l)] {
            let shoulder = (side * a::SHOULDER_X * 0.90, a::SHOULDER_Y + 0.02);
            let theta = lift;
            let elbow = self.joint(shoulder, theta, a::UPPER_ARM * 0.62);
            // The forearm hangs: an elbow does not continue the upper arm in a
            // straight line, and a straight line is what made the first pass
            // look like a broom.
            let drop = theta * 0.30 + side * 0.06;
            let wrist = self.joint(elbow, drop, a::FOREARM);
            let upper_mid = (
                shoulder.0 + (elbow.0 - shoulder.0) * 0.45,
                shoulder.1 + (elbow.1 - shoulder.1) * 0.45,
            );
            let upper_pts = anatomy::profiled_limb(&[shoulder, upper_mid, elbow], profile::UPPER_ARM);
            let upper = self.path(&upper_pts, true, 1.0);
            self.add(scene, "figure.arm.upper", upper, 118, body);
            // Forearm starts above the elbow so the joint has no seam gap.
            let fore_start = (
                elbow.0 - drop.sin() * 0.14,
                elbow.1 - drop.cos() * 0.14,
            );
            let fore_mid = (
                fore_start.0 + (wrist.0 - fore_start.0) * 0.35,
                fore_start.1 + (wrist.1 - fore_start.1) * 0.35,
            );
            let fore_pts = anatomy::profiled_limb(&[fore_start, fore_mid, wrist], profile::FOREARM);
            let fore = self.path(&fore_pts, true, 1.0);
            self.add(scene, "figure.arm.fore", fore, 119, body);
            let hand_pts = anatomy::hand_outline(wrist, drop, 0.42, 0.165, -side);
            let hand = self.path(&hand_pts, true, 1.0);
            self.add(scene, "figure.hand", hand, 120, body);
            scene.port(
                &format!("{}/shoulder.{}", self.id, if side > 0.0 { "r" } else { "l" }),
                self.px(shoulder.0, shoulder.1),
                theta,
                self.unit,
            );
            scene.port(
                &format!("{}/wrist.{}", self.id, if side > 0.0 { "r" } else { "l" }),
                self.px(wrist.0, wrist.1),
                drop,
                self.unit,
            );
            trace.parts.push(("figure.arm".into(), "figure.anatomy/1".into()));
        }

        // Neck.
        let neck = self.path(
            &[
                (-0.13, a::NECK - 0.14),
                (0.13, a::NECK - 0.14),
                (0.15, a::NECK + 0.10),
                (-0.15, a::NECK + 0.10),
            ],
            true,
            1.0,
        );
        self.add(scene, "figure.neck", neck, 111, Paint::gradient(light.darken(0.12), dark, 90.0, self.unit));
        // Chin shadow cast onto the upper neck: the head is above it, so the
        // shadow belongs to the head's form, not to the neck's gradient.
        let neck_shadow = self.ellipse(0.0, a::NECK - 0.04, 0.115, 0.055);
        self.add(
            scene,
            "figure.neck-shadow",
            neck_shadow,
            112,
            Paint::flat(dark.darken(0.30)).alpha(0.45),
        );
    }

    // ------------------------------------------------------------------ head ---

    fn draw_head(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let (light, dark) = self.skin;
        let skin_paint = Paint::gradient(light.lighten(0.05), dark, 205.0, self.unit * 1.2)
            .ink(dark.darken(0.45), (self.unit * 0.02).max(0.8));

        // Jaw and cheekbones are the contour; the cranium above is covered by
        // hair. This is why the face does not look like an ellipse.
        let head = self.path(
            &[
                (0.00, -0.04),
                (a::HEAD_HALF * 0.86, 0.18),
                (a::HEAD_HALF, 0.46),
                (a::HEAD_HALF * 0.82, 0.72),
                (a::HEAD_HALF * 0.44, a::CHIN - 0.06),
                (0.00, a::CHIN),
                (-a::HEAD_HALF * 0.44, a::CHIN - 0.06),
                (-a::HEAD_HALF * 0.82, 0.72),
                (-a::HEAD_HALF, 0.46),
                (-a::HEAD_HALF * 0.86, 0.18),
            ],
            true,
            1.0,
        );
        self.add(scene, "figure.head", head, 113, skin_paint);
        trace.parts.push(("figure.head".into(), "figure.anatomy/1".into()));

        for side in [-1.0f32, 1.0] {
            let ear = self.ellipse(side * (a::HEAD_HALF + 0.01), 0.50, 0.045, 0.075);
            self.add(scene, "figure.ear", ear, 112, skin_paint);
        }

        // Face. Features are placed by anatomical fractions of head height
        // (crown 0 → chin 1.02): eye line ≈ 0.58, brow ≈ 0.13 above the eye
        // line, nose tip ≈ 0.75, mouth ≈ 0.85. The previous placement (brow
        // 0.17 above a hexagonal sclera with a small centred iris) is what
        // produced the googly-eye read; the eye is now a tall almond whose
        // iris touches the upper lash, with a thick tapered lash line.
        let ink = Rgb::hex("#2a1c18");
        for side in [-1.0f32, 1.0] {
            let ex = side * 0.135;
            let ey = 0.58;
            let sclera = self.path(
                &[
                    (ex - 0.095, ey + 0.012),
                    (ex - 0.052, ey - 0.056),
                    (ex + 0.018, ey - 0.076),
                    (ex + 0.084, ey - 0.030),
                    (ex + 0.090, ey + 0.016),
                    (ex + 0.028, ey + 0.056),
                    (ex - 0.046, ey + 0.050),
                ],
                true,
                1.0,
            );
            self.add(
                scene,
                "figure.eye",
                sclera,
                118,
                Paint::flat(Rgb::hex("#f4eee8")),
            );
            let iris = self.ellipse(ex + 0.008, ey - 0.006, 0.048, 0.062);
            self.add(
                scene,
                "figure.iris",
                iris,
                119,
                Paint::radial(self.eye.lighten(0.18), self.eye.darken(0.55), self.unit * 0.065),
            );
            let pupil = self.ellipse(ex + 0.008, ey + 0.002, 0.020, 0.032);
            self.add(scene, "figure.pupil", pupil, 120, Paint::flat(Rgb::hex("#120c0a")));
            let glint = self.ellipse(ex - 0.006, ey - 0.026, 0.013, 0.016);
            self.add(
                scene,
                "figure.glint",
                glint,
                121,
                Paint::flat(Rgb::hex("#ffffff")).alpha(0.92),
            );
            let glint2 = self.ellipse(ex + 0.018, ey + 0.030, 0.007, 0.009);
            self.add(
                scene,
                "figure.glint",
                glint2,
                121,
                Paint::flat(Rgb::hex("#ffffff")).alpha(0.55),
            );
            // Upper lash: a thick tapered line along the top of the almond is
            // what makes the eye read as an eye at 40 px. Widths are in head
            // units (× unit in px), so 0.05 ≈ 2.7 px at unit 55.
            let lash = self.ribbon(
                &[
                    (ex - 0.100, ey - 0.002),
                    (ex - 0.040, ey - 0.066),
                    (ex + 0.028, ey - 0.080),
                    (ex + 0.096, ey - 0.024),
                ],
                0.030,
                0.052,
            );
            self.add(scene, "figure.lash", lash, 122, Paint::flat(ink));
            // Lower lash: thin, quieter than the upper line.
            let lower = self.ribbon(
                &[
                    (ex - 0.070, ey + 0.038),
                    (ex + 0.005, ey + 0.056),
                    (ex + 0.070, ey + 0.030),
                ],
                0.010,
                0.014,
            );
            self.add(
                scene,
                "figure.lash.lower",
                lower,
                118,
                Paint::flat(ink).alpha(0.55),
            );
            let brow = self.ribbon(
                &[
                    (ex - 0.075, 0.465),
                    (ex - 0.010, 0.438),
                    (ex + 0.065, 0.452),
                ],
                0.028,
                0.016,
            );
            self.add(
                scene,
                "figure.brow",
                brow,
                121,
                Paint::flat(self.hair.0.darken(0.25)),
            );
            // Cheek blush: a soft alpha wash, part of the anime face grammar.
            let blush = self.ellipse(side * 0.205, 0.725, 0.058, 0.030);
            self.add(
                scene,
                "figure.blush",
                blush,
                117,
                Paint::flat(Rgb::hex("#d97b6a")).alpha(0.30),
            );
        }
        // Nose: a short shadow stroke at the nose-tip fraction, not a shape.
        let nose = self.ribbon(&[(0.014, 0.715), (0.026, 0.758)], 0.014, 0.020);
        self.add(
            scene,
            "figure.nose",
            nose,
            118,
            Paint::flat(dark.darken(0.25)).alpha(0.8),
        );
        let mouth = self.ribbon(&[(-0.042, 0.848), (0.0, 0.864), (0.042, 0.850)], 0.013, 0.013);
        self.add(
            scene,
            "figure.mouth",
            mouth,
            118,
            Paint::flat(Rgb::hex("#8d4a44")),
        );

        scene.port(
            &format!("{}/crown", self.id),
            self.px(0.0, 0.02),
            0.0,
            self.unit,
        );
        scene.port(
            &format!("{}/head", self.id),
            self.px(0.0, 0.52),
            0.0,
            self.unit,
        );
        scene.port(&format!("{}/chin", self.id), self.px(0.0, a::CHIN), 0.0, self.unit);
        scene.port(
            &format!("{}/hip", self.id),
            self.px(0.0, a::HIP_Y),
            0.0,
            self.unit,
        );
        trace.ports.push(format!("{}/crown", self.id));
    }

    // ------------------------------------------------------------------ hair ---

    fn draw_hair_back(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let (base, hi) = self.hair;
        let paint = Paint::gradient(base.darken(0.18), hi, 250.0, self.unit * 2.4)
            .ink(base.darken(0.6), (self.unit * 0.02).max(0.8));
        let len = self.c.hair_length;
        let drop = 1.1 + len * 1.5;

        match self.style {
            HairStyle::Short => {}
            HairStyle::Ponytail | HairStyle::Bun => {
                // The back mass is the skull, not a curtain: the tail is separate.
                let back = self.path(
                    &[
                        (0.30, 0.20),
                        (0.36, 0.75),
                        (0.28, 1.20),
                        (0.0, 1.32),
                        (-0.28, 1.20),
                        (-0.36, 0.75),
                        (-0.30, 0.20),
                        (0.0, -0.10),
                    ],
                    true,
                    1.0,
                );
                self.add(scene, "hair.back", back, 108, paint);
            }
            _ => {
                let back = self.path(
                    &[
                        (0.32, 0.22),
                        (0.44, 0.90),
                        (0.50, 1.60),
                        (0.46, drop),
                        (0.20, drop + 0.22),
                        (0.0, drop + 0.10),
                        (-0.20, drop + 0.22),
                        (-0.46, drop),
                        (-0.50, 1.60),
                        (-0.44, 0.90),
                        (-0.32, 0.22),
                        (0.0, -0.12),
                    ],
                    true,
                    1.0,
                );
                self.add(scene, "hair.back", back, 108, paint);
            }
        }
        trace.parts.push(("hair.back".into(), "hair.mass/1".into()));

        if self.style == HairStyle::Ponytail || self.style == HairStyle::Bun {
            self.draw_ponytail(scene, trace);
        }
        if self.style == HairStyle::Twintails {
            for side in [-1.0f32, 1.0] {
                self.draw_tail(
                    scene,
                    trace,
                    side * 0.30,
                    0.02,
                    side * 0.55,
                    0.55 + self.c.ponytail_length * 1.4,
                    "hair.twintail",
                );
            }
        }
        if self.style == HairStyle::Braid {
            let mut pts = Vec::new();
            for i in 0..9 {
                let t = i as f32;
                pts.push((0.36 + 0.03 * (t * 1.3).sin(), 0.30 + t * 0.32 * self.c.hair_length));
            }
            let braid = self.ribbon(&pts, 0.20, 0.10);
            self.add(scene, "hair.braid", braid, 107, paint);
            for i in 0..6 {
                let knot = self.ellipse(
                    0.36 + 0.03 * (i as f32 * 1.3).sin(),
                    0.34 + i as f32 * 0.40 * self.c.hair_length,
                    0.115,
                    0.075,
                );
                self.add(
                    scene,
                    "hair.braid.knot",
                    knot,
                    108,
                    Paint::flat(base.lighten(0.10)),
                );
            }
        }
    }

    fn draw_ponytail(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let (base, hi) = self.hair;
        let root = (0.10f32, -0.06f32);
        let len = self.c.ponytail_length;
        let tip = 1.6 + len * 1.9;
        self.draw_tail(scene, trace, root.0, root.1, 0.86, tip, "hair.ponytail");
        // The tie: a band around the root, in the hair colour, so the mass reads
        // as gathered rather than as a second head.
        let tie = self.ellipse(root.0 + 0.06, root.1 + 0.06, 0.11, 0.07);
        self.add(
            scene,
            "hair.tie",
            tie,
            109,
            Paint::flat(base.darken(0.25)).ink(base.darken(0.6), 0.8),
        );
        let _ = hi;
        scene.port(
            &format!("{}/ponytail.root", self.id),
            self.px(root.0 + 0.06, root.1 + 0.06),
            -0.5,
            self.unit,
        );
        trace.ports.push(format!("{}/ponytail.root", self.id));
    }

    fn draw_tail(
        &self,
        scene: &mut Scene,
        trace: &mut FigureTrace,
        x0: f32,
        y0: f32,
        out: f32,
        len: f32,
        role: &str,
    ) {
        let (base, hi) = self.hair;
        let spines: [(&str, f32, f32); 3] = [
            ("a", 0.34, 0.06),
            ("b", 0.24, 0.0),
            ("c", 0.16, -0.07),
        ];
        for (tag, width, drift) in spines {
            let pts = [
                (x0, y0),
                (x0 + out * 0.30 + drift * 0.2, y0 - 0.16),
                (x0 + out * 0.62 + drift, y0 + len * 0.22),
                (x0 + out * 0.80 + drift * 1.4, y0 + len * 0.58),
                (x0 + out * 0.86 + drift * 1.6, y0 + len * 0.86),
                (x0 + out * 0.70 + drift, y0 + len),
            ];
            let ribbon = self.ribbon(&pts, width, 0.02);
            let paint = Paint::gradient(base, hi, 250.0, self.unit * 1.4)
                .ink(base.darken(0.55), (self.unit * 0.016).max(0.6));
            self.add(scene, &format!("{role}.{tag}"), ribbon, 106, paint);
        }
        // Strand separation + a highlight following the main lock's spine:
        // two thin dark seams between the locks and one light ribbon along
        // the outer lock, so the tail reads as gathered strands, not a slab.
        for drift in [0.05f32, -0.04] {
            let seam_pts = [
                (x0 + drift * 0.4, y0 + 0.04),
                (x0 + out * 0.62 + drift, y0 + len * 0.22),
                (x0 + out * 0.80 + drift * 1.4, y0 + len * 0.58),
                (x0 + out * 0.72 + drift, y0 + len * 0.97),
            ];
            let seam = self.ribbon(&seam_pts, 0.020, 0.008);
            self.add(
                scene,
                &format!("{role}.seam"),
                seam,
                107,
                Paint::flat(base.darken(0.45)).alpha(0.55),
            );
        }
        let hl_pts = [
            (x0 + 0.02, y0 + 0.02),
            (x0 + out * 0.34, y0 - 0.10),
            (x0 + out * 0.64, y0 + len * 0.24),
            (x0 + out * 0.80, y0 + len * 0.56),
            (x0 + out * 0.84, y0 + len * 0.82),
        ];
        let hl = self.ribbon(&hl_pts, 0.055, 0.012);
        self.add(
            scene,
            &format!("{role}.highlight"),
            hl,
            107,
            Paint::flat(hi.lighten(0.10)).alpha(0.55),
        );
        trace.parts.push((role.into(), "hair.strand/1".into()));
    }

    fn draw_hair_front(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let (base, hi) = self.hair;
        let paint = Paint::gradient(hi.mix(base, 0.35), base.darken(0.10), 280.0, self.unit * 1.1)
            .ink(base.darken(0.6), (self.unit * 0.018).max(0.7));

        // Skull cap. Its lower edge *is* the hairline, so the forehead shape is a
        // property of the style rather than a stripe painted over the face.
        let cap = self.path(
            &[
                (a::HEAD_HALF * 1.04, 0.44),
                (a::HEAD_HALF * 1.10, 0.10),
                (0.20, -0.16),
                (0.0, -0.21),
                (-0.20, -0.16),
                (-a::HEAD_HALF * 1.10, 0.10),
                (-a::HEAD_HALF * 1.04, 0.44),
                (-0.24, 0.40),
                (-0.10, 0.26),
                (0.0, 0.31),
                (0.10, 0.26),
                (0.24, 0.40),
            ],
            true,
            1.0,
        );
        self.add(scene, "hair.cap", cap, 116, paint);
        trace.parts.push(("hair.cap".into(), "hair.mass/1".into()));

        // Cap highlights: thin ribbons following the scalp growth direction,
        // so the crown catches light along the strands rather than uniformly.
        for off in [-0.13f32, 0.0, 0.13] {
            let hl = self.ribbon(
                &[
                    (off * 0.45, -0.13),
                    (off * 0.95, 0.06),
                    (off * 1.35, 0.22),
                ],
                0.038,
                0.018,
            );
            self.add(
                scene,
                "hair.highlight",
                hl,
                118,
                Paint::flat(hi.lighten(0.10)).alpha(0.50),
            );
        }

        // Bangs: five locks with pointed tips of staggered length falling
        // past the brow line.
        for (i, (cx, tip)) in [
            (-0.24f32, 0.60f32),
            (-0.12, 0.68),
            (0.0, 0.73),
            (0.12, 0.66),
            (0.24, 0.58),
        ]
        .iter()
        .enumerate()
        {
            let (cx, tip) = (*cx, *tip);
            let lock = self.path(
                &[
                    (cx - 0.105, 0.13),
                    (cx + 0.105, 0.16),
                    (cx + 0.075, tip - 0.09),
                    (cx + 0.008, tip),
                    (cx - 0.070, tip - 0.15),
                ],
                true,
                1.0,
            );
            let p = if i == 2 {
                Paint::gradient(hi, base, 265.0, self.unit).ink(base.darken(0.55), 0.8)
            } else {
                paint
            };
            self.add(scene, "hair.bang", lock, 117, p);
        }

        // Side locks framing the jaw, longer than the bangs.
        for side in [-1.0f32, 1.0] {
            let lock = self.ribbon(
                &[
                    (side * a::HEAD_HALF * 1.02, 0.16),
                    (side * (a::HEAD_HALF + 0.05), 0.55),
                    (side * (a::HEAD_HALF + 0.02), 0.95 + self.c.hair_length * 0.5),
                ],
                0.20,
                0.03,
            );
            self.add(scene, "hair.sidelock", lock, 116, paint);
        }
        trace.parts.push(("hair.front".into(), "hair.strand/1".into()));
    }

    // ---------------------------------------------------------------- clothes ---

    fn draw_clothes(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let Some((base, dark)) = self.garment else {
            return;
        };
        let loose = self.c.looseness;
        // Cut is selected by the garment noun (build()): a robe/coat/dress/
        // kimono is a long shell with wide sleeves and a sash; a shirt/blouse
        // is the hip-length shell. Same torso landmarks, different contour.
        let long = self.garment_long;
        let wide = 0.05 * loose + if long { 0.07 } else { 0.0 };
        let hem = if long {
            a::KNEE_Y + 0.55
        } else {
            a::HIP_Y + 0.45 + 0.12 * loose
        };
        // Tension below 1 and extra landmarks at the shoulders: a smooth spline
        // through a sharp corner overshoots, and the overshoot was the spike at
        // the collarbone.
        let shirt = self.path(
            &[
                (0.22, a::NECK + 0.06),
                (0.42, a::SHOULDER_Y - 0.02),
                (a::SHOULDER_X + wide * 0.6, a::SHOULDER_Y + 0.06),
                (0.54 + wide * 0.5, a::SHOULDER_Y + 0.30),
                (a::BUST_X + wide + 0.04, a::BUST_Y),
                (a::WAIST_X + wide + 0.08, a::WAIST_Y + 0.02),
                (a::HIP_X + wide + 0.08, a::HIP_Y + 0.04),
                (a::HIP_X + wide + if long { 0.18 } else { 0.04 }, hem),
                (0.22, hem + 0.10),
                (-0.22, hem + 0.10),
                (-a::HIP_X - wide - if long { 0.18 } else { 0.04 }, hem),
                (-a::HIP_X - wide - 0.08, a::HIP_Y + 0.04),
                (-a::WAIST_X - wide - 0.08, a::WAIST_Y + 0.02),
                (-a::BUST_X - wide - 0.04, a::BUST_Y),
                (-0.54 - wide * 0.5, a::SHOULDER_Y + 0.30),
                (-a::SHOULDER_X - wide * 0.6, a::SHOULDER_Y + 0.06),
                (-0.42, a::SHOULDER_Y - 0.02),
                (-0.22, a::NECK + 0.06),
                (0.0, a::NECK + 0.26),
            ],
            true,
            0.45,
        );
        let paint = Paint::gradient(base, dark, 210.0, self.unit * 2.0)
            .ink(dark.darken(0.35), (self.unit * 0.02).max(0.8))
            .shadow(0.3);
        self.add(scene, "garment.shell", shirt, 114, paint);
        // The open neckline: a patch of the body the garment does not cover, so
        // the collar reads as an opening rather than as a painted V. A long
        // robe/kimono cut opens deeper, to the chest.
        let neckline = self.path(
            &[
                (-0.12, a::NECK + 0.02),
                (0.0, a::NECK + if long { 0.58 } else { 0.30 }),
                (0.12, a::NECK + 0.02),
            ],
            true,
            0.6,
        );
        self.add(
            scene,
            "garment.neckline",
            neckline,
            115,
            Paint::flat(self.skin.0.darken(0.12)),
        );
        trace.parts.push(("garment.shell".into(), "cloth.shell/1".into()));

        if long {
            // Sash: a band tied at the waist over the shell. Its width follows
            // the shell contour at the waist, so it sits on the garment.
            let sash = self.path(
                &[
                    (-(a::WAIST_X + wide + 0.10), a::WAIST_Y - 0.10),
                    (a::WAIST_X + wide + 0.10, a::WAIST_Y - 0.10),
                    (a::WAIST_X + wide + 0.12, a::WAIST_Y + 0.13),
                    (-(a::WAIST_X + wide + 0.12), a::WAIST_Y + 0.13),
                ],
                true,
                0.5,
            );
            self.add(
                scene,
                "garment.sash",
                sash,
                116,
                Paint::flat(dark.darken(0.28)).ink(dark.darken(0.5), 0.8),
            );
            trace.parts.push(("garment.sash".into(), "cloth.shell/1".into()));
        }

        // Sleeves ride on the upper arm, so they move when the arm moves. A
        // long cut flares to a wide cuff (profile outline); a shirt sleeve is
        // a short tapered ribbon.
        for (side, lift) in [(1.0f32, self.c.arm_lift_r), (-1.0, self.c.arm_lift_l)] {
            let shoulder = (side * a::SHOULDER_X * 0.90, a::SHOULDER_Y + 0.02);
            if long {
                let end = self.joint(shoulder, lift, a::UPPER_ARM * 0.78);
                let mid = (
                    shoulder.0 + (end.0 - shoulder.0) * 0.5,
                    shoulder.1 + (end.1 - shoulder.1) * 0.5,
                );
                let pts = anatomy::limb_outline(&[shoulder, mid, end], &[0.165 + wide * 0.4, 0.155 + wide * 0.4, 0.215 + wide * 0.4]);
                let sleeve = self.path(&pts, true, 1.0);
                self.add(scene, "garment.sleeve", sleeve, 122, paint);
            } else {
                let end = self.joint(shoulder, lift, a::UPPER_ARM * 0.60);
                let sleeve = self.ribbon(&[shoulder, end], 0.31 + wide, 0.25 + wide);
                self.add(scene, "garment.sleeve", sleeve, 122, paint);
            }
        }

        // Folds are strokes rooted at the hem, not noise: two long ones where the
        // cloth hangs from the hips, two short ones at the waist.
        let fold = Paint::flat(dark.darken(0.18)).alpha(0.55);
        for (i, (x0, x1, y0, y1)) in [
            (-0.14f32, -0.22f32, hem - 0.05f32, hem + 0.10f32),
            (0.10, 0.02, hem - 0.08, hem + 0.11),
            (0.34, 0.42, hem - 0.22, hem + 0.02),
            (-0.40, -0.46, a::WAIST_Y - 0.10, a::WAIST_Y + 0.28),
        ]
        .iter()
        .enumerate()
        {
            let (x0, x1, y0, y1) = (*x0, *x1, *y0, *y1);
            let f = self.ribbon(
                &[(x0, y0), ((x0 + x1) * 0.5, (y0 + y1) * 0.5), (x1, y1)],
                0.035,
                0.012,
            );
            self.add(scene, "garment.fold", f, 115, if i % 2 == 0 { fold } else { fold.alpha(0.4) });
        }
        trace.parts.push(("garment.fold".into(), "cloth.fold/1".into()));
    }

    // -------------------------------------------------------------- umbrella --

    /// A held umbrella: shaft from the right wrist port to an apex above the
    /// head, a scalloped canopy dome, and ribs from apex to canopy edge.
    /// Translucency is a paint property (`translucent` material → alpha 0.5);
    /// the evaluator measures it from the emitted paint, not from a claim.
    fn draw_umbrella(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let Some(colour) = self.umbrella else { return };
        let shoulder = (a::SHOULDER_X * 0.90, a::SHOULDER_Y + 0.02);
        let theta = self.c.arm_lift_r;
        let elbow = self.joint(shoulder, theta, a::UPPER_ARM * 0.62);
        let drop = theta * 0.30 + 0.06;
        let wrist = self.joint(elbow, drop, a::FOREARM);
        let apex = (0.22f32, -1.05f32);

        let shaft = self.ribbon(
            &[wrist, (0.34, 1.15), (apex.0 + 0.03, apex.1 + 0.55), apex],
            0.038,
            0.030,
        );
        self.add(
            scene,
            "umbrella.shaft",
            shaft,
            127,
            Paint::flat(Rgb::hex("#2b2118")),
        );

        // Canopy: dome arc over the top, scalloped lower edge back underneath.
        let canopy_pts = [
            (-1.18f32, -0.42f32),
            (-0.92, -0.92),
            (-0.40, -1.16),
            (apex.0, -1.30),
            (0.84, -1.16),
            (1.22, -0.92),
            (1.48, -0.42),
            (1.18, -0.33),
            (0.90, -0.47),
            (0.62, -0.33),
            (apex.0 + 0.10, -0.47),
            (0.04, -0.33),
            (-0.24, -0.47),
            (-0.52, -0.33),
            (-0.80, -0.47),
            (-1.02, -0.33),
        ];
        let canopy = self.path(&canopy_pts, true, 0.75);
        let alpha = if self.umbrella_translucent { 0.50 } else { 0.88 };
        let canopy_paint = Paint::gradient(colour.lighten(0.10), colour.darken(0.22), 255.0, self.unit * 1.6)
            .ink(colour.darken(0.5), (self.unit * 0.018).max(0.7))
            .alpha(alpha);
        self.add(scene, "umbrella.canopy", canopy, 128, canopy_paint);

        // Ribs: from the apex to each scallop valley, opaque over the canopy.
        for (ex, ey) in [
            (-1.05f32, -0.40f32),
            (-0.55, -0.40),
            (0.02, -0.40),
            (0.58, -0.40),
            (1.12, -0.40),
        ] {
            let rib = self.ribbon(
                &[
                    (apex.0, apex.1 - 0.18),
                    ((apex.0 + ex) * 0.5, -0.95),
                    (ex, ey),
                ],
                0.022,
                0.014,
            );
            self.add(
                scene,
                "umbrella.rib",
                rib,
                129,
                Paint::flat(colour.darken(0.42)).alpha(0.85),
            );
        }
        // Ferrule tip above the apex.
        let tip = self.ribbon(&[apex, (apex.0, apex.1 - 0.22)], 0.035, 0.010);
        self.add(
            scene,
            "umbrella.tip",
            tip,
            129,
            Paint::flat(colour.darken(0.42)),
        );
        scene.port(
            &format!("{}/umbrella", self.id),
            self.px(apex.0, apex.1),
            0.0,
            self.unit,
        );
        trace.parts.push(("umbrella.canopy".into(), "prop.umbrella/1".into()));
        trace.ports.push(format!("{}/umbrella", self.id));
    }

    // ------------------------------------------------------------------- bow ---

    fn draw_bow(&self, scene: &mut Scene, trace: &mut FigureTrace) {
        let Some(colour) = self.bow else { return };
        let at = self.px(0.16, 0.02);
        let s = self.unit * self.c.bow_scale;
        let dir = -0.55f32;
        let lobe = |sign: f32| -> Path {
            let p = |x: f32, y: f32| {
                at.add(Pt::polar(x * s, dir).add(Pt::new(0.0, y * s)))
                    .add(Pt::new(-sign * 0.0, 0.0))
            };
            Path::smooth(
                &[
                    p(sign * 0.04, -0.03),
                    p(sign * 0.20, -0.16),
                    p(sign * 0.34, -0.10),
                    p(sign * 0.36, 0.05),
                    p(sign * 0.22, 0.14),
                    p(sign * 0.06, 0.05),
                ],
                true,
                1.0,
            )
        };
        let paint = Paint::radial(colour.lighten(0.12), colour.darken(0.35), s * 0.4)
            .ink(colour.darken(0.55), (s * 0.012).max(0.6))
            .shadow(0.2);
        for sign in [-1.0f32, 1.0] {
            self.add(scene, "bow.lobe", lobe(sign), 124, paint);
        }
        let knot = Path::ellipse(at, s * 0.075, s * 0.065);
        self.add(
            scene,
            "bow.knot",
            knot,
            125,
            Paint::flat(colour.darken(0.18)).ink(colour.darken(0.6), 0.7),
        );
        // Two tails, the classic tell that it is a tied bow.
        for sign in [-1.0f32, 1.0] {
            let tail = Path::smooth(
                &[
                    at.add(Pt::new(sign * 0.05 * s, 0.02 * s)),
                    at.add(Pt::new(sign * 0.14 * s, 0.20 * s)),
                    at.add(Pt::new(sign * 0.22 * s, 0.34 * s)),
                ],
                false,
                1.0,
            )
            .tapered(s * 0.11, s * 0.02);
            self.add(scene, "bow.tail", tail, 124, paint);
        }
        scene.port(&format!("{}/bow", self.id), at, dir, s);
        trace.ports.push(format!("{}/bow", self.id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn built(desc: &str) -> (Scene, FigureTrace) {
        let intent = prompt::interpret(desc);
        let subject = intent.subject().cloned().unwrap();
        let mut scene = Scene::new(640, 480);
        let cell = Cell::new(Pt::new(320.0, 30.0), 64.0);
        let trace = build(
            &mut scene,
            FigureSpec {
                id: "char-1",
                subject: &subject,
                cell,
                controls: &Controls::default(),
            },
        );
        (scene, trace)
    }

    #[test]
    fn a_figure_publishes_the_ports_an_attachment_needs() {
        let (scene, _) = built("an anime girl with a red bow");
        for p in ["char-1/crown", "char-1/head", "char-1/hip", "char-1/bow"] {
            assert!(scene.ports.contains_key(p), "missing port {p}");
        }
    }

    #[test]
    fn the_head_sits_above_the_torso_and_the_feet_below_it() {
        let (scene, _) = built("a girl standing");
        let head = scene.role_bounds("figure.head").unwrap();
        let torso = scene.role_bounds("figure.torso").unwrap();
        let leg = scene.role_bounds("figure.leg").unwrap();
        assert!(head.y0 < torso.y0, "head {head:?} torso {torso:?}");
        assert!(leg.y1 > torso.y1);
    }

    #[test]
    fn changing_the_hair_style_changes_the_silhouette() {
        let (loose, _) = built("a girl with long loose hair");
        let (tail, _) = built("a girl with long hair in a high ponytail");
        let a = loose.role_bounds("hair.back").unwrap();
        let b = tail.role_bounds("hair.back").unwrap();
        assert!(tail.role_count("hair.ponytail.a") == 1);
        assert!(!loose.surfaces.iter().any(|s| s.role == "hair.ponytail.a"));
        assert!(
            (a.h() - b.h()).abs() > 1.0,
            "the tail's mass must not be the loose mass: {a:?} {b:?}"
        );
    }

    #[test]
    fn a_garment_covers_the_torso_and_not_the_head() {
        let (scene, _) = built("a girl in a loose white shirt");
        let torso = scene.role_bounds("figure.torso").unwrap();
        let shirt = scene.group_roles("char-1");
        assert!(shirt.iter().any(|r| *r == "garment.shell"));
        let g = scene.role_bounds("garment.shell").unwrap();
        assert!(
            g.y0 <= torso.y0 + torso.h() * 0.15,
            "the shirt starts at the neck: {g:?} vs {torso:?}"
        );
        let head = scene.role_bounds("figure.head").unwrap();
        assert!(g.y0 > head.y0, "the shirt must not reach the skull");
    }

    #[test]
    fn a_robe_is_a_longer_shell_than_a_shirt_not_the_same_contour() {
        let (shirt, _) = built("a girl in a loose white shirt");
        let (robe, _) = built("a girl in a black robe");
        let s = shirt.role_bounds("garment.shell").unwrap();
        let r = robe.role_bounds("garment.shell").unwrap();
        assert!(
            r.y1 > s.y1 + 20.0,
            "robe hem {r:?} must fall well below shirt hem {s:?}"
        );
        assert_eq!(robe.role_count("garment.sash"), 1, "a robe is tied with a sash");
        assert_eq!(shirt.role_count("garment.sash"), 0);
    }

    #[test]
    fn an_umbrella_is_built_and_its_translucency_is_in_the_paint() {
        let (scene, _) = built("a girl with a translucent umbrella in the rain");
        assert!(scene.role_count("umbrella.canopy") >= 1, "canopy missing");
        assert!(scene.role_count("umbrella.rib") >= 3, "ribs missing");
        let canopy = scene
            .surfaces
            .iter()
            .find(|s| s.role == "umbrella.canopy")
            .unwrap();
        assert!(canopy.paint.alpha < 0.65, "translucent canopy alpha {}", canopy.paint.alpha);
        assert!(scene.ports.contains_key("char-1/umbrella"));
    }

    #[test]
    fn hands_are_contours_with_a_wrist_and_a_tip_not_ellipses() {
        let (scene, _) = built("a girl standing");
        assert_eq!(scene.role_count("figure.hand"), 2);
        // Each hand outline spans from wrist to fingertip: taller than wide.
        for surf in scene.surfaces.iter().filter(|s| s.role == "figure.hand") {
            let b = surf.path.bounds();
            assert!(b.h() > b.w(), "hand outline {b:?}");
        }
    }

    #[test]
    fn the_bow_is_attached_to_the_ponytail_root() {
        let (scene, _) = built("a girl with a high ponytail and a large red bow");
        let root = scene.ports["char-1/ponytail.root"].at;
        let bow = scene.ports["char-1/bow"].at;
        assert!(
            bow.dist(root) < 60.0,
            "bow at {bow:?} is not at the tail root {root:?}"
        );
    }
}
