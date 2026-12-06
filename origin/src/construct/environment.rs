//! Environments: perspective structure, weather, and the non-figure abstractions.
//!
//! A rainy street is not a blue overlay. It is a horizon, two ranks of buildings
//! receding to a vanishing point, a road whose specular strips are the *reflected
//! silhouettes* of the lit windows, lamps that each publish a light position, and
//! rain whose density is a parameter the evaluator can measure. Remove `rain`
//! from the prompt and the streaks disappear while the street stays; remove
//! `night` and the palette changes. That is the test the description has to pass.
//!
//! Trees, vessels and buildings are here because they are *different*
//! representations of structure, not more templates: a tree is a rewriting system
//! over a spine with a seeded branching rule; a vessel is a revolved profile; a
//! building is a stacked mass with a repeated opening. None of them is a figure,
//! and none of them is drawn with a body plan.

use super::curve::{Path, Pt};
use super::paint::{named, Paint, Rgb};
use super::{Cell, Scene};

/// Deterministic stream for arrangement decisions. Seeded from the prompt, so a
/// description always produces the same city and a different one produces a
/// different city.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed | 1)
    }

    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as f32 / (1u64 << 53) as f32
    }

    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }

}

#[derive(Clone, Debug)]
pub struct Env {
    pub noun: String,
    pub night: bool,
    pub dusk: bool,
    pub rain: bool,
    pub leafy: bool,
    pub seed: u64,
}

impl Env {
    pub fn from_intent(intent: &crate::prompt::SemanticIntent) -> Env {
        let lighting: String = intent
            .scene
            .lighting
            .iter()
            .cloned()
            .collect::<Vec<_>>()
            .join(" ");
        let mood = intent.scene.mood.join(" ");
        let effects = intent.scene.effects.join(" ");
        let words = format!(
            "{} {} {} {} {}",
            intent.scene.environment.as_ref().map(|e| e.noun.clone()).unwrap_or_default(),
            lighting,
            mood,
            effects,
            intent.source
        )
        .to_ascii_lowercase();
        Env {
            noun: intent
                .scene
                .environment
                .as_ref()
                .map(|e| e.noun.clone())
                .unwrap_or_else(|| "street".into()),
            night: words.contains("night") || words.contains("dark"),
            dusk: words.contains("dusk") || words.contains("sunset") || words.contains("evening"),
            rain: words.contains("rain"),
            leafy: !words.contains("bare"),
            seed: seed_of(&intent.source),
        }
    }
}

fn seed_of(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x1000_0000_01b3);
    }
    h
}

/// Dispatch on what the environment *is*, not on a per-prompt rule.
pub fn build(scene: &mut Scene, env: &Env) -> Vec<(String, String)> {
    let noun = env.noun.to_ascii_lowercase();
    if noun.contains("street")
        || noun.contains("road")
        || noun.contains("city")
        || noun.contains("town")
        || noun.contains("alley")
        || noun.contains("sidewalk")
        || noun.contains("district")
    {
        street(scene, env)
    } else if noun.contains("forest") || noun.contains("tree") || noun.contains("grove") {
        forest(scene, env)
    } else if noun.contains("sky") || noun.contains("field") || noun.contains("meadow") {
        plain(scene, env)
    } else if noun.contains("room") || noun.contains("studio") || noun.contains("interior") {
        room(scene, env)
    } else {
        backdrop(scene, env)
    }
}

// --------------------------------------------------------------------- street ---

fn street(scene: &mut Scene, env: &Env) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    let (w, h) = (scene.w as f32, scene.h as f32);
    let horizon = h * 0.55;
    let vp = Pt::new(w * 0.50, horizon);
    let mut r = Rng::new(env.seed);

    let (sky_top, sky_low) = match (env.night, env.dusk) {
        (true, _) => (Rgb::hex("#080b1a"), Rgb::hex("#2b2438")),
        (false, true) => (Rgb::hex("#2a2440"), Rgb::hex("#9c5340")),
        _ => (Rgb::hex("#5c7fa8"), Rgb::hex("#cfd8de")),
    };
    scene.add(
        "scene/sky",
        "sky",
        Path::rect(0.0, 0.0, w, h),
        -100,
        Paint::gradient(sky_top, sky_low, 90.0, h),
    );
    parts.push(("sky".into(), "street.perspective/1".into()));

    // Distant skyline: blocks whose height and width come from the seed, drawn
    // back to front and darker as they recede.
    let mut x = -w * 0.04;
    let mut rank = 0;
    while x < w {
        let bw = r.range(w * 0.055, w * 0.14);
        let bh = r.range(h * 0.08, h * 0.30);
        let shade = Rgb::hex("#141827").mix(sky_low, 0.10 + rank as f32 * 0.0);
        let block = Path::rect(x, horizon - bh, bw, bh + 2.0);
        scene.add("scene/skyline", "skyline.block", block, -94, Paint::flat(shade));
        // Lit windows: a repeated opening, not a texture.
        let cols = ((bw / (w * 0.018)) as i32).clamp(2, 6);
        let rows = ((bh / (h * 0.030)) as i32).clamp(2, 8);
        for cx in 0..cols {
            for cy in 0..rows {
                if r.next() > 0.55 {
                    continue;
                }
                let ww = bw / (cols as f32 * 1.9);
                let wh = bh / (rows as f32 * 2.6);
                let wx = x + bw * 0.09 + cx as f32 * (bw * 0.82 / cols as f32);
                let wy = horizon - bh + bh * 0.05 + cy as f32 * (bh * 0.90 / rows as f32);
                let lit = if env.night {
                    Rgb::hex("#f2c87a")
                } else {
                    Rgb::hex("#cfd6e0")
                };
                scene.add(
                    "scene/skyline",
                    "skyline.window",
                    Path::rect(wx, wy, ww, wh),
                    -93,
                    Paint::flat(lit).alpha(if env.night { 0.85 } else { 0.30 }),
                );
            }
        }
        x += bw + r.range(2.0, w * 0.012);
        rank += 1;
    }
    parts.push(("skyline".into(), "street.perspective/1".into()));

    // The two near buildings, in perspective: their tops and bottoms converge on
    // the vanishing point, which is what makes the road read as receding.
    let wall_l = Path::poly(
        &[
            Pt::new(0.0, h * 0.02),
            Pt::new(w * 0.31, horizon - h * 0.10),
            Pt::new(w * 0.31, horizon + h * 0.10),
            Pt::new(0.0, h * 1.02),
        ],
        true,
    );
    let wall_r = Path::poly(
        &[
            Pt::new(w, h * 0.01),
            Pt::new(w * 0.69, horizon - h * 0.10),
            Pt::new(w * 0.69, horizon + h * 0.10),
            Pt::new(w, h * 1.02),
        ],
        true,
    );
    let wall_paint = Paint::gradient(Rgb::hex("#111420"), Rgb::hex("#221d2b"), 0.0, w * 0.35)
        .ink(Rgb::hex("#05070c"), 1.0);
    scene.add("scene/wall", "wall.left", wall_l.clone(), -90, wall_paint);
    scene.add("scene/wall", "wall.right", wall_r, -90, wall_paint);

    // Windows on the near walls, placed by bilinear interpolation on the wall
    // quads so they shrink toward the vanishing point with the wall itself.
    // (Previously the walls were blank triangles filling the frame edges.)
    {
        let wall_win = |tl: Pt, tr: Pt, bl: Pt, br: Pt, u: f32, v: f32| -> Pt {
            let top = tl.lerp(tr, u);
            let bot = bl.lerp(br, u);
            top.lerp(bot, v)
        };
        let walls: [(Pt, Pt, Pt, Pt); 2] = [
            (
                Pt::new(0.0, h * 0.02),
                Pt::new(w * 0.31, horizon - h * 0.10),
                Pt::new(0.0, h * 1.02),
                Pt::new(w * 0.31, horizon + h * 0.10),
            ),
            (
                Pt::new(w, h * 0.01),
                Pt::new(w * 0.69, horizon - h * 0.10),
                Pt::new(w, h * 1.02),
                Pt::new(w * 0.69, horizon + h * 0.10),
            ),
        ];
        let mut wr = Rng::new(env.seed ^ 0x51ab);
        for (tl, tr, bl, br) in walls {
            for ci in 0..3 {
                for ri in 0..3 {
                    if wr.next() > 0.62 {
                        continue;
                    }
                    let u0 = 0.12 + ci as f32 * 0.30;
                    let v0 = 0.16 + ri as f32 * 0.24;
                    let (du, dv) = (0.16f32, 0.11f32);
                    let quad = Path::poly(
                        &[
                            wall_win(tl, tr, bl, br, u0, v0),
                            wall_win(tl, tr, bl, br, u0 + du, v0),
                            wall_win(tl, tr, bl, br, u0 + du, v0 + dv),
                            wall_win(tl, tr, bl, br, u0, v0 + dv),
                        ],
                        true,
                    );
                    let lit = if env.night {
                        Rgb::hex("#f2c87a")
                    } else {
                        Rgb::hex("#cfd6e0")
                    };
                    scene.add(
                        "scene/wall",
                        "wall.window",
                        quad,
                        -89,
                        Paint::flat(lit).alpha(if env.night { 0.80 } else { 0.35 }),
                    );
                }
            }
        }
    }

    // Shop fronts on the near walls: vertical strips of colour that the wet road
    // will reflect.
    let mut lights: Vec<(Pt, Rgb)> = Vec::new();
    for side in 0..2 {
        let (x0, x1) = if side == 0 {
            (w * 0.02, w * 0.30)
        } else {
            (w * 0.70, w * 0.98)
        };
        for i in 0..4 {
            let t = i as f32 / 3.0;
            let cx = x0 + (x1 - x0) * t;
            let top = horizon - h * 0.055 + (1.0 - t) * (if side == 0 { 0.0 } else { 0.0 });
            let colour = match i % 3 {
                0 => Rgb::hex("#e8b060"),
                1 => Rgb::hex("#d24a6a"),
                _ => Rgb::hex("#5fa8c8"),
            };
            let sign = Path::rect(cx, top - h * 0.035, w * 0.045, h * 0.012);
            scene.add("scene/sign", "sign", sign, -88, Paint::flat(colour).alpha(0.9));
            lights.push((Pt::new(cx + w * 0.02, top), colour));
        }
    }

    // Road: a trapezoid from the horizon to the frame edge.
    let road = Path::poly(
        &[
            Pt::new(vp.x - w * 0.055, horizon),
            Pt::new(vp.x + w * 0.055, horizon),
            Pt::new(w * 1.04, h * 1.02),
            Pt::new(-w * 0.04, h * 1.02),
        ],
        true,
    );
    let asphalt = if env.night {
        Rgb::hex("#14151c")
    } else {
        Rgb::hex("#3a3b42")
    };
    scene.add(
        "scene/road",
        "road",
        road,
        -80,
        Paint::gradient(asphalt.lighten(0.10), asphalt.darken(0.30), 90.0, h * 0.6),
    );
    parts.push(("road".into(), "street.perspective/1".into()));

    // Reflections: each light source smears down the wet road as a soft vertical
    // gradient, not as a horizontal line of colour.
    for (at, colour) in &lights {
        // A wet reflection is a smeared glow on the road, not a beam: an
        // elongated radial wash reads as water, a trapezoid reads as a spotlight.
        let reflected = Path::ellipse(Pt::new(at.x, h * 0.80), w * 0.05, h * 0.22);
        scene.add(
            "scene/reflection",
            "reflection",
            reflected,
            -79,
            Paint::radial(*colour, asphalt, w * 0.05).alpha(0.30),
        );
    }

    // Lane markings, spaced by the same perspective as the road. Two lanes
    // offset from centre, converging on the vanishing point — a single centre
    // dash rendered as grey squares behind the figure's legs.
    for i in 0..6 {
        let t = i as f32 / 6.0;
        let y0 = horizon + (h - horizon) * t * t;
        let y1 = y0 + (h - horizon) * (0.035 + t * 0.05);
        let half = w * (0.004 + t * 0.012);
        let lane_off = w * (0.025 + t * 0.135);
        for side in [-1.0f32, 1.0] {
            let mark = Path::rect(vp.x + side * lane_off - half, y0, half * 2.0, (y1 - y0).max(2.0));
            scene.add(
                "scene/road",
                "road.mark",
                mark,
                -78,
                Paint::flat(Rgb::hex("#c9c2a8")).alpha(0.55),
            );
        }
    }

    // Street lamps. Each one publishes its position as a light for the shading
    // pass and draws a pool on the road beneath it.
    for (i, side) in [-1.0f32, 1.0].iter().enumerate() {
        let base = Pt::new(vp.x + side * w * if i == 0 { 0.30 } else { 0.34 }, h * 0.94);
        let top = Pt::new(base.x, base.y - h * 0.40);
        let pole = Path::poly(&[base, top], false).tapered(4.0, 2.0);
        scene.add(
            "scene/lamp",
            "lamp.pole",
            pole,
            -74,
            Paint::flat(Rgb::hex("#0c0d12")),
        );
        // A lamp is a point of light, not a disc: stacked shells with falling
        // opacity. One flat circle read as a paper cut-out. Radii are kept
        // small (0.055*h outer shell) — at 0.13*h the glow discs dominated
        // the frame edges in every street render.
        for (k, a) in [(1.0f32, 0.10f32), (0.58, 0.16), (0.26, 0.42)] {
            let glow = Path::ellipse(top, h * 0.055 * k, h * 0.055 * k);
            scene.add(
                "scene/lamp",
                "lamp.glow",
                glow,
                -72,
                Paint::flat(Rgb::hex("#ffe9b8")).alpha(a),
            );
        }
        scene.add(
            "scene/lamp",
            "lamp.bulb",
            Path::ellipse(top, h * 0.012, h * 0.012),
            -71,
            Paint::flat(Rgb::hex("#fff6d8")),
        );
        let pool = Path::ellipse(Pt::new(base.x, base.y + h * 0.01), w * 0.055, h * 0.028);
        scene.add(
            "scene/lamp",
            "lamp.pool",
            pool,
            -73,
            Paint::radial(Rgb::hex("#f2c87a"), asphalt, w * 0.055).alpha(0.42),
        );
        scene.port(&format!("scene/light.{i}"), top, 0.0, h * 0.075);
    }

    if env.rain {
        let parts_rain = rain(scene, env, &mut r);
        parts.extend(parts_rain);
    }
    parts
}

fn rain(scene: &mut Scene, env: &Env, r: &mut Rng) -> Vec<(String, String)> {
    let (w, h) = (scene.w as f32, scene.h as f32);
    let count = ((w * h) / 900.0) as i32;
    let tint = Rgb::hex("#b8cce0");
    for _ in 0..count {
        let x = r.range(-w * 0.2, w * 1.2);
        let y = r.range(-h * 0.2, h * 1.1);
        let len = r.range(h * 0.012, h * 0.045);
        let drift = 0.30;
        let streak = Path::poly(
            &[
                Pt::new(x, y),
                Pt::new(x + len * drift, y + len),
            ],
            false,
        )
        .tapered(r.range(0.7, 1.8), 0.4);
        scene.add(
            "scene/rain",
            "rain.streak",
            streak,
            if env.night { -65 } else { -66 },
            Paint::flat(tint).alpha(r.range(0.10, 0.34)),
        );
    }
    // Splashes: small rings where the streaks meet the road plane.
    for _ in 0..(count / 8) {
        let x = r.range(-w * 0.05, w * 1.05);
        let y = r.range(h * 0.58, h * 1.02);
        let ring = Path::ellipse(Pt::new(x, y), r.range(2.0, 5.0), r.range(0.8, 1.6));
        scene.add(
            "scene/rain",
            "rain.splash",
            ring,
            -64,
            Paint::flat(tint).alpha(0.22),
        );
    }
    vec![("rain".into(), "weather.rain/1".into())]
}

// ---------------------------------------------------------------- tree / plain ---

fn forest(scene: &mut Scene, env: &Env) -> Vec<(String, String)> {
    let (w, h) = (scene.w as f32, scene.h as f32);
    let mut r = Rng::new(env.seed);
    let ground = Rgb::hex("#1a2418");
    scene.add(
        "scene/sky",
        "sky",
        Path::rect(0.0, 0.0, w, h),
        -100,
        Paint::gradient(Rgb::hex("#33405c"), Rgb::hex("#8a9cae"), 90.0, h * 0.8),
    );
    scene.add(
        "scene/ground",
        "ground",
        Path::rect(0.0, h * 0.68, w, h * 0.34),
        -90,
        Paint::gradient(ground.lighten(0.08), ground.darken(0.35), 90.0, h * 0.3),
    );
    tree(scene, Cell::new(Pt::new(w * 0.5, h * 0.70), h * 0.42), env.leafy, env.seed, "subject");
    // A couple of smaller trees behind, so the subject is in a place and not on a
    // backdrop.
    for i in 0..2 {
        let cell = Cell::new(Pt::new(w * (0.14 + 0.72 * i as f32), h * 0.72), h * 0.22);
        let _ = r.next();
        tree(scene, cell, env.leafy, env.seed ^ (i as u64 + 1) * 977, "scene/tree");
    }
    vec![("forest".into(), "scenery.ground/1".into())]
}

fn plain(scene: &mut Scene, env: &Env) -> Vec<(String, String)> {
    let (w, h) = (scene.w as f32, scene.h as f32);
    let top = if env.night {
        Rgb::hex("#0b1024")
    } else {
        Rgb::hex("#5d7fa8")
    };
    scene.add(
        "scene/sky",
        "sky",
        Path::rect(0.0, 0.0, w, h),
        -100,
        Paint::gradient(top, Rgb::hex("#cfd8de"), 90.0, h * 0.75),
    );
    scene.add(
        "scene/ground",
        "ground",
        Path::rect(0.0, h * 0.62, w, h * 0.4),
        -90,
        Paint::gradient(Rgb::hex("#7d8f52"), Rgb::hex("#3f5029"), 90.0, h * 0.4),
    );
    vec![("plain".into(), "scenery.ground/1".into())]
}

fn room(scene: &mut Scene, _env: &Env) -> Vec<(String, String)> {
    let (w, h) = (scene.w as f32, scene.h as f32);
    let paper = Rgb::hex("#2b2a33");
    scene.add(
        "scene/wall",
        "wall",
        Path::rect(0.0, 0.0, w, h),
        -100,
        Paint::gradient(paper.lighten(0.08), paper.darken(0.25), 90.0, h),
    );
    scene.add(
        "scene/floor",
        "floor",
        Path::rect(0.0, h * 0.70, w, h * 0.32),
        -95,
        Paint::gradient(Rgb::hex("#4a3a2e"), Rgb::hex("#241a14"), 90.0, h * 0.3),
    );
    vec![("room".into(), "scenery.room/1".into())]
}

fn backdrop(scene: &mut Scene, env: &Env) -> Vec<(String, String)> {
    let (w, h) = (scene.w as f32, scene.h as f32);
    scene.add(
        "scene/backdrop",
        "backdrop",
        Path::rect(0.0, 0.0, w, h),
        -100,
        Paint::gradient(Rgb::hex("#1a1a22"), Rgb::hex("#3a3a48"), 90.0, h),
    );
    scene.notes.push(format!(
        "environment '{}' has no perspective abstraction; the frame uses a backdrop",
        env.noun
    ));
    vec![("backdrop".into(), "scenery.backdrop/1".into())]
}

/// A tree is a rewriting system: a spine is replaced by two shorter, thinner
/// spines, recursively, with the split angle and length ratio seeded. The crown
/// is a density of leaves at the tips, not a green blob.
pub fn tree(scene: &mut Scene, cell: Cell, leafy: bool, seed: u64, group: &str) -> Vec<(String, String)> {
    let mut r = Rng::new(seed);
    let bark = Rgb::hex("#3a2a22");
    let mut parts = Vec::new();
    let root = cell.at(0.0, 0.0);
    let up = -std::f32::consts::FRAC_PI_2;
    branch(scene, group, root, up, cell.unit * 0.36, cell.unit * 0.085, 0, &mut r, bark, leafy, &mut parts);
    parts
}

#[allow(clippy::too_many_arguments)]
fn branch(
    scene: &mut Scene,
    group: &str,
    from: Pt,
    angle: f32,
    len: f32,
    width: f32,
    depth: u32,
    r: &mut Rng,
    bark: Rgb,
    leafy: bool,
    parts: &mut Vec<(String, String)>,
) {
    let bend = r.range(-0.22, 0.22);
    let to = from.add(Pt::polar(len, angle));
    let mid = from.add(Pt::polar(len * 0.5, angle + bend * 0.5));
    let spine = Path::smooth(&[from, mid, to], false, 1.0);
    let colour = bark.lighten(0.04 * depth as f32);
    scene.add(
        group,
        "tree.branch",
        spine.tapered(width, width * 0.62),
        60 + depth as i32,
        Paint::gradient(colour.lighten(0.10), colour.darken(0.30), angle.to_degrees() + 90.0, width * 3.0)
            .ink(colour.darken(0.5), 0.7),
    );
    if depth >= 3 {
        parts.push(("tree.branch".into(), "tree.rewrite/1".into()));
    }
    if depth < 4 {
        let fan = if depth == 0 { 0.55 } else { 0.62 };
        for side in [-1.0f32, 1.0] {
            let a = angle + side * r.range(fan * 0.6, fan * 1.25);
            branch(
                scene,
                group,
                to,
                a,
                len * r.range(0.58, 0.74),
                width * 0.60,
                depth + 1,
                r,
                bark,
                leafy,
                parts,
            );
        }
    } else if leafy {
        // Foliage: many small leaves at the tips, density seeded. Removing
        // "leafy" from the description leaves the same branches bare.
        let n = 11;
        for i in 0..n {
            let t = i as f32 / (n - 1) as f32;
            let a = angle + (t - 0.5) * 2.2;
            let p = to.add(Pt::polar(len * r.range(0.2, 0.9), a));
            let leaf = Path::ellipse(p, width * r.range(2.6, 4.6), width * r.range(1.6, 2.6));
            let g = Rgb::hex("#4f7a3a").mix(Rgb::hex("#7fa352"), r.next());
            scene.add(
                group,
                "tree.leaf",
                leaf,
                66,
                Paint::flat(g).alpha(0.92),
            );
        }
        parts.push(("tree.leaf".into(), "tree.rewrite/1".into()));
    }
}

// ------------------------------------------------------------------ props ---

/// A vessel is a revolved profile: one silhouette, mirrored about the axis.
pub fn vessel(scene: &mut Scene, group: &str, cell: Cell, profile: &[(f32, f32)], colour: Rgb) {
    let mut right: Vec<Pt> = Vec::new();
    let mut left: Vec<Pt> = Vec::new();
    for (x, y) in profile {
        right.push(cell.at(*x, *y));
        left.push(cell.at(-*x, *y));
    }
    let rim = profile.first().copied().unwrap_or((0.0, 0.0));
    let base = profile.last().copied().unwrap_or((0.0, 1.0));
    right.push(cell.at(rim.0, rim.1));
    left.reverse();
    left.push(cell.at(-base.0, base.1));
    let mut pts = right;
    pts.extend(left.into_iter().skip(1));
    let body = Path::smooth(&pts, true, 1.0);
    scene.add(
        group,
        "prop.vessel",
        body,
        40,
        Paint::gradient(colour.lighten(0.18), colour.darken(0.40), 200.0, cell.unit)
            .ink(colour.darken(0.55), 1.2)
            .shadow(0.3),
    );
    // The opening: an ellipse the same colour family, so the vessel reads as
    // hollow rather than as a filled outline.
    let opening = Path::ellipse(cell.at(0.0, rim.1), rim.0 * cell.unit, cell.unit * 0.06);
    scene.add(
        group,
        "prop.opening",
        opening,
        41,
        Paint::radial(colour.darken(0.55), colour.darken(0.20), cell.unit * 0.2),
    );
}

/// A building mass: a stack with a repeated opening and a lit face.
pub fn massing(
    scene: &mut Scene,
    group: &str,
    base: Pt,
    w: f32,
    h: f32,
    colour: Rgb,
    windows: bool,
    seed: u64,
) -> Vec<(String, String)> {
    let mut parts = Vec::new();
    let body = Path::rect(base.x - w * 0.5, base.y - h, w, h);
    scene.add(
        group,
        "prop.mass",
        body,
        40,
        Paint::gradient(colour.lighten(0.10), colour.darken(0.35), 0.0, w)
            .ink(colour.darken(0.55), 1.1),
    );
    if windows {
        let cols = ((w / 26.0) as i32).clamp(2, 8);
        let rows = ((h / 38.0) as i32).clamp(2, 12);
        for cx in 0..cols {
            for cy in 0..rows {
                let ww = w / (cols as f32 * 2.2);
                let wh = h / (rows as f32 * 2.6);
                let wx = base.x - w * 0.5 + w * 0.12 + cx as f32 * (w * 0.76 / cols as f32);
                let wy = base.y - h + h * 0.06 + cy as f32 * (h * 0.88 / rows as f32);
                let lit = Rgb::hex("#f0cc86");
                let on = (seed.wrapping_mul(cx as u64 + 1) ^ (cy as u64 * 2654435761)) % 3 != 0;
                scene.add(
                    group,
                    "prop.window",
                    Path::rect(wx, wy, ww, wh),
                    41,
                    Paint::flat(if on { lit } else { colour.darken(0.5) }).alpha(0.9),
                );
            }
        }
        parts.push(("windows".into(), "massing.openings/1".into()));
    }
    parts.push(("mass".into(), "massing.block/1".into()));
    parts
}

/// A table, desk or shelf: a slab on two legs. Furniture is a stacked mass with
/// a horizontal top plane, which is why it reuses the massing idea instead of a
/// new template.
pub fn slab(scene: &mut Scene, group: &str, base: Pt, w: f32, h: f32, colour: Rgb) {
    let top = Path::rect(base.x - w * 0.5, base.y - h, w, h * 0.18);
    scene.add(
        group,
        "prop.slab",
        top,
        38,
        Paint::gradient(colour.lighten(0.12), colour.darken(0.20), 0.0, w)
            .ink(colour.darken(0.50), 1.0),
    );
    for side in [-1.0f32, 1.0] {
        let leg = Path::rect(
            base.x + side * w * 0.40 - w * 0.03,
            base.y - h * 0.82,
            w * 0.06,
            h * 0.82,
        );
        scene.add(
            group,
            "prop.slab.leg",
            leg,
            37,
            Paint::flat(colour.darken(0.28)),
        );
    }
}

/// The fallback for a prop the engine has no abstraction for. It draws nothing
/// and says so; inventing a shape would be the failure this engine exists to
/// avoid.
pub fn unsupported(scene: &mut Scene, noun: &str) {
    scene.notes.push(format!(
        "'{noun}' has no construction abstraction yet; it is reported, not drawn"
    ));
}

/// A colour for a prop, from its attributes or by material family.
pub fn prop_colour(noun: &str, word: Option<&str>) -> Rgb {
    if let Some(c) = word.and_then(named) {
        return c;
    }
    let n = noun.to_ascii_lowercase();
    if n.contains("mug") || n.contains("cup") {
        Rgb::hex("#d8d2c4")
    } else if n.contains("vase") || n.contains("pot") {
        Rgb::hex("#9c6b4a")
    } else if n.contains("tower") || n.contains("building") || n.contains("house") {
        Rgb::hex("#5a5f6e")
    } else {
        Rgb::hex("#8a8f98")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prompt;

    fn env_for(desc: &str) -> Env {
        Env::from_intent(&prompt::interpret(desc))
    }

    #[test]
    fn night_is_read_from_the_lighting_not_guessed() {
        assert!(env_for("a rainy city street at night").night);
        assert!(!env_for("a sunny meadow").night);
    }

    #[test]
    fn rain_only_appears_when_the_description_says_rain() {
        let mut a = Scene::new(320, 240);
        build(&mut a, &env_for("a city street at night"));
        let mut b = Scene::new(320, 240);
        build(&mut b, &env_for("a rainy city street at night"));
        assert_eq!(a.role_count("rain.streak"), 0);
        assert!(b.role_count("rain.streak") > 40, "{}", b.role_count("rain.streak"));
    }

    #[test]
    fn a_bare_tree_has_no_leaves() {
        let mut leafy = Scene::new(320, 240);
        tree(&mut leafy, Cell::new(Pt::new(160.0, 200.0), 100.0), true, 7, "t");
        let mut bare = Scene::new(320, 240);
        tree(&mut bare, Cell::new(Pt::new(160.0, 200.0), 100.0), false, 7, "t");
        assert!(leafy.role_count("tree.leaf") > 0);
        assert_eq!(bare.role_count("tree.leaf"), 0);
        assert!(bare.role_count("tree.branch") > 5);
    }

    #[test]
    fn the_street_recedes_to_one_vanishing_point() {
        let mut s = Scene::new(640, 480);
        build(&mut s, &env_for("a city street at night"));
        let road = s.role_bounds("road").unwrap();
        assert!(road.y0 > 100.0 && road.y0 < 320.0, "road starts at {road:?}");
        assert!(s.role_count("road.mark") >= 4);
    }

    #[test]
    fn an_unknown_environment_is_reported_not_drawn_as_a_blob() {
        let mut s = Scene::new(64, 64);
        let env = Env {
            noun: "hyperloop station".into(),
            night: false,
            dusk: false,
            rain: false,
            leafy: true,
            seed: 3,
        };
        let before = s.surfaces.len();
        build(&mut s, &env);
        assert_eq!(s.surfaces.len(), before + 1, "only the backdrop is drawn");
        assert!(s.notes.iter().any(|n| n.contains("backdrop")));
    }
}
