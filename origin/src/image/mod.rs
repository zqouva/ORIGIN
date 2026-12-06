//! Pixels: decoding, encoding, resampling, colour, and measurement.
//!
//! Measurements are `f32` and they are *about a frame*, not about truth. Every
//! number this module produces is recomputable from the same bytes, which is why
//! the benchmark surface is allowed to show it.

use serde::Serialize;

#[derive(Clone, Debug, PartialEq)]
pub struct Rgb {
    pub w: usize,
    pub h: usize,
    /// sRGB, 3 bytes per pixel, row-major.
    pub data: Vec<u8>,
}

impl Rgb {
    pub fn new(w: usize, h: usize) -> Rgb {
        Rgb {
            w,
            h,
            data: vec![0; w * h * 3],
        }
    }

    pub fn filled(w: usize, h: usize, c: [u8; 3]) -> Rgb {
        let mut data = Vec::with_capacity(w * h * 3);
        for _ in 0..w * h {
            data.extend_from_slice(&c);
        }
        Rgb { w, h, data }
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize) -> [u8; 3] {
        let i = (y * self.w + x) * 3;
        [self.data[i], self.data[i + 1], self.data[i + 2]]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, c: [u8; 3]) {
        let i = (y * self.w + x) * 3;
        self.data[i] = c[0];
        self.data[i + 1] = c[1];
        self.data[i + 2] = c[2];
    }

    #[inline]
    pub fn getf(&self, x: usize, y: usize) -> [f32; 3] {
        let c = self.get(x, y);
        [
            c[0] as f32 / 255.0,
            c[1] as f32 / 255.0,
            c[2] as f32 / 255.0,
        ]
    }

    #[inline]
    pub fn setf(&mut self, x: usize, y: usize, c: [f32; 3]) {
        self.set(
            x,
            y,
            [
                (c[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (c[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            ],
        );
    }

    pub fn luma(&self) -> Vec<f32> {
        let mut out = Vec::with_capacity(self.w * self.h);
        for y in 0..self.h {
            for x in 0..self.w {
                let c = self.getf(x, y);
                out.push(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
            }
        }
        out
    }

    /// Bilinear resample. Deterministic and independent of library resize
    /// kernels so a measurement means the same thing across builds.
    pub fn resized(&self, w: usize, h: usize) -> Rgb {
        if w == self.w && h == self.h {
            return self.clone();
        }
        let mut out = Rgb::new(w.max(1), h.max(1));
        if self.w == 0 || self.h == 0 {
            return out;
        }
        for y in 0..out.h {
            let sy = (y as f32 + 0.5) * (self.h as f32 / out.h as f32) - 0.5;
            let y0 = sy.floor().max(0.0) as usize;
            let y1 = (y0 + 1).min(self.h - 1);
            let fy = (sy - y0 as f32).clamp(0.0, 1.0);
            for x in 0..out.w {
                let sx = (x as f32 + 0.5) * (self.w as f32 / out.w as f32) - 0.5;
                let x0 = sx.floor().max(0.0) as usize;
                let x1 = (x0 + 1).min(self.w - 1);
                let fx = (sx - x0 as f32).clamp(0.0, 1.0);
                let a = self.getf(x0, y0);
                let b = self.getf(x1, y0);
                let c = self.getf(x0, y1);
                let d = self.getf(x1, y1);
                let mut px = [0.0f32; 3];
                for k in 0..3 {
                    let top = a[k] * (1.0 - fx) + b[k] * fx;
                    let bot = c[k] * (1.0 - fx) + d[k] * fx;
                    px[k] = top * (1.0 - fy) + bot * fy;
                }
                out.setf(x, y, px);
            }
        }
        out
    }

    /// Fit so the longer edge is at most `edge` (no-op when 0 or smaller).
    pub fn fit(&self, edge: usize) -> Rgb {
        if edge == 0 || self.w.max(self.h) <= edge {
            return self.clone();
        }
        let scale = edge as f32 / self.w.max(self.h) as f32;
        let w = ((self.w as f32 * scale).round() as usize).max(1);
        let h = ((self.h as f32 * scale).round() as usize).max(1);
        self.resized(w, h)
    }
}

pub fn decode(bytes: &[u8]) -> Result<Rgb, String> {
    let img = image::load_from_memory(bytes).map_err(|e| format!("cannot decode image: {e}"))?;
    let rgb = img.to_rgb8();
    let (w, h) = (rgb.width() as usize, rgb.height() as usize);
    if w == 0 || h == 0 {
        return Err("image has no pixels".into());
    }
    Ok(Rgb {
        w,
        h,
        data: rgb.into_raw(),
    })
}

pub fn encode_png(img: &Rgb) -> Result<Vec<u8>, String> {
    use image::ImageEncoder;
    let mut out = Vec::new();
    let enc = image::codecs::png::PngEncoder::new(&mut out);
    enc.write_image(&img.data, img.w as u32, img.h as u32, image::ExtendedColorType::Rgb8)
        .map_err(|e| format!("cannot encode png: {e}"))?;
    Ok(out)
}

/// sRGB → CIELAB (D65). Straight from the standard; no approximation.
pub fn to_lab(c: [f32; 3]) -> [f32; 3] {
    fn lin(v: f32) -> f32 {
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    let r = lin(c[0]);
    let g = lin(c[1]);
    let b = lin(c[2]);
    let x = (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.95047;
    let y = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    let z = (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.08883;
    fn f(t: f32) -> f32 {
        if t > 0.008856 {
            t.powf(1.0 / 3.0)
        } else {
            7.787 * t + 16.0 / 116.0
        }
    }
    let (fx, fy, fz) = (f(x), f(y), f(z));
    [116.0 * fy - 16.0, 500.0 * (fx - fy), 200.0 * (fy - fz)]
}

pub fn delta_e(a: [f32; 3], b: [f32; 3]) -> f32 {
    let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
}

pub fn gradient(l: &[f32], w: usize, h: usize) -> Vec<f32> {
    let mut g = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            let y0 = y.saturating_sub(1);
            let y1 = (y + 1).min(h - 1);
            let gx = l[y * w + x1] - l[y * w + x0];
            let gy = l[y1 * w + x] - l[y0 * w + x];
            g[y * w + x] = (gx * gx + gy * gy).sqrt();
        }
    }
    g
}

#[derive(Clone, Debug, Default, Serialize)]
pub struct Metrics {
    pub width: usize,
    pub height: usize,
    pub source_width: usize,
    pub source_height: usize,
    pub ssim: f32,
    pub psnr: f32,
    pub detail_corr: f32,
    pub sharpness: f32,
    pub edge_iou: f32,
    pub delta_e: f32,
    pub coherence: f32,
    pub eigen: [f32; 3],
    pub seconds: f32,
    pub threads: usize,
}

/// Compare an output frame against the source (and a reference, when one was
/// supplied for palette distance).
pub fn measure(out: &Rgb, src: &Rgb, reference: Option<&Rgb>, seconds: f32) -> Metrics {
    let s = src.resized(out.w, out.h);
    let ol = out.luma();
    let sl = s.luma();
    let n = (ol.len()).max(1) as f32;

    // SSIM over 8x8 blocks.
    let mut ssim_sum = 0.0f32;
    let mut blocks = 0usize;
    let c1 = 0.01f32.powi(2);
    let c2 = 0.03f32.powi(2);
    let mut by = 0;
    while by + 8 <= out.h {
        let mut bx = 0;
        while bx + 8 <= out.w {
            let (mut ma, mut mb, mut va, mut vb, mut cov) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    let i = y * out.w + x;
                    ma += ol[i];
                    mb += sl[i];
                }
            }
            ma /= 64.0;
            mb /= 64.0;
            for y in by..by + 8 {
                for x in bx..bx + 8 {
                    let i = y * out.w + x;
                    let da = ol[i] - ma;
                    let db = sl[i] - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            }
            va /= 64.0;
            vb /= 64.0;
            cov /= 64.0;
            let num = (2.0 * ma * mb + c1) * (2.0 * cov + c2);
            let den = (ma * ma + mb * mb + c1) * (va + vb + c2);
            ssim_sum += if den == 0.0 { 1.0 } else { num / den };
            blocks += 1;
            bx += 8;
        }
        by += 8;
    }
    let ssim = if blocks == 0 { 1.0 } else { ssim_sum / blocks as f32 };

    // PSNR
    let mut mse = 0.0f32;
    for i in 0..ol.len() {
        let d = ol[i] - sl[i];
        mse += d * d;
    }
    mse /= n;
    let psnr = if mse <= 1e-9 {
        99.0
    } else {
        (10.0 * (1.0 / mse).log10()).clamp(0.0, 99.0)
    };

    // High-pass detail correlation.
    let blur = |l: &[f32]| -> Vec<f32> {
        let mut o = vec![0.0f32; l.len()];
        for y in 0..out.h {
            for x in 0..out.w {
                let mut acc = 0.0;
                let mut cnt = 0.0;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let xx = (x as i32 + dx).clamp(0, out.w as i32 - 1) as usize;
                        let yy = (y as i32 + dy).clamp(0, out.h as i32 - 1) as usize;
                        acc += l[yy * out.w + xx];
                        cnt += 1.0;
                    }
                }
                o[y * out.w + x] = l[y * out.w + x] - acc / cnt;
            }
        }
        o
    };
    let ho = blur(&ol);
    let hs = blur(&sl);
    let (mut num, mut da, mut db) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..ho.len() {
        num += ho[i] * hs[i];
        da += ho[i] * ho[i];
        db += hs[i] * hs[i];
    }
    let detail_corr = if da <= 1e-9 || db <= 1e-9 {
        1.0
    } else {
        (num / (da.sqrt() * db.sqrt())).clamp(-1.0, 1.0)
    };

    // Sharpness ratio and edge IoU.
    let go = gradient(&ol, out.w, out.h);
    let gs = gradient(&sl, out.w, out.h);
    let mo: f32 = go.iter().sum::<f32>() / n;
    let ms: f32 = gs.iter().sum::<f32>() / n;
    let sharpness = if ms <= 1e-6 { 1.0 } else { mo / ms };
    let thr = |v: &[f32]| -> Vec<bool> {
        let mut s = v.to_vec();
        s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        let p = s[(s.len() as f32 * 0.92) as usize % s.len()];
        v.iter().map(|x| *x >= p.max(0.02)).collect()
    };
    let eo = thr(&go);
    let es = thr(&gs);
    let (mut inter, mut union) = (0usize, 0usize);
    for i in 0..eo.len() {
        if eo[i] && es[i] {
            inter += 1;
        }
        if eo[i] || es[i] {
            union += 1;
        }
    }
    let edge_iou = if union == 0 {
        1.0
    } else {
        inter as f32 / union as f32
    };

    // Palette distance to the reference (or the source when none).
    let target = reference.map(|r| r.resized(out.w, out.h)).unwrap_or_else(|| s.clone());
    let mut de = 0.0f32;
    for y in 0..out.h {
        for x in 0..out.w {
            de += delta_e(to_lab(out.getf(x, y)), to_lab(target.getf(x, y)));
        }
    }
    let delta_e = de / n;

    // Coherence: do corresponding pixels land in the same quantised Lab cell?
    let mut same = 0usize;
    for y in 0..out.h {
        for x in 0..out.w {
            let a = to_lab(out.getf(x, y));
            let b = to_lab(s.getf(x, y));
            let qa = ((a[0] / 12.0) as i32, (a[1] / 12.0) as i32, (a[2] / 12.0) as i32);
            let qb = ((b[0] / 12.0) as i32, (b[1] / 12.0) as i32, (b[2] / 12.0) as i32);
            if qa == qb {
                same += 1;
            }
        }
    }
    let coherence = same as f32 / n;

    // Eigenvalues of the output's Lab covariance.
    let mut mean = [0.0f64; 3];
    let mut cov = [[0.0f64; 3]; 3];
    for y in 0..out.h {
        for x in 0..out.w {
            let l = to_lab(out.getf(x, y));
            for k in 0..3 {
                mean[k] += l[k] as f64;
            }
        }
    }
    for m in mean.iter_mut() {
        *m /= n as f64;
    }
    for y in 0..out.h {
        for x in 0..out.w {
            let l = to_lab(out.getf(x, y));
            for i in 0..3 {
                for j in 0..3 {
                    cov[i][j] += (l[i] as f64 - mean[i]) * (l[j] as f64 - mean[j]);
                }
            }
        }
    }
    for i in 0..3 {
        for j in 0..3 {
            cov[i][j] /= n as f64;
        }
    }
    let eigen = eigenvalues_sym3(cov);

    Metrics {
        width: out.w,
        height: out.h,
        source_width: src.w,
        source_height: src.h,
        ssim,
        psnr,
        detail_corr,
        sharpness,
        edge_iou,
        delta_e,
        coherence,
        eigen,
        seconds,
        threads: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
    }
}

/// Eigenvalues of a symmetric 3x3 matrix, descending, by the trigonometric
/// closed form (no iteration, no convergence risk).
fn eigenvalues_sym3(m: [[f64; 3]; 3]) -> [f32; 3] {
    let p1 = m[0][1] * m[0][1] + m[0][2] * m[0][2] + m[1][2] * m[1][2];
    if p1 <= 1e-18 {
        let mut d = [m[0][0] as f32, m[1][1] as f32, m[2][2] as f32];
        d.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        return d;
    }
    let q = (m[0][0] + m[1][1] + m[2][2]) / 3.0;
    let p2 = (m[0][0] - q).powi(2) + (m[1][1] - q).powi(2) + (m[2][2] - q).powi(2) + 2.0 * p1;
    let p = (p2 / 6.0).sqrt();
    let b = [
        (m[0][0] - q) / p,
        (m[1][1] - q) / p,
        (m[2][2] - q) / p,
    ];
    let det = b[0] * (b[1] * b[2] - (m[1][2] / p) * (m[1][2] / p))
        - (m[0][1] / p) * ((m[0][1] / p) * b[2] - (m[1][2] / p) * (m[0][2] / p))
        + (m[0][2] / p) * ((m[0][1] / p) * (m[1][2] / p) - b[1] * (m[0][2] / p));
    let r = (det / 2.0).clamp(-1.0, 1.0);
    let phi = r.acos() / 3.0;
    let e1 = q + 2.0 * p * phi.cos();
    let e3 = q + 2.0 * p * (phi + 2.0 * std::f32::consts::PI as f64 / 3.0).cos();
    let e2 = 3.0 * q - e1 - e3;
    [e1 as f32, e2 as f32, e3 as f32]
}
