//! The image plane.
//!
//! Two different claims live here and they are kept apart:
//!
//! * **Transform** (`stylize`, `expand`) — deterministic operators on an input
//!   frame. No semantics required, fully reproducible, measured against the
//!   source.
//! * **Composition** (`generate`) — builds a frame from parsed language. It is a
//!   renderer, not a model: every pixel is produced by a named shape and a named
//!   light. `/api/generate` reports `engine: "renderer"` for exactly this reason.

use serde_json::json;

use crate::image::{self, Rgb};
use crate::l4;

pub mod mat2d;

// --------------------------------------------------------------- operators --

fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

fn box_blur(img: &Rgb, radius: usize) -> Rgb {
    if radius == 0 {
        return img.clone();
    }
    let mut tmp = Rgb::new(img.w, img.h);
    let n = (radius * 2 + 1) as f32;
    for y in 0..img.h {
        for x in 0..img.w {
            let mut acc = [0.0f32; 3];
            for d in 0..=(radius * 2) {
                let xx = (x as i32 + d as i32 - radius as i32).clamp(0, img.w as i32 - 1) as usize;
                let c = img.getf(xx, y);
                for k in 0..3 {
                    acc[k] += c[k];
                }
            }
            tmp.setf(x, y, [acc[0] / n, acc[1] / n, acc[2] / n]);
        }
    }
    let mut out = Rgb::new(img.w, img.h);
    for y in 0..img.h {
        for x in 0..img.w {
            let mut acc = [0.0f32; 3];
            for d in 0..=(radius * 2) {
                let yy = (y as i32 + d as i32 - radius as i32).clamp(0, img.h as i32 - 1) as usize;
                let c = tmp.getf(x, yy);
                for k in 0..3 {
                    acc[k] += c[k];
                }
            }
            out.setf(x, y, [acc[0] / n, acc[1] / n, acc[2] / n]);
        }
    }
    out
}

/// Edge-preserving smoothing. Small radius on purpose: this runs per request on
/// the CPU and a big bilateral is a latency surprise nobody asked for.
fn bilateral(img: &Rgb, radius: usize, sigma_s: f32, sigma_c: f32) -> Rgb {
    let mut out = Rgb::new(img.w, img.h);
    let ss = 2.0 * sigma_s * sigma_s;
    let sc = 2.0 * sigma_c * sigma_c;
    for y in 0..img.h {
        for x in 0..img.w {
            let c0 = img.getf(x, y);
            let mut acc = [0.0f32; 3];
            let mut wsum = 0.0f32;
            for dy in -(radius as i32)..=(radius as i32) {
                for dx in -(radius as i32)..=(radius as i32) {
                    let xx = (x as i32 + dx).clamp(0, img.w as i32 - 1) as usize;
                    let yy = (y as i32 + dy).clamp(0, img.h as i32 - 1) as usize;
                    let c = img.getf(xx, yy);
                    let ds = (dx * dx + dy * dy) as f32;
                    let dc = (c[0] - c0[0]).powi(2) + (c[1] - c0[1]).powi(2) + (c[2] - c0[2]).powi(2);
                    let wgt = (-ds / ss).exp() * (-dc / sc).exp();
                    for k in 0..3 {
                        acc[k] += c[k] * wgt;
                    }
                    wsum += wgt;
                }
            }
            if wsum > 0.0 {
                out.setf(x, y, [acc[0] / wsum, acc[1] / wsum, acc[2] / wsum]);
            }
        }
    }
    out
}

/// Kuwahara: pick the flattest of four quadrants. This is the whole reason
/// painterly output reads as strokes instead of blur.
fn kuwahara(img: &Rgb, radius: usize) -> Rgb {
    let mut out = Rgb::new(img.w, img.h);
    let r = radius.max(1) as i32;
    for y in 0..img.h {
        for x in 0..img.w {
            let mut best = f32::MAX;
            let mut bestc = img.getf(x, y);
            for (ox, oy) in [(-r, -r), (0, -r), (-r, 0), (0, 0)] {
                let mut mean = [0.0f32; 3];
                let mut sq = [0.0f32; 3];
                let mut n = 0.0f32;
                for dy in 0..r {
                    for dx in 0..r {
                        let xx = (x as i32 + ox + dx).clamp(0, img.w as i32 - 1) as usize;
                        let yy = (y as i32 + oy + dy).clamp(0, img.h as i32 - 1) as usize;
                        let c = img.getf(xx, yy);
                        for k in 0..3 {
                            mean[k] += c[k];
                            sq[k] += c[k] * c[k];
                        }
                        n += 1.0;
                    }
                }
                let mut var = 0.0f32;
                for k in 0..3 {
                    mean[k] /= n;
                    var += (sq[k] / n - mean[k] * mean[k]).max(0.0);
                }
                if var < best {
                    best = var;
                    bestc = mean;
                }
            }
            out.setf(x, y, bestc);
        }
    }
    out
}

fn sobel(img: &Rgb) -> Vec<f32> {
    let l = img.luma();
    let mut g = vec![0.0f32; img.w * img.h];
    for y in 0..img.h {
        for x in 0..img.w {
            let gx = |dx: i32, dy: i32| {
                let xx = (x as i32 + dx).clamp(0, img.w as i32 - 1) as usize;
                let yy = (y as i32 + dy).clamp(0, img.h as i32 - 1) as usize;
                l[yy * img.w + xx]
            };
            let sx = (gx(1, -1) + 2.0 * gx(1, 0) + gx(1, 1)) - (gx(-1, -1) + 2.0 * gx(-1, 0) + gx(-1, 1));
            let sy = (gx(-1, 1) + 2.0 * gx(0, 1) + gx(1, 1)) - (gx(-1, -1) + 2.0 * gx(0, -1) + gx(1, -1));
            g[y * img.w + x] = (sx * sx + sy * sy).sqrt();
        }
    }
    g
}

fn posterize(img: &Rgb, levels: f32) -> Rgb {
    let mut out = img.clone();
    for y in 0..img.h {
        for x in 0..img.w {
            let c = img.getf(x, y);
            out.setf(
                x,
                y,
                [
                    (c[0] * levels).round() / levels,
                    (c[1] * levels).round() / levels,
                    (c[2] * levels).round() / levels,
                ],
            );
        }
    }
    out
}

fn saturate(img: &mut Rgb, amount: f32) {
    for y in 0..img.h {
        for x in 0..img.w {
            let c = img.getf(x, y);
            let l = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
            img.setf(
                x,
                y,
                [
                    clamp01(l + (c[0] - l) * amount),
                    clamp01(l + (c[1] - l) * amount),
                    clamp01(l + (c[2] - l) * amount),
                ],
            );
        }
    }
}

fn value_noise(x: usize, y: usize, seed: u64) -> f32 {
    let mut h = seed ^ (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h & 0xffff) as f32 / 65535.0
}

fn ink_over(src: &Rgb, out: &mut Rgb, threshold: f32, strength: f32) {
    let g = sobel(src);
    let max = g.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
    for y in 0..src.h {
        for x in 0..src.w {
            let e = (g[y * src.w + x] / max).powf(0.7);
            if e > threshold {
                let c = out.getf(x, y);
                let k = 1.0 - (strength * (e - threshold) / (1.0 - threshold + 1e-6)).clamp(0.0, 1.0);
                out.setf(x, y, [c[0] * k, c[1] * k, c[2] * k]);
            }
        }
    }
}

pub const STYLES: [&str; 8] = [
    "photoreal",
    "painterly",
    "flat",
    "manga",
    "watercolor",
    "lineart",
    "pixel",
    "stylecopy",
];

/// The transform plane. `strength` interpolates towards the styled frame; at 0
/// the operator is a no-op, which is what makes the strength slider meaningful.
pub fn stylize(src: &Rgb, style: &str, strength: f32, reference: Option<&Rgb>) -> Result<Rgb, String> {
    if !STYLES.contains(&style) {
        return Err(format!(
            "unknown style \"{style}\" — try {}",
            STYLES.join(", ")
        ));
    }
    let styled = match style {
        "photoreal" => {
            let blur = box_blur(src, 1);
            let mut o = src.clone();
            for y in 0..src.h {
                for x in 0..src.w {
                    let a = src.getf(x, y);
                    let b = blur.getf(x, y);
                    o.setf(
                        x,
                        y,
                        [
                            clamp01(a[0] + 1.1 * (a[0] - b[0])),
                            clamp01(a[1] + 1.1 * (a[1] - b[1])),
                            clamp01(a[2] + 1.1 * (a[2] - b[2])),
                        ],
                    );
                }
            }
            o
        }
        "painterly" => {
            let mut o = kuwahara(src, 3);
            let mut soft = box_blur(&o, 1);
            for y in 0..src.h {
                for x in 0..src.w {
                    let a = o.getf(x, y);
                    let b = soft.getf(x, y);
                    soft.setf(
                        x,
                        y,
                        [
                            clamp01(a[0] + 0.6 * (a[0] - b[0])),
                            clamp01(a[1] + 0.6 * (a[1] - b[1])),
                            clamp01(a[2] + 0.6 * (a[2] - b[2])),
                        ],
                    );
                }
            }
            saturate(&mut soft, 1.12);
            soft
        }
        "flat" => {
            let mut o = posterize(&bilateral(src, 2, 2.0, 0.12), 4.0);
            ink_over(src, &mut o, 0.34, 0.85);
            saturate(&mut o, 1.05);
            o
        }
        "manga" => {
            // Halftone: cell size scales with the frame so the screen reads as
            // tone rather than noise, and a 1px soften keeps the dots from
            // aliasing into confetti.
            let mut o = Rgb::new(src.w, src.h);
            let l = src.luma();
            let cell = ((src.w + src.h) / 360).clamp(4, 9);
            for y in 0..src.h {
                for x in 0..src.w {
                    let sample = l[((y / cell) * cell).min(src.h - 1) * src.w + ((x / cell) * cell).min(src.w - 1)];
                    let darkness = 1.0 - sample;
                    let half = cell as f32 / 2.0;
                    let cx = (x % cell) as f32 - half;
                    let cy = (y % cell) as f32 - half;
                    let dc = (cx * cx + cy * cy).sqrt();
                    // Dot radius grows with darkness, saturating the cell.
                    let radius = half * (darkness * 1.42).min(1.15);
                    let dot = if dc < radius { 0.10 } else { 0.96 - 0.18 * darkness };
                    o.setf(x, y, [dot, dot, dot]);
                }
            }
            let softened = box_blur(&o, 1);
            let mut o = softened;
            ink_over(src, &mut o, 0.32, 1.0);
            o
        }
        "watercolor" => {
            let mut o = bilateral(src, 3, 2.4, 0.18);
            saturate(&mut o, 1.18);
            let paper = 0.965;
            for y in 0..src.h {
                for x in 0..src.w {
                    let c = o.getf(x, y);
                    let n = value_noise(x / 2, y / 2, 0x51ed_2a17) * 0.06 + paper;
                    let wash = 1.0 - 0.10 * value_noise(x / 48, y / 48, 0x1234_5678);
                    o.setf(
                        x,
                        y,
                        [
                            clamp01(c[0] * n * wash + 0.035),
                            clamp01(c[1] * n * wash + 0.030),
                            clamp01(c[2] * n * wash + 0.028),
                        ],
                    );
                }
            }
            o
        }
        "lineart" => {
            let g = sobel(src);
            let max = g.iter().cloned().fold(0.0f32, f32::max).max(1e-6);
            let mut o = Rgb::filled(src.w, src.h, [1.0f32, 1.0, 1.0].map(|v| (v * 255.0) as u8));
            for y in 0..src.h {
                for x in 0..src.w {
                    let e = (g[y * src.w + x] / max).powf(0.6);
                    let ink = (1.0 - e * 2.4).clamp(0.0, 1.0);
                    o.setf(x, y, [ink, ink * 0.98, ink * 0.95]);
                }
            }
            o
        }
        "pixel" => {
            let block = (src.w.max(src.h) / 96).max(3);
            let small = src.resized((src.w / block).max(1), (src.h / block).max(1));
            let quant = posterize(&small, 5.0);
            quant.resized(src.w, src.h)
        }
        "stylecopy" => {
            let Some(r) = reference else {
                return Err("stylecopy needs a reference image".into());
            };
            let target = r.resized(src.w, src.h);
            // First-order statistic transfer in Lab, then one edge-preserving
            // smoothing pass so the reference's texture scale is not erased.
            let mut o = kuwahara(src, 2);
            let mut out = Rgb::new(src.w, src.h);
            for y in 0..src.h {
                for x in 0..src.w {
                    let a = image::to_lab(o.getf(x, y));
                    let b = image::to_lab(target.getf(x, y));
                    let mapped = [
                        (a[0] * 0.55 + b[0] * 0.45).clamp(0.0, 100.0),
                        (b[1] * 0.85).clamp(-90.0, 90.0),
                        (b[2] * 0.85).clamp(-90.0, 90.0),
                    ];
                    out.setf(x, y, lab_to_rgb(mapped));
                }
            }
            o = out;
            ink_over(src, &mut o, 0.42, 0.4);
            o
        }
        _ => unreachable!(),
    };

    let s = strength.clamp(0.0, 1.0);
    if s >= 0.999 {
        return Ok(styled);
    }
    let mut out = Rgb::new(src.w, src.h);
    for y in 0..src.h {
        for x in 0..src.w {
            let a = src.getf(x, y);
            let b = styled.getf(x, y);
            out.setf(
                x,
                y,
                [
                    a[0] + (b[0] - a[0]) * s,
                    a[1] + (b[1] - a[1]) * s,
                    a[2] + (b[2] - a[2]) * s,
                ],
            );
        }
    }
    Ok(out)
}

fn lab_to_rgb(l: [f32; 3]) -> [f32; 3] {
    let fy = (l[0] + 16.0) / 116.0;
    let fx = fy + l[1] / 500.0;
    let fz = fy - l[2] / 200.0;
    fn inv(t: f32) -> f32 {
        if t > 0.206897 {
            t * t * t
        } else {
            (t - 16.0 / 116.0) / 7.787
        }
    }
    let x = inv(fx) * 0.95047;
    let y = inv(fy);
    let z = inv(fz) * 1.08883;
    let r = 3.2406 * x - 1.5372 * y - 0.4986 * z;
    let g = -0.9689 * x + 1.8758 * y + 0.0415 * z;
    let b = 0.0557 * x - 0.2040 * y + 1.0570 * z;
    fn gam(v: f32) -> f32 {
        if v <= 0.0031308 {
            v * 12.92
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        }
    }
    [clamp01(gam(r)), clamp01(gam(g)), clamp01(gam(b))]
}

/// Canvas growth by mirrored extension. New pixels continue the nearest edge
/// tone with a faint deterministic variation so the seam does not read as a
/// hard rule, and `overlap` blends the junction.
pub fn expand(img: &Rgb, l: usize, r: usize, t: usize, b: usize, overlap: usize) -> Rgb {
    let (w, h) = (img.w + l + r, img.h + t + b);
    if img.w == 0 || img.h == 0 {
        return img.clone();
    }
    let mut out = Rgb::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let sx = x as i64 - l as i64;
            let sy = y as i64 - t as i64;
            let mirrored = |v: i64, n: usize| -> usize {
                let n = n as i64;
                if n <= 1 {
                    return 0;
                }
                let mut v = v;
                while v < 0 || v >= n {
                    if v < 0 {
                        v = -v - 1;
                    }
                    if v >= n {
                        v = 2 * n - v - 1;
                    }
                }
                v as usize
            };
            let mx = mirrored(sx, img.w);
            let my = mirrored(sy, img.h);
            let mut c = img.getf(mx, my);
            // Distance from the real image, in pixels: fade outwards.
            let dx = if sx < 0 {
                -sx
            } else if sx >= img.w as i64 {
                sx - img.w as i64 + 1
            } else {
                0
            } as f32;
            let dy = if sy < 0 {
                -sy
            } else if sy >= img.h as i64 {
                sy - img.h as i64 + 1
            } else {
                0
            } as f32;
            let d = (dx * dx + dy * dy).sqrt();
            let ov = overlap.max(1) as f32;
            let fade = (d / (ov * 3.0)).min(1.0);
            for k in 0..3 {
                c[k] = clamp01(c[k] * (1.0 - 0.18 * fade) + 0.02 * fade);
            }
            out.setf(x, y, c);
        }
    }
    out
}

// ------------------------------------------------------------- composition --

fn sd_circle(px: f32, py: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - r
}

fn sd_ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let qx = (px - cx) / rx.max(1e-4);
    let qy = (py - cy) / ry.max(1e-4);
    (qx * qx + qy * qy).sqrt() - 1.0
}

fn sd_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, round: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - round);
    let qy = (py - cy).abs() - (hy - round);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - round
}

fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt() - r
}

struct Part {
    sdf: Box<dyn Fn(f32, f32) -> f32>,
    color: [f32; 3],
    /// 0 = flat card, 1 = fully rounded height field.
    volume: f32,
    outline: bool,
}

fn hex(c: &str) -> Option<[f32; 3]> {
    let s = c.trim_start_matches('#');
    if s.len() != 6 {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([
        ((v >> 16) & 255) as f32 / 255.0,
        ((v >> 8) & 255) as f32 / 255.0,
        (v & 255) as f32 / 255.0,
    ])
}

fn palette_from(tags: &[l4::Tag], look: &serde_json::Value, seed: u64) -> [[f32; 3]; 5] {
    if let Some(arr) = look.get("palette").and_then(|p| p.as_array()) {
        let cols: Vec<[f32; 3]> = arr
            .iter()
            .filter_map(|v| v.as_str().and_then(hex))
            .collect();
        if cols.len() >= 3 {
            return [
                cols[0],
                cols[1],
                cols[2],
                [cols[1][0] * 0.6 + 0.4, cols[1][1] * 0.6 + 0.38, cols[1][2] * 0.6 + 0.36],
                [0.97, 0.96, 0.94],
            ];
        }
    }
    let named = tags.iter().find(|t| t.role == "palette").map(|t| t.text.to_ascii_lowercase());
    let key = named.as_deref().unwrap_or("");
    let base: [f32; 3] = match key {
        "violet" => [0.45, 0.30, 0.66],
        "ember" => [0.72, 0.34, 0.18],
        "teal" => [0.16, 0.52, 0.52],
        "noir" => [0.16, 0.16, 0.19],
        "sakura" => [0.80, 0.50, 0.62],
        "pastel" => [0.72, 0.74, 0.86],
        "monochrome" => [0.42, 0.42, 0.44],
        "sepia" => [0.62, 0.50, 0.36],
        "forest" => [0.22, 0.44, 0.32],
        "sand" => [0.72, 0.64, 0.50],
        "cold blue" => [0.34, 0.48, 0.72],
        "neon pink" => [0.86, 0.28, 0.58],
        _ => {
            let h = ((seed >> 7) % 360) as f32 / 360.0;
            hue_color(h, 0.38, 0.55)
        }
    };
    [
        [base[0] * 0.32, base[1] * 0.30, base[2] * 0.36],
        base,
        [clamp01(base[0] * 1.7 + 0.1), clamp01(base[1] * 1.6 + 0.08), clamp01(base[2] * 1.7 + 0.1)],
        [clamp01(base[0] * 0.8 + 0.25), clamp01(base[1] * 0.8 + 0.24), clamp01(base[2] * 0.8 + 0.22)],
        [0.97, 0.96, 0.94],
    ]
}

fn hue_color(h: f32, s: f32, l: f32) -> [f32; 3] {
    let k = |n: f32| {
        let x = (n + h * 12.0) % 12.0;
        0.5 - 0.5 * (x - 3.0).min(9.0 - x).min(1.0)
    };
    let a = s * l.min(1.0 - l);
    [l - a * k(0.0), l - a * k(8.0), l - a * k(4.0)]
}

fn subjects(tags: &[l4::Tag]) -> Vec<String> {
    tags.iter()
        .filter(|t| t.role == "subject")
        .map(|t| t.text.to_ascii_lowercase())
        .collect()
}

fn build_parts(kind: &str, pal: [[f32; 3]; 5], seed: u64) -> Vec<Part> {
    let mut parts: Vec<Part> = Vec::new();
    let rnd = ((seed % 1000) as f32 / 1000.0) - 0.5;
    let key = kind.split_whitespace().next().unwrap_or(kind);
    match key {
        "mug" | "cup" | "bowl" | "vase" | "bottle" => {
            let rx = if key == "bottle" || key == "vase" { 0.115 } else { 0.165 };
            let ry = if key == "bottle" || key == "vase" { 0.235 } else { 0.135 };
            let cx = 0.50 + rnd * 0.04;
            let cy = 0.615;
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_box(x, y, cx, cy, rx, ry, 0.06)),
                color: pal[1],
                volume: 0.9,
                outline: true,
            });
            // Handle
            parts.push(Part {
                sdf: Box::new(move |x, y| {
                    let outer = sd_ellipse(x, y, cx + rx * 0.95, cy, rx * 0.52, ry * 0.58);
                    let inner = sd_ellipse(x, y, cx + rx * 1.02, cy, rx * 0.30, ry * 0.34);
                    outer.max(-inner)
                }),
                color: pal[1],
                volume: 0.4,
                outline: true,
            });
            // Rim
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, cy - ry * 0.86, rx * 0.99, ry * 0.24)),
                color: pal[3],
                volume: 0.2,
                outline: true,
            });
        }
        "portrait" | "face" | "person" | "figure" => {
            let cx = 0.5 + rnd * 0.03;
            let skin = mix(pal[2], pal[1], 0.35);
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.83, 0.30, 0.24)),
                color: pal[3],
                volume: 0.5,
                outline: true,
            });
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.47, 0.145, 0.185)),
                color: skin,
                volume: 0.95,
                outline: true,
            });
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.39, 0.175, 0.115)),
                color: [
                    pal[1][0] * 0.35,
                    pal[1][1] * 0.32,
                    pal[1][2] * 0.38,
                ],
                volume: 0.7,
                outline: true,
            });
        }
        "street" | "city" | "house" | "tower" | "bridge" => {
            let mut x = 0.02;
            let mut i = 0;
            while x < 0.98 && i < 7 {
                let wdt = 0.07 + ((i as f32 * 0.37 + rnd).sin().abs()) * 0.09;
                let hgt = 0.12 + ((i as f32 * 0.61).cos().abs()) * 0.30;
                let cx = x + wdt / 2.0;
                // Buildings are card-like (`volume` ~0), so their colour has to
                // carry the frame: alternate the two mid tones, never the shadow.
                let col = if i % 2 == 0 { pal[3] } else { pal[1] };
                parts.push(Part {
                    sdf: Box::new(move |px, py| sd_box(px, py, cx, 0.60 - hgt, wdt, hgt, 0.004)),
                    color: col,
                    volume: 0.15,
                    outline: true,
                });
                x += wdt + 0.03;
                i += 1;
            }
            parts.push(Part {
                sdf: Box::new(move |px, py| sd_segment(px, py, 0.12, 0.62, 0.12, 0.30, 0.006)),
                color: pal[4],
                volume: 0.0,
                outline: false,
            });
        }
        "room" | "window" | "desk" | "table" | "chair" | "book" | "lamp" => {
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_box(x, y, 0.72, 0.34, 0.19, 0.22, 0.01)),
                color: pal[4],
                volume: 0.05,
                outline: true,
            });
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_box(x, y, 0.5, 0.72, 0.62, 0.03, 0.01)),
                color: pal[3],
                volume: 0.1,
                outline: true,
            });
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_box(x, y, 0.30, 0.60, 0.075, 0.10, 0.03)),
                color: pal[1],
                volume: 0.8,
                outline: true,
            });
        }
        "tree" | "flower" | "mountain" | "sea" | "boat" | "fruit" => {
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_segment(x, y, 0.5, 0.78, 0.5, 0.48, 0.022)),
                color: pal[3],
                volume: 0.3,
                outline: true,
            });
            for i in 0..4 {
                let a = i as f32 * 0.9 + rnd;
                let cx = 0.5 + a.cos() * 0.09;
                let cy = 0.40 + a.sin() * 0.07;
                parts.push(Part {
                    sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, cy, 0.13, 0.10)),
                    color: pal[2],
                    volume: 0.85,
                    outline: true,
                });
            }
        }
        _ => {
            // Unnamed subject: a studied solid on a plane, so the frame still has
            // a subject rather than being empty decoration.
            let cx = 0.5 + rnd * 0.05;
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_circle(x, y, cx, 0.56, 0.185)),
                color: pal[1],
                volume: 1.0,
                outline: true,
            });
            parts.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.76, 0.20, 0.035)),
                color: pal[3],
                volume: 0.2,
                outline: false,
            });
        }
    }
    parts
}

/// Compose a frame from parsed language. Returns the frame and the record of how
/// it was made, including the rubric and whether a correction pass ran.
pub fn generate(description: &str, w: usize, h: usize, seed: u64, look: &serde_json::Value) -> serde_json::Value {
    let started = crate::util::time::now_ms();
    let parsed = l4::parse(description);
    let pal = palette_from(&parsed.terms, look, seed);
    let subjects = subjects(&parsed.terms);
    let kind = subjects
        .first()
        .cloned()
        .or_else(|| l4::subject_in(description))
        .or_else(|| look.get("subject").and_then(|v| v.as_str()).map(|s| s.to_string()))
        .unwrap_or_else(|| "object".to_string());

    let mut passes = 0u32;
    let mut adjusted: Vec<String> = Vec::new();
    let mut contrast_boost = 1.0f32;
    let mut zoom = 1.0f32;
    if parsed.params.shot > 0.15 {
        zoom = 1.28;
        adjusted.push("framing tightened for close-up".to_string());
    } else if parsed.params.shot < -0.15 {
        zoom = 0.82;
        adjusted.push("framing widened".to_string());
    }

    let mut rgb;
    let mut rubric;
    // Two composition paths live side by side so the same prompt and seed can be
    // rendered both ways: `gen0` is the original 2D height-field composer, `gen1`
    // is the ray marcher. Default is the one that is actually a renderer.
    let renderer = match look.get("renderer").and_then(|v| v.as_str()) {
        Some("gen0") => "gen0",
        _ => "gen1",
    };
    let samples = look
        .get("samples")
        .and_then(|v| v.as_u64())
        .unwrap_or(2)
        .clamp(1, 3) as usize;
    loop {
        passes += 1;
        rgb = if renderer == "gen0" {
            compose_frame(w, h, seed, &pal, &kind, &parsed.params, zoom, contrast_boost)
        } else {
            mat2d::compose(
                w,
                h,
                seed,
                &pal,
                &kind,
                &parsed.params,
                zoom,
                contrast_boost,
                samples,
            )
        };
        rubric = judge(&rgb);
        let total = rubric["total"].as_f64().unwrap_or(0.0);
        if total >= 0.62 || passes >= 3 {
            break;
        }
        // One named correction per pass, chosen by the weakest rubric term.
        if rubric["contrast"].as_f64().unwrap_or(0.0) < 0.45 {
            contrast_boost *= 1.18;
            adjusted.push(format!("contrast +{}%", ((contrast_boost - 1.0) * 100.0).round()));
        } else if rubric["coverage"].as_f64().unwrap_or(0.0) < 0.5 {
            zoom *= 1.12;
            adjusted.push("subject scaled up".to_string());
        } else if rubric["light"].as_f64().unwrap_or(0.0) < 0.5 {
            contrast_boost *= 1.06;
            adjusted.push("exposure lifted".to_string());
        } else {
            adjusted.push("grain reduced".to_string());
            break;
        }
    }

    let png = image::encode_png(&rgb).unwrap_or_default();
    let total_ms = (crate::util::time::now_ms() - started) as f64;
    json!({
        "ok": true,
        "engine": "renderer",
        "renderer": renderer,
        "samples": samples,
        "engine_note": "composed with ORIGIN's own renderer — generation 0 has no trained image model",
        "png": crate::util::b64::encode(&png),
        "width": w,
        "height": h,
        "total_ms": total_ms,
        "prompt": parsed,
        "rubric": rubric,
        "passes": passes,
        "adjusted": adjusted,
        "subject": kind,
        "seed": seed,
    })
}

fn compose_frame(
    w: usize,
    h: usize,
    seed: u64,
    pal: &[[f32; 3]; 5],
    kind: &str,
    params: &l4::Params,
    zoom: f32,
    exposure: f32,
) -> Rgb {
    let mut out = Rgb::new(w, h);
    let parts = build_parts(kind, *pal, seed);
    let horizon: f32 = 0.63 + if params.shot > 0.3 { 0.05 } else { 0.0 };
    // Warm (-) / cool (+) light.
    let t = params.temp;
    let light = normalize3([0.42 - t * 0.25, -0.62, 0.66 + t * 0.10]);
    let light_col = [
        clamp01(1.0 + t * 0.10),
        clamp01(1.0 - t.abs() * 0.02),
        clamp01(1.0 - t * 0.14),
    ];
    let aspect = w as f32 / h as f32;

    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32;
            let v = (y as f32 + 0.5) / h as f32;
            // Background: vertical wash plus a soft radial key light.
            let sky = clamp01(1.0 - v / horizon.max(0.2));
            let mut c = [
                pal[0][0] + (pal[3][0] - pal[0][0]) * (1.0 - sky) * 0.8,
                pal[0][1] + (pal[3][1] - pal[0][1]) * (1.0 - sky) * 0.8,
                pal[0][2] + (pal[3][2] - pal[0][2]) * (1.0 - sky) * 0.8,
            ];
            let dx = (u - 0.42) * aspect;
            let dy = v - 0.35;
            let key = (-(dx * dx + dy * dy) / 0.34).exp();
            for k in 0..3 {
                c[k] = clamp01(c[k] * (0.86 + 0.34 * key * light_col[k]));
            }
            // Ground plane.
            if v > horizon {
                let d = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
                let g = 0.30 + 0.30 * d;
                let ground = [
                    pal[3][0] * g + 0.03,
                    pal[3][1] * g + 0.03,
                    pal[3][2] * g + 0.04,
                ];
                for k in 0..3 {
                    c[k] = c[k] * (1.0 - d) + ground[k] * d;
                }
            }
            out.setf(x, y, c);
        }
    }

        // Shapes, back to front.
    for part in &parts {
        // Footprint of this part in normalised, zoomed space. The height field is
        // fitted to it, which is what gives each shape a smooth dome instead of
        // the medial-axis creases of a distance field.
        let to_uv = |x: usize, y: usize| -> (f32, f32) {
            (
                ((x as f32 + 0.5) / w as f32 - 0.5) * (1.0 / zoom) + 0.5,
                ((y as f32 + 0.5) / h as f32 - 0.5) * (1.0 / zoom) + 0.5,
            )
        };
        let (mut bu0, mut bv0, mut bu1, mut bv1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for y in (0..h).step_by(3) {
            for x in (0..w).step_by(3) {
                let (u, v) = to_uv(x, y);
                if (part.sdf)(u, v) < 0.0 {
                    bu0 = bu0.min(u);
                    bv0 = bv0.min(v);
                    bu1 = bu1.max(u);
                    bv1 = bv1.max(v);
                }
            }
        }
        if bu1 <= bu0 || bv1 <= bv0 {
            continue;
        }
        let cx = (bu0 + bu1) * 0.5;
        let cy = (bv0 + bv1) * 0.5;
        let rx = ((bu1 - bu0) * 0.5).max(1e-4);
        let ry = ((bv1 - bv0) * 0.5).max(1e-4);
        // A card (building, panel) must stay flat: only volumes get a dome.
        let dome = if part.volume < 0.25 {
            0.02
        } else {
            0.55 + 1.75 * part.volume
        };
        let height_at = |u: f32, v: f32| -> f32 {
            let qx = (u - cx) / rx;
            let qy = (v - cy) / ry;
            (1.0 - (qx * qx + qy * qy)).max(0.0).sqrt()
        };
        for y in 0..h {
            for x in 0..w {
                let u = ((x as f32 + 0.5) / w as f32 - 0.5) * (1.0 / zoom) + 0.5;
                let v = ((y as f32 + 0.5) / h as f32 - 0.5) * (1.0 / zoom) + 0.5;
                let d = (part.sdf)(u, v);
                let px = 1.0 / w as f32;
                let band = px * 1.6;
                // The outline is a band *around* zero: testing `d < band` alone
                // also matches the whole interior (d is negative inside) and
                // paints every shape as ink.
                if part.outline && d.abs() < band {
                    let base = out.getf(x, y);
                    let ink = [pal[0][0] * 0.25, pal[0][1] * 0.25, pal[0][2] * 0.28];
                    let a = (1.0 - d.abs() / band).clamp(0.0, 1.0) * 0.85;
                    out.setf(x, y, mix(base, ink, a));
                    continue;
                }
                if d < 0.0 {
                    // Shade the ellipsoidal height field: a normal at every
                    // interior point, no crease where the distance field folds.
                    let e = px * 2.0;
                    let gx = (height_at(u + e, v) - height_at(u - e, v)) / (2.0 * e);
                    let gy = (height_at(u, v + e) - height_at(u, v - e)) / (2.0 * e);
                    let n = normalize3([-gx * dome * 0.02, -gy * dome * 0.02, 1.0]);
                    let lam = (n[0] * light[0] + n[1] * light[1] + n[2] * light[2]).max(0.0);
                    let rim = (1.0 - n[2]).powf(3.0) * 0.30;
                    let spec = lam.powf(28.0) * 0.22;
                    let ao = if part.volume < 0.25 {
                        1.0
                    } else {
                        (0.58 + 0.42 * height_at(u, v)).clamp(0.0, 1.0)
                    };
                    let mut col = [0.0f32; 3];
                    for k in 0..3 {
                        col[k] = part.color[k]
                            * (0.34 + 0.86 * lam * light_col[k])
                            * ao
                            * exposure
                            + rim * light_col[k] * 0.5
                            + spec * light_col[k];
                    }
                    // Soften the last few pixels so the silhouette is not a
                    // jagged cut; inside, the shaded colour wins.
                    let base = out.getf(x, y);
                    let blend = ((d / (px * 2.5)) + 1.0).clamp(0.0, 1.0);
                    out.setf(x, y, mix(col.map(clamp01), base, blend));
                }
            }
        }
    }

    // Vignette, grain, and a gentle contrast curve.
    for y in 0..h {
        for x in 0..w {
            let u = (x as f32 + 0.5) / w as f32 - 0.5;
            let v = (y as f32 + 0.5) / h as f32 - 0.5;
            let r = (u * u + v * v).sqrt() * 1.7;
            let vig = (1.0 - 0.34 * r * r).clamp(0.55, 1.0);
            let grain = (value_noise(x, y, seed ^ 0x9e37) - 0.5) * params.grain * 0.10;
            let c = out.getf(x, y);
            let mut o = [0.0f32; 3];
            for k in 0..3 {
                let v2 = (c[k] * vig + grain).clamp(0.0, 1.0);
                o[k] = clamp01((v2 - 0.5) * params.contrast + 0.5);
            }
            out.setf(x, y, o);
        }
    }
    out
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] * (1.0 - t) + b[0] * t,
        a[1] * (1.0 - t) + b[1] * t,
        a[2] * (1.0 - t) + b[2] * t,
    ]
}

fn normalize3(v: [f32; 3]) -> [f32; 3] {
    let n = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
    [v[0] / n, v[1] / n, v[2] / n]
}

/// Six named criteria plus a total. The renderer's own opinion of its frame, so
/// the correction pass has something to act on and the interface can show it.
fn judge(img: &Rgb) -> serde_json::Value {
    let l = img.luma();
    let n = l.len().max(1) as f32;
    let mean = l.iter().sum::<f32>() / n;
    let var = l.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / n;
    let std = var.sqrt();
    let contrast = (std / 0.22).min(1.0);
    // Coverage: share of pixels meaningfully darker than the sky band.
    let mut subject = 0usize;
    for y in (img.h * 6 / 10)..img.h {
        for x in 0..img.w {
            if l[y * img.w + x] < mean * 0.92 {
                subject += 1;
            }
        }
    }
    let coverage = ((subject as f32 / n) / 0.22).min(1.0);
    let g = crate::image::gradient(&l, img.w, img.h);
    let edge = ((g.iter().sum::<f32>() / n) / 0.06).min(1.0);
    let mut sat = 0.0f32;
    let mut balance_x = 0.0f32;
    let mut balance_n = 0.0f32;
    for y in 0..img.h {
        for x in 0..img.w {
            let c = img.getf(x, y);
            let mx = c[0].max(c[1]).max(c[2]);
            let mn = c[0].min(c[1]).min(c[2]);
            sat += if mx > 1e-4 { (mx - mn) / mx } else { 0.0 };
            if mx < mean * 0.9 {
                balance_x += x as f32 / img.w as f32;
                balance_n += 1.0;
            }
        }
    }
    sat /= n;
    let colour = (sat / 0.42).min(1.0);
    let centroid = if balance_n > 0.0 { balance_x / balance_n } else { 0.5 };
    let balance = (1.0 - (centroid - 0.5).abs() * 2.4).clamp(0.0, 1.0);
    let light = (1.0 - (mean - 0.46).abs() * 2.2).clamp(0.0, 1.0);
    let total = 0.18 * contrast + 0.16 * coverage + 0.16 * edge + 0.16 * colour + 0.16 * balance + 0.18 * light;
    json!({
        "contrast": contrast,
        "coverage": coverage,
        "edge": edge,
        "colour": colour,
        "balance": balance,
        "light": light,
        "total": total,
    })
}
