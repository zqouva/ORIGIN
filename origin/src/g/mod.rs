//! The grounding plane.
//!
//! A small encoder, trained from scratch on whatever frames this install has
//! seen, that turns a patch into a symbol. Its outputs are recorded with
//! `Provenance::Observed`: they are statements about the encoder's response, not
//! about the world. There are no pretrained weights anywhere in this file and
//! there is no path by which an observation can become an axiom.

use serde::{Deserialize, Serialize};

use crate::image::{to_lab, Rgb};

pub const PATCH: usize = 8;
pub const DIM: usize = 8;

/// Descriptor of an 8×8 patch: mean Lab, Lab spread, and gradient energy in four
/// directions. Hand-designed, then clustered — the *clustering* is what is
/// learned.
pub fn descriptor(img: &Rgb, px: usize, py: usize) -> [f32; DIM] {
    let mut mean = [0.0f32; 3];
    let mut sq = [0.0f32; 3];
    let mut gx = 0.0f32;
    let mut gy = 0.0f32;
    let mut count = 0.0f32;
    let lab_at = |x: usize, y: usize| to_lab(img.getf(x.min(img.w - 1), y.min(img.h - 1)));
    for y in 0..PATCH {
        for x in 0..PATCH {
            let l = lab_at(px + x, py + y);
            for k in 0..3 {
                mean[k] += l[k];
                sq[k] += l[k] * l[k];
            }
            let a = lab_at(px + x + 1, py + y);
            let b = lab_at(px + x, py + y + 1);
            gx += (a[0] - l[0]).abs();
            gy += (b[0] - l[0]).abs();
            count += 1.0;
        }
    }
    for k in 0..3 {
        mean[k] /= count;
        sq[k] = (sq[k] / count - mean[k] * mean[k]).max(0.0).sqrt();
    }
    [
        mean[0] / 100.0,
        mean[1] / 100.0,
        mean[2] / 100.0,
        sq[0] / 50.0,
        sq[1] / 50.0,
        sq[2] / 50.0,
        gx / count / 20.0,
        gy / count / 20.0,
    ]
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Encoder {
    pub version: String,
    pub centroids: Vec<[f32; DIM]>,
    /// Number of patches the centroids were fitted on.
    pub trained_on: u64,
    pub iterations: u32,
}

impl Default for Encoder {
    fn default() -> Self {
        Encoder {
            version: "0.0.0".into(),
            centroids: Vec::new(),
            trained_on: 0,
            iterations: 0,
        }
    }
}

fn dist2(a: &[f32; DIM], b: &[f32; DIM]) -> f32 {
    let mut s = 0.0;
    for i in 0..DIM {
        let d = a[i] - b[i];
        s += d * d;
    }
    s
}

impl Encoder {
    /// k-means, run to a fixed iteration count so the result is deterministic for
    /// a given corpus and seed.
    pub fn fit(frames: &[Rgb], k: usize, iterations: u32) -> Encoder {
        let k = k.max(2).min(64);
        let mut samples: Vec<[f32; DIM]> = Vec::new();
        for f in frames {
            let mut y = 0;
            while y + PATCH <= f.h {
                let mut x = 0;
                while x + PATCH <= f.w {
                    samples.push(descriptor(f, x, y));
                    x += PATCH;
                }
                y += PATCH;
            }
        }
        if samples.is_empty() {
            return Encoder::default();
        }
        // Deterministic seeding: spread the initial centroids through the sample
        // list rather than sampling at random.
        let mut centroids: Vec<[f32; DIM]> = (0..k)
            .map(|i| samples[i * samples.len() / k])
            .collect();
        for _ in 0..iterations {
            let mut sums = vec![[0.0f32; DIM]; k];
            let mut counts = vec![0u32; k];
            for s in &samples {
                let mut best = 0usize;
                let mut bd = f32::MAX;
                for (ci, c) in centroids.iter().enumerate() {
                    let d = dist2(s, c);
                    if d < bd {
                        bd = d;
                        best = ci;
                    }
                }
                for i in 0..DIM {
                    sums[best][i] += s[i];
                }
                counts[best] += 1;
            }
            for ci in 0..k {
                if counts[ci] > 0 {
                    for i in 0..DIM {
                        centroids[ci][i] = sums[ci][i] / counts[ci] as f32;
                    }
                }
            }
        }
        Encoder {
            version: "gen0".into(),
            centroids,
            trained_on: samples.len() as u64,
            iterations,
        }
    }

    /// The encoder's response to a patch: a symbol index. `None` before the
    /// encoder has been fitted — an untrained encoder must not pretend to see.
    pub fn code(&self, img: &Rgb, px: usize, py: usize) -> Option<u32> {
        if self.centroids.is_empty() {
            return None;
        }
        let d = descriptor(img, px, py);
        let mut best = 0usize;
        let mut bd = f32::MAX;
        for (i, c) in self.centroids.iter().enumerate() {
            let dd = dist2(&d, c);
            if dd < bd {
                bd = dd;
                best = i;
            }
        }
        Some(best as u32)
    }

    /// A compact histogram of what the encoder thinks it is looking at.
    pub fn histogram(&self, img: &Rgb, cap: usize) -> Vec<(u32, u32)> {
        let mut counts: std::collections::BTreeMap<u32, u32> = std::collections::BTreeMap::new();
        let mut y = 0;
        let mut seen = 0;
        while y + PATCH <= img.h && seen < cap {
            let mut x = 0;
            while x + PATCH <= img.w && seen < cap {
                if let Some(c) = self.code(img, x, y) {
                    *counts.entry(c).or_insert(0) += 1;
                    seen += 1;
                }
                x += PATCH * 2;
            }
            y += PATCH * 2;
        }
        let mut v: Vec<(u32, u32)> = counts.into_iter().collect();
        v.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        v.truncate(8);
        v
    }
}
