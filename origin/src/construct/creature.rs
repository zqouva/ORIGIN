//! The quadruped abstraction: one body plan, parameterised by species.
//!
//! This replaces the previous routing in which every creature noun was sent
//! to the biped figure builder and drawn as a standing humanoid (see
//! `docs/AUDIT.md` D1). The construction is a skeleton — spine, neck, skull,
//! four legs with species-typical joints, tail — plus width profiles from
//! `anatomy`, the same mechanism the biped uses. Species is a parameter set
//! (proportions, ear shape, tail profile, mane/antlers, markings), not a
//! separate drawing per noun: a tiger and a dog share the skeleton and differ
//! in profiles, ears, tail and surface markings.
//!
//! Local units: x along the body (0 at the rear, head at +x, profile view
//! facing right), y down, ground at y = 2.62. Provenance
//! `creature.quadruped/1`. Developer-authored priors, not learned anatomy.

use crate::prompt::{AttrKey, Subject};

use super::anatomy::{limb_outline, profile};
use super::curve::Path;
use super::paint::{named, Paint, Rgb};
use super::{Cell, Pt, Scene};

pub struct CreatureSpec<'a> {
    pub id: &'a str,
    pub subject: &'a Subject,
    pub cell: Cell,
}

/// Local height of the construction (ground line), for cell sizing in solve.
pub fn units_tall() -> f32 {
    2.75
}

/// Local width of the construction (tail tip to nose), for cell sizing.
pub fn units_wide() -> f32 {
    3.95
}

#[derive(Clone, Copy, PartialEq)]
enum Ear {
    Pointed,
    Round,
    Floppy,
    LongUp,
}

struct Species {
    base: Rgb,
    ear: Ear,
    mane: bool,
    antlers: bool,
    stripes: f32, // 0 = none, else marking alpha
    bushy_tail: bool,
    tail_up: bool,
    short_tail: bool,
    heavy: f32,
}

fn species_for(noun: &str, colour_word: Option<&str>) -> Species {
    let n = noun.to_ascii_lowercase();
    let mut s = Species {
        base: Rgb::hex("#9a7a58"),
        ear: Ear::Pointed,
        mane: false,
        antlers: false,
        stripes: 0.0,
        bushy_tail: false,
        tail_up: false,
        short_tail: false,
        heavy: 1.0,
    };
    if n.contains("tiger") {
        s.base = Rgb::hex("#c47a3d");
        s.ear = Ear::Round;
        s.stripes = 0.80;
    } else if n.contains("lion") {
        s.base = Rgb::hex("#b07a3e");
        s.ear = Ear::Round;
        s.mane = true;
    } else if n.contains("cat") {
        s.base = Rgb::hex("#8d8578");
        s.stripes = 0.32;
    } else if n.contains("dog") {
        s.base = Rgb::hex("#8a5a38");
        s.ear = Ear::Floppy;
        s.tail_up = true;
    } else if n.contains("wolf") {
        s.base = Rgb::hex("#7a746c");
        s.bushy_tail = true;
    } else if n.contains("fox") {
        s.base = Rgb::hex("#c05f2e");
        s.bushy_tail = true;
    } else if n.contains("horse") {
        s.base = Rgb::hex("#6b4a30");
        s.mane = true;
        s.tail_up = false;
    } else if n.contains("deer") {
        s.base = Rgb::hex("#a87a52");
        s.antlers = true;
        s.heavy = 0.88;
    } else if n.contains("bear") {
        s.base = Rgb::hex("#5d4630");
        s.ear = Ear::Round;
        s.short_tail = true;
        s.heavy = 1.16;
    } else if n.contains("rabbit") {
        s.base = Rgb::hex("#b0a696");
        s.ear = Ear::LongUp;
        s.short_tail = true;
        s.heavy = 0.85;
    }
    if let Some(c) = colour_word.and_then(named) {
        s.base = c;
    }
    s
}

struct Critter {
    id: String,
    cell: Cell,
    sp: Species,
    sitting: bool,
}

impl Critter {
    fn px(&self, x: f32, y: f32) -> Pt {
        self.cell.at(x, y)
    }

    fn path(&self, pts: &[(f32, f32)], closed: bool, tension: f32) -> Path {
        let v: Vec<Pt> = pts.iter().map(|&(x, y)| self.px(x, y)).collect();
        Path::smooth(&v, closed, tension)
    }

    fn ribbon(&self, pts: &[(f32, f32)], w0: f32, w1: f32) -> Path {
        let v: Vec<Pt> = pts.iter().map(|&(x, y)| self.px(x, y)).collect();
        Path::smooth(&v, false, 1.0).tapered(w0 * self.cell.unit, w1 * self.cell.unit)
    }

    fn outline(&self, pts: &[(f32, f32)]) -> Path {
        let v: Vec<Pt> = pts.iter().map(|&(x, y)| self.px(x, y)).collect();
        Path::smooth(&v, true, 1.0)
    }

    fn add(&self, scene: &mut Scene, role: &str, path: Path, layer: i32, paint: Paint) {
        scene.add(&self.id, role, path, layer, paint);
    }

    fn build(&self, scene: &mut Scene) -> Vec<(String, String)> {
        let mut parts: Vec<(String, String)> = Vec::new();
        let base = self.sp.base;
        let dark = base.darken(0.45);
        let belly = base.lighten(0.30);
        let body_paint = Paint::gradient(base.lighten(0.08), base.darken(0.20), 100.0, self.cell.unit * 1.7)
            .ink(dark.darken(0.30), (self.cell.unit * 0.020).max(0.8))
            .shadow(0.20);
        let far_paint = Paint::flat(base.darken(0.30));

        let (hx, hy) = if self.sitting { (3.02f32, 0.58f32) } else { (3.22, 0.67) };

        // Far legs and tail first: they are behind the body.
        self.leg(scene, true, far_paint);
        self.tail(scene, body_paint);

        // Body: one contour from withers over the back and croup, under the
        // belly to the brisket. The spine is authored once; species heavy
        // factor deepens the belly.
        let body_pts: &[(f32, f32)] = if self.sitting {
            &[
                (2.62, 0.62), (2.20, 0.58), (1.60, 0.66), (1.05, 0.82), (0.55, 1.05),
                (0.30, 1.45), (0.42, 2.05), (0.85, 2.35), (1.50, 2.42), (2.10, 2.30),
                (2.50, 1.90), (2.68, 1.30), (2.66, 0.90),
            ]
        } else {
            let b = 1.34 * self.sp.heavy;
            &[
                (2.70, 0.56), (2.15, 0.47), (1.45, 0.49), (0.85, 0.52), (0.45, 0.63),
                (0.24, 0.86), (0.32, 1.12), (0.70, b - 0.04), (1.45, b + 0.02),
                (2.20, b - 0.02), (2.62, 1.22), (2.80, 0.95), (2.78, 0.70),
            ]
        };
        self.add(scene, "creature.body", self.outline(body_pts), 100, body_paint);
        parts.push(("creature.body".into(), "creature.quadruped/1".into()));

        if !self.sitting {
            // Pale belly patch inside the body contour.
            let patch = self.path(
                &[
                    (0.60, 1.16), (1.20, 1.28), (2.20, 1.24), (2.52, 1.10),
                    (2.20, 1.00), (1.20, 1.02), (0.72, 1.06),
                ],
                true,
                1.0,
            );
            self.add(scene, "creature.belly", patch, 101, Paint::flat(belly).alpha(0.85));
        }

        // Markings laid over the flank, following the back line. Endpoints are
        // inside the body contour by construction.
        if self.sp.stripes > 0.0 {
            let paint = Paint::flat(dark).alpha(self.sp.stripes);
            let xs: &[f32] = if self.sitting {
                &[1.10, 1.40, 1.70, 2.00]
            } else {
                &[0.75, 1.05, 1.35, 1.70, 2.00, 2.30]
            };
            for &x in xs {
                let (y0, y1) = if self.sitting { (0.80, 1.06) } else { (0.52, 1.10) };
                let stripe = self.ribbon(&[(x, y0), (x + 0.06, (y0 + y1) * 0.5), (x + 0.10, y1)], 0.115, 0.050);
                self.add(scene, "creature.marking", stripe, 102, paint);
            }
            parts.push(("creature.marking".into(), "creature.marking/1".into()));
        }

        // Neck, then mane behind the head where the species has one.
        let neck = self.path(
            &[
                (2.52, 0.52),
                (hx - 0.38, hy - 0.34),
                (hx - 0.04, hy + 0.36),
                (2.60, 1.30),
            ],
            true,
            1.0,
        );
        self.add(scene, "creature.neck", neck, 100, body_paint);

        if self.sp.mane {
            let mane = self.outline(&[
                (hx - 0.52, hy - 0.30), (hx - 0.30, hy - 0.58), (hx + 0.12, hy - 0.60),
                (hx + 0.38, hy - 0.34), (hx + 0.40, hy + 0.10), (hx + 0.16, hy + 0.42),
                (hx - 0.24, hy + 0.44), (hx - 0.50, hy + 0.16),
            ]);
            self.add(scene, "creature.mane", mane, 103, Paint::flat(dark.darken(0.15)));
            parts.push(("creature.mane".into(), "creature.quadruped/1".into()));
        }

        self.head(scene, hx, hy, body_paint, dark);
        self.leg(scene, false, body_paint);
        parts.push(("creature.leg".into(), "creature.quadruped/1".into()));
        parts.push(("creature.head".into(), "creature.quadruped/1".into()));

        scene.port(&format!("{}/head", self.id), self.px(hx, hy), 1.57, self.cell.unit);
        scene.port(&format!("{}/back", self.id), self.px(1.5, 0.5), 0.0, self.cell.unit);
        parts
    }

    fn head(&self, scene: &mut Scene, hx: f32, hy: f32, body_paint: Paint, dark: Rgb) {
        // Far ear behind the skull, near ear in front of it.
        self.ear(scene, hx - 0.20, hy - 0.30, 0.78, 101, dark);
        let skull = self.outline(&[
            (hx - 0.28, hy - 0.30), (hx + 0.05, hy - 0.36), (hx + 0.30, hy - 0.22),
            (hx + 0.44, hy + 0.02), (hx + 0.46, hy + 0.14), (hx + 0.34, hy + 0.28),
            (hx + 0.02, hy + 0.34), (hx - 0.26, hy + 0.20), (hx - 0.32, hy - 0.08),
        ]);
        self.add(scene, "creature.head", skull, 104, body_paint);
        self.ear(scene, hx + 0.10, hy - 0.32, 1.0, 105, self.sp.base);

        if self.sp.antlers {
            let paint = Paint::flat(Rgb::hex("#8a6f4d"));
            let main = self.ribbon(
                &[(hx - 0.04, hy - 0.30), (hx - 0.10, hy - 0.62), (hx - 0.06, hy - 0.92)],
                0.055, 0.020,
            );
            self.add(scene, "creature.antler", main, 106, paint);
            for (tx, ty) in [(hx - 0.09, hy - 0.55), (hx - 0.08, hy - 0.72)] {
                let tine = self.ribbon(&[(tx, ty), (tx + 0.16, ty - 0.10)], 0.035, 0.012);
                self.add(scene, "creature.antler", tine, 106, paint);
            }
        }

        // Eye: almond + iris, placed on the skull above the muzzle line.
        let ex = hx + 0.10;
        let ey = hy - 0.02;
        let eye = self.path(
            &[
                (ex - 0.085, ey + 0.010), (ex - 0.020, ey - 0.052),
                (ex + 0.055, ey - 0.040), (ex + 0.080, ey + 0.012),
                (ex + 0.020, ey + 0.048), (ex - 0.040, ey + 0.042),
            ],
            true,
            1.0,
        );
        self.add(scene, "creature.eye", eye, 106, Paint::flat(Rgb::hex("#f4eee8")));
        let iris = Path::ellipse(self.px(ex + 0.006, ey), self.cell.unit * 0.040, self.cell.unit * 0.050);
        self.add(scene, "creature.iris", iris, 107, Paint::flat(Rgb::hex("#6b3d16")));
        let glint = Path::ellipse(self.px(ex - 0.006, ey - 0.016), self.cell.unit * 0.011, self.cell.unit * 0.013);
        self.add(scene, "creature.glint", glint, 108, Paint::flat(Rgb::hex("#ffffff")).alpha(0.9));

        // Nose at the muzzle tip, mouth line under it.
        let nose = self.path(
            &[
                (hx + 0.40, hy + 0.05), (hx + 0.465, hy + 0.12),
                (hx + 0.42, hy + 0.20), (hx + 0.35, hy + 0.13),
            ],
            true,
            1.0,
        );
        self.add(scene, "creature.nose", nose, 106, Paint::flat(dark.darken(0.35)));
        let mouth = self.ribbon(&[(hx + 0.40, hy + 0.19), (hx + 0.30, hy + 0.27), (hx + 0.18, hy + 0.28)], 0.022, 0.016);
        self.add(scene, "creature.mouth", mouth, 106, Paint::flat(dark.darken(0.3)));
    }

    fn ear(&self, scene: &mut Scene, ex: f32, ey: f32, scale: f32, layer: i32, colour: Rgb) {
        let paint = Paint::flat(colour);
        match self.sp.ear {
            Ear::Pointed => {
                let pts = self.outline(&[
                    (ex - 0.11 * scale, ey + 0.10),
                    (ex - 0.02 * scale, ey - 0.24 * scale),
                    (ex + 0.10 * scale, ey + 0.06),
                ]);
                self.add(scene, "creature.ear", pts, layer, paint);
            }
            Ear::Round => {
                let outer = Path::ellipse(self.px(ex, ey - 0.02), self.cell.unit * 0.115 * scale, self.cell.unit * 0.120 * scale);
                self.add(scene, "creature.ear", outer, layer, paint);
                let inner = Path::ellipse(self.px(ex, ey - 0.02), self.cell.unit * 0.060 * scale, self.cell.unit * 0.065 * scale);
                self.add(scene, "creature.ear.inner", inner, layer + 1, Paint::flat(colour.lighten(0.25)));
            }
            Ear::Floppy => {
                let pts = self.ribbon(
                    &[(ex, ey - 0.02), (ex + 0.10, ey + 0.20), (ex + 0.05, ey + 0.42)],
                    0.20 * scale,
                    0.10 * scale,
                );
                self.add(scene, "creature.ear", pts, layer, paint);
            }
            Ear::LongUp => {
                let spine = [(ex, ey + 0.06), (ex + 0.03, ey - 0.30 * scale), (ex + 0.05, ey - 0.58 * scale)];
                let pts = limb_outline(&spine, &[0.085 * scale, 0.075 * scale, 0.030 * scale]);
                self.add(scene, "creature.ear", self.outline(&pts), layer, paint);
            }
        }
    }

    fn tail(&self, scene: &mut Scene, paint: Paint) {
        let (spine, knots): (&[(f32, f32)], &[(f32, f32)]) = if self.sitting {
            (&[(0.38, 1.55), (0.16, 2.05), (0.38, 2.48), (0.85, 2.58)], profile::TAIL)
        } else if self.sp.short_tail {
            (&[(0.30, 0.88), (0.16, 1.02)], profile::TAIL)
        } else if self.sp.tail_up {
            (&[(0.30, 0.85), (0.08, 0.78), (0.02, 0.52)], profile::TAIL)
        } else if self.sp.bushy_tail {
            (&[(0.30, 0.85), (0.04, 1.05), (-0.10, 1.48), (-0.04, 1.90), (0.10, 2.18)], profile::TAIL_BUSHY)
        } else {
            (&[(0.30, 0.85), (0.04, 1.08), (-0.06, 1.50), (0.02, 1.92), (0.12, 2.20)], profile::TAIL)
        };
        let pts = super::anatomy::profiled_limb(spine, knots);
        self.add(scene, "creature.tail", self.outline(&pts), 99, paint);
        scene.port(&format!("{}/tail", self.id), self.px(0.30, 0.85), 0.0, self.cell.unit);
    }

    fn leg(&self, scene: &mut Scene, far: bool, paint: Paint) {
        let layer = if far { 97 } else { 103 };
        let dx = if far { -0.15 } else { 0.0 };
        let hoof_paint = Paint::flat(self.sp.base.darken(0.55));

        if self.sitting {
            if !far {
                // Front legs vertical from the chest; hind paws folded forward
                // at the base of the haunch. Both still count as legs.
                let front = [(2.42, 1.80), (2.44, 2.15), (2.45, 2.45), (2.46, 2.60)];
                let widths = super::anatomy::sample_profile(profile::FRONT_LEG, front.len());
                let pts = limb_outline(&front, &widths);
                self.add(scene, "creature.leg", self.outline(&pts), layer, paint);
                let paw = self.outline(&[
                    (0.72, 2.52), (1.18, 2.52), (1.24, 2.62), (0.78, 2.62),
                ]);
                self.add(scene, "creature.leg", paw, layer, paint);
            } else {
                let front = [(2.28, 1.80), (2.30, 2.15), (2.31, 2.45), (2.32, 2.60)];
                let widths = super::anatomy::sample_profile(profile::FRONT_LEG, front.len());
                let pts = limb_outline(&front, &widths);
                self.add(scene, "creature.leg", self.outline(&pts), layer, paint);
                let paw = self.outline(&[
                    (0.60, 2.52), (1.02, 2.52), (1.06, 2.62), (0.66, 2.62),
                ]);
                self.add(scene, "creature.leg", paw, layer, paint);
            }
            return;
        }

        // Front leg: shoulder → knee → fetlock → hoof.
        let front = [
            (2.60 + dx, 1.05), (2.64 + dx, 1.55), (2.62 + dx, 2.05),
            (2.64 + dx, 2.42), (2.65 + dx, 2.58),
        ];
        let widths = super::anatomy::sample_profile(profile::FRONT_LEG, front.len());
        let pts = limb_outline(&front, &widths);
        self.add(scene, "creature.leg", self.outline(&pts), layer, paint);

        // Hind leg: hip → stifle (forward) → hock (back) → fetlock → hoof.
        // The thigh carries most of the width; the cannon below the hock is fine.
        let hind = [
            (0.66 + dx, 0.95), (0.82 + dx, 1.42), (0.52 + dx, 1.85),
            (0.58 + dx, 2.30), (0.60 + dx, 2.58),
        ];
        let hind_widths = [0.205, 0.165, 0.090, 0.075, 0.085];
        let pts = limb_outline(&hind, &hind_widths);
        self.add(scene, "creature.leg", self.outline(&pts), layer, paint);

        for foot_x in [2.65 + dx, 0.60 + dx] {
            let hoof = self.outline(&[
                (foot_x - 0.095, 2.62), (foot_x + 0.115, 2.62),
                (foot_x + 0.100, 2.48), (foot_x - 0.080, 2.48),
            ]);
            self.add(scene, "creature.hoof", hoof, layer + 1, hoof_paint);
        }
    }
}

/// Build one quadruped into the scene. Returns (role, provenance) pairs.
pub fn build(scene: &mut Scene, spec: CreatureSpec) -> Vec<(String, String)> {
    let sitting = spec
        .subject
        .attr(AttrKey::Pose)
        .map(|a| a.value.to_ascii_lowercase().contains("sitting"))
        .unwrap_or(false);
    let colour = spec.subject.attr(AttrKey::Color).map(|a| a.value.clone());
    let sp = species_for(&spec.subject.noun, colour.as_deref());
    let critter = Critter {
        id: spec.id.to_string(),
        cell: spec.cell,
        sp,
        sitting,
    };
    critter.build(scene)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn built(desc: &str) -> Scene {
        let intent = prompt::interpret(desc);
        let subject = intent.subject().cloned().unwrap();
        let mut scene = Scene::new(640, 480);
        let cell = Cell::new(Pt::new(80.0, 120.0), 60.0);
        build(
            &mut scene,
            CreatureSpec {
                id: &subject.id,
                subject: &subject,
                cell,
            },
        );
        scene
    }

    #[test]
    fn a_tiger_has_four_legs_a_head_forward_of_the_body_and_stripes() {
        let s = built("a large tiger standing in a field at dusk");
        assert_eq!(s.role_count("creature.leg"), 4, "legs: {:?}", s.group_roles("char-1"));
        assert_eq!(s.role_count("creature.head"), 1);
        assert!(s.role_count("creature.marking") >= 3);
        let head = s.role_bounds("creature.head").unwrap();
        let body = s.role_bounds("creature.body").unwrap();
        assert!(head.center().x > body.center().x, "head {head:?} body {body:?}");
        assert!(s.role_count("figure.arm.upper") == 0, "a tiger is not a biped");
    }

    #[test]
    fn a_sitting_cat_still_has_four_leg_structures() {
        let s = built("a cat sitting in a field");
        assert_eq!(s.role_count("creature.leg"), 4);
        assert!(s.role_bounds("creature.head").is_some());
    }

    #[test]
    fn feet_reach_the_ground_line() {
        let s = built("a dog standing in a field");
        let legs = s.role_bounds("creature.leg").unwrap();
        // Cell origin y=120, unit 60, ground local y=2.62 → 277 px.
        assert!(legs.y1 > 270.0 && legs.y1 < 285.0, "hooves at {legs:?}");
    }
}
