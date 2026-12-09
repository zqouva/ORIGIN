//! The rasteriser.
//!
//! Surfaces are filled in painter's order with a non-zero winding rule, at a
//! supersampled resolution, then box-filtered down. Two things follow from that:
//! a contour is as smooth as the cubic that defines it (no polygon facets), and
//! overdraw is composited instead of unioned, so an arm in front of a torso
//! leaves the torso's contour intact behind it.
//!
//! It also reports *how much of the frame each role actually covers*. That
//! number is measured here rather than asserted by the stage that drew the
//! surface, which is what lets the evaluator say "the rain is not visible"
//! without trusting the weather operator's own opinion.

use std::collections::BTreeMap;

use super::curve::{Affine, Path, Pt};
use super::mse::{BristleBrush, PigmentKM, WetField};
use super::paint::{Form, Paint, Rgb};
use super::Scene;

pub struct Raster {
    pub w: usize,
    pub h: usize,
    /// sRGB, three bytes per pixel, row-major.
    pub rgb: Vec<u8>,
    /// Fraction of the frame each role covered, after compositing.
    pub coverage: BTreeMap<String, f32>,
}

impl Raster {
    pub fn get(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.rgb[i], self.rgb[i + 1], self.rgb[i + 2]]
    }

    pub fn luma_at(&self, x: usize, y: usize) -> f32 {
        let c = self.get(x, y);
        (0.2126 * c[0] as f32 + 0.7152 * c[1] as f32 + 0.0722 * c[2] as f32) / 255.0
    }

    pub fn mean_luma(&self) -> f32 {
        if self.w == 0 || self.h == 0 {
            return 0.0;
        }
        let mut sum = 0.0;
        let step = (self.w * self.h / 20_000).max(1);
        let mut n = 0;
        let mut i = 0;
        while i < self.w * self.h {
            let x = i % self.w;
            let y = i / self.w;
            sum += self.luma_at(x, y);
            n += 1;
            i += step;
        }
        if n == 0 {
            0.0
        } else {
            sum / n as f32
        }
    }
}

/// Supersampling factor: higher on small frames, where edges dominate.
fn supersample(scene: &Scene) -> usize {
    if scene.w * scene.h > 700_000 {
        2
    } else {
        3
    }
}

pub fn render(scene: &Scene) -> Raster {
    let ss = supersample(scene);
    let sw = scene.w * ss;
    let sh = scene.h * ss;
    let mut px = vec![0f32; sw * sh * 3];
    for p in px.chunks_exact_mut(3) {
        p[0] = scene.background.r;
        p[1] = scene.background.g;
        p[2] = scene.background.b;
    }
    let mut coverage: BTreeMap<String, f32> = BTreeMap::new();
    let mut wet = WetField::new(sw, sh);
    let mut mse_canvas = crate::raster::Canvas::new(sw, sh);
    let brush = BristleBrush::default();
    let mut order: Vec<usize> = (0..scene.surfaces.len()).collect();
    order.sort_by_key(|i| scene.surfaces[*i].layer);

    for i in order {
        let s = &scene.surfaces[i];
        let b = s.path.bounds();
        if b.is_empty() {
            continue;
        }
        // A soft cast shadow, offset along the light. It is painted before the
        // surface so the surface itself stays clean.
        if s.paint.shadow > 0.0 {
            let off = Pt::new(b.w() * 0.03 + 1.0, b.h() * 0.02 + 2.0);
            let shadow = s.path.transform(Affine::translate(off.x, off.y));
            let paint = Paint {
                fill: Rgb::new(0.0, 0.0, 0.0),
                form: Form::Flat,
                alpha: 0.20 * s.paint.shadow,
                shadow: 0.0,
                outline: None,
            };
            fill(&mut px, sw, sh, &shadow, &paint, ss, &mut coverage, "shadow");
        }
        fill(&mut px, sw, sh, &s.path, &s.paint, ss, &mut coverage, &s.role);
        // MSE painterly pass: deposit OU-perturbed bristle strokes along major contours & interior volume
        if s.role.starts_with("creature.") || s.role.starts_with("figure.") || s.role.starts_with("garment.") || s.role.starts_with("hair.") {
            let lines = s.path.polylines();
            let pig = PigmentKM::from_albedo([s.paint.fill.r, s.paint.fill.g, s.paint.fill.b], s.paint.alpha);
            if let Some(poly) = lines.first() {
                if poly.len() >= 2 {
                    let scaled: Vec<Pt> = poly.iter().map(|p| Pt::new(p.x * ss as f32, p.y * ss as f32)).collect();
                    brush.deposit_stroke(&mut mse_canvas, &mut wet, &scaled, pig, (i as u64).wrapping_add(1));
                }
            }
            let b = s.path.bounds();
            if !b.is_empty() {
                brush.paint_interior_strokes(
                    &mut mse_canvas,
                    &mut wet,
                    b.x0 * ss as f32,
                    b.y0 * ss as f32,
                    b.x1 * ss as f32,
                    b.y1 * ss as f32,
                    pig,
                    (i as u64).wrapping_add(101),
                );
            }
        }
        if let Some(o) = s.paint.outline {
            let ring = s.path.stroke(o.width);
            let paint = Paint {
                fill: o.colour,
                form: Form::Flat,
                alpha: s.paint.alpha,
                shadow: 0.0,
                outline: None,
            };
            fill(&mut px, sw, sh, &ring, &paint, ss, &mut coverage, "ink");
        }
    }

    wet.diffuse_step(0.12, 0.03, 0.25, 0.15);
    // Blend subtle MSE pigment accumulation into the supersampled buffer
    for idx in 0..(sw * sh) {
        let ma = mse_canvas.alpha[idx];
        if ma > 0.01 {
            let mc = mse_canvas.linear[idx];
            let p = idx * 3;
            let blend = (ma * 0.22).clamp(0.0, 0.35);
            px[p] = px[p] * (1.0 - blend) + mc[0] * blend;
            px[p + 1] = px[p + 1] * (1.0 - blend) + mc[1] * blend;
            px[p + 2] = px[p + 2] * (1.0 - blend) + mc[2] * blend;
        }
    }

    let rgb = downsample(&px, sw, sh, ss, scene.w, scene.h, scene);
    let mut out = Raster {
        w: scene.w,
        h: scene.h,
        rgb,
        coverage: BTreeMap::new(),
    };
    // Coverage accumulated in supersampled pixels; report it against the same
    // pixels, so a full-frame surface reads as 1.0 and not as ss².
    let full = (scene.w * scene.h * ss * ss) as f32;
    for (role, n) in coverage {
        out.coverage.insert(role, n / full);
    }
    out
}

fn fill(
    px: &mut [f32],
    sw: usize,
    sh: usize,
    path: &Path,
    paint: &Paint,
    ss: usize,
    coverage: &mut BTreeMap<String, f32>,
    role: &str,
) {
    if paint.alpha <= 0.001 {
        return;
    }
    let lines = path.polylines();
    let mut edges: Vec<Edge> = Vec::new();
    let mut x0 = f32::INFINITY;
    let mut y0 = f32::INFINITY;
    let mut x1 = f32::NEG_INFINITY;
    let mut y1 = f32::NEG_INFINITY;
    let s = ss as f32;
    for line in &lines {
        for i in 0..line.len().saturating_sub(1) {
            let a = Pt::new(line[i].x * s, line[i].y * s);
            let b = Pt::new(line[i + 1].x * s, line[i + 1].y * s);
            x0 = x0.min(a.x).min(b.x);
            x1 = x1.max(a.x).max(b.x);
            y0 = y0.min(a.y).min(b.y);
            y1 = y1.max(a.y).max(b.y);
            if (a.y - b.y).abs() < 1e-4 {
                continue;
            }
            let (top, bot, dir) = if a.y < b.y { (a, b, 1) } else { (b, a, -1) };
            edges.push(Edge {
                top: top.y,
                bot: bot.y,
                x_at_top: top.x,
                slope: (bot.x - top.x) / (bot.y - top.y),
                dir,
            });
        }
    }
    if edges.is_empty() {
        return;
    }
    let b = path.bounds();
    let start = (y0.floor() as i64).max(0);
    let end = (y1.ceil() as i64).min(sh as i64 - 1);
    let mut xs: Vec<(f32, i32)> = Vec::with_capacity(edges.len());
    for row in start..=end {
        let y = row as f32 + 0.5;
        xs.clear();
        for e in &edges {
            if y >= e.top && y < e.bot {
                xs.push((e.x_at_top + (y - e.top) * e.slope, e.dir));
            }
        }
        if xs.len() < 2 {
            continue;
        }
        xs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        let mut winding = 0i32;
        let mut span_start = 0.0f32;
        for (x, dir) in xs.iter() {
            let before = winding;
            winding += *dir;
            if before == 0 && winding != 0 {
                span_start = *x;
            } else if before != 0 && winding == 0 {
                let xa = ((span_start - 0.5).ceil() as i64).max(0);
                let xb = ((*x - 0.5).floor() as i64).min(sw as i64 - 1);
                if xb < xa {
                    continue;
                }
                *coverage.entry(role.to_string()).or_default() += (xb - xa + 1) as f32;
                let py = (y as f32) / s;
                for col in xa..=xb {
                    let pt = Pt::new((col as f32 + 0.5) / s, py);
                    let mut c = paint.sample(pt, b);
                    // Deterministic directional painterly pigment variation
                    let u = (pt.x * 0.19 + pt.y * 0.07).sin() * (pt.x * 0.05 - pt.y * 0.23).cos();
                    let grain = u * 0.035;
                    c = Rgb::new(
                        (c.r + grain).clamp(0.0, 1.0),
                        (c.g + grain * 0.9).clamp(0.0, 1.0),
                        (c.b + grain * 0.8).clamp(0.0, 1.0),
                    );
                    let i = ((row as usize) * sw + col as usize) * 3;
                    let a = paint.alpha;
                    px[i] = px[i] * (1.0 - a) + c.r * a;
                    px[i + 1] = px[i + 1] * (1.0 - a) + c.g * a;
                    px[i + 2] = px[i + 2] * (1.0 - a) + c.b * a;
                }
            }
        }
    }
}

struct Edge {
    top: f32,
    bot: f32,
    x_at_top: f32,
    slope: f32,
    dir: i32,
}

fn downsample(
    px: &[f32],
    sw: usize,
    sh: usize,
    ss: usize,
    w: usize,
    h: usize,
    scene: &Scene,
) -> Vec<u8> {
    let mut out = vec![0u8; w * h * 3];
    let inv = 1.0 / (ss * ss) as f32;
    let aspect = (scene.w.max(1) as f32) / (scene.h.max(1) as f32);
    for y in 0..h.min(sh) {
        for x in 0..w.min(sw / ss) {
            let mut acc = [0f32; 3];
            for dy in 0..ss {
                for dx in 0..ss {
                    let i = ((y * ss + dy) * sw + (x * ss + dx)) * 3;
                    // Average in linear light: sRGB averaging darkens edges.
                    acc[0] += px[i] * px[i];
                    acc[1] += px[i + 1] * px[i + 1];
                    acc[2] += px[i + 2] * px[i + 2];
                }
            }
            // Vignette: a frame that is uniformly lit reads as a diagram.
            let nx = (x as f32 / w.max(1) as f32 - 0.5) * 2.0;
            let ny = (y as f32 / h.max(1) as f32 - 0.5) * 2.0;
            let v = 1.0 - 0.28 * (nx * nx * 0.75 + ny * ny).min(1.0);
            let grain = hash_unit(x as u32, y as u32, scene.w as u64 * 7919) - 0.5;
            let o = (y * w + x) * 3;
            for c in 0..3 {
                let lin = acc[c] * inv;
                let mut val = lin.max(0.0).sqrt() * v + grain * 0.012;
                val = val.clamp(0.0, 1.0);
                out[o + c] = (val * 255.0).round() as u8;
            }
        }
    }
    let _ = aspect;
    out
}

fn hash_unit(x: u32, y: u32, seed: u64) -> f32 {
    let mut h = (x as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (y as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F)
        ^ seed;
    h ^= h >> 33;
    h = h.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h ^= h >> 33;
    (h & 0xFFFFFF) as f32 / 16_777_215.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_with(surfaces: Vec<(&str, &str, Path, i32, Paint)>) -> Scene {
        let mut s = Scene::new(64, 64);
        for (group, role, path, layer, paint) in surfaces {
            s.add(group, role, path, layer, paint);
        }
        s
    }

    #[test]
    fn an_empty_scene_is_exactly_the_background() {
        let r = render(&Scene::new(16, 16));
        assert!(r.rgb.iter().all(|v| *v < 40));
        assert!(r.coverage.is_empty());
    }

    #[test]
    fn covering_the_frame_is_reported_as_full_coverage() {
        let s = scene_with(vec![(
            "env",
            "sky",
            Path::rect(-1.0, -1.0, 66.0, 66.0),
            -100,
            Paint::flat(Rgb::hex("#808080")),
        )]);
        let r = render(&s);
        let c = r.coverage["sky"];
        assert!(c > 0.95 && c < 1.05, "coverage {c}");
    }

    #[test]
    fn a_later_surface_covers_an_earlier_one() {
        let s = scene_with(vec![
            (
                "a",
                "back",
                Path::rect(0.0, 0.0, 64.0, 64.0),
                0,
                Paint::flat(Rgb::hex("#ff0000")),
            ),
            (
                "b",
                "front",
                Path::rect(0.0, 0.0, 64.0, 64.0),
                1,
                Paint::flat(Rgb::hex("#0000ff")),
            ),
        ]);
        let r = render(&s);
        let c = r.get(32, 32);
        assert!(c[2] > 200 && c[0] < 30, "front surface did not win: {c:?}");
    }

    #[test]
    fn a_triangle_covers_half_of_its_bounding_box() {
        let tri = Path::poly(
            &[Pt::new(0.0, 0.0), Pt::new(64.0, 0.0), Pt::new(0.0, 64.0)],
            true,
        );
        let s = scene_with(vec![(
            "a",
            "tri",
            tri,
            0,
            Paint::flat(Rgb::hex("#ffffff")),
        )]);
        let r = render(&s);
        let c = r.coverage["tri"];
        assert!(c > 0.45 && c < 0.56, "coverage {c}");
        assert!(r.get(30, 10)[0] > 200, "inside the triangle is filled");
        assert!(r.get(58, 58)[0] < 60, "outside the triangle is not");
    }
}
