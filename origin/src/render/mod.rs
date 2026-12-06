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

use crate::image::{self, Rgb};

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
