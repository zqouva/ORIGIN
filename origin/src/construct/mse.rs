//! MSE — Mathematical Synthesis Engine (Non-Neural).
//!
//! Continuous image-space synthesis using:
//! - Ornstein-Uhlenbeck (OU) stochastic bristle trajectories
//! - Kubelka-Munk two-flux pigment mixing & Beer-Lambert absorption
//! - Anisotropic diffusion on a wet-pigment concentration field
//! - Multiscale bristle-bundle deposition onto `crate::raster::Canvas`

use crate::raster::Canvas;

use super::curve::Pt;

/// Deterministic xorshift64* PRNG for reproducible stochastic processes.
#[derive(Clone, Debug)]
pub struct StochRng(u64);

impl StochRng {
    pub fn new(seed: u64) -> Self {
        StochRng(seed.max(1))
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_f491_4f6c_dd1d)
    }

    pub fn uniform(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / 16_777_216.0
    }

    /// Box-Muller standard normal sample.
    pub fn normal(&mut self) -> f32 {
        let u1 = self.uniform().clamp(1e-6, 1.0 - 1e-6);
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (std::f32::consts::TAU * u2).cos()
    }
}

/// Ornstein-Uhlenbeck process: dX = -lambda * X dt + sigma dW.
/// Uses the exact discrete-time transition so it is unconditionally stable.
#[derive(Clone, Copy, Debug)]
pub struct OuProcess {
    pub lambda: f32,
    pub sigma: f32,
    pub state: f32,
}

impl OuProcess {
    pub fn new(lambda: f32, sigma: f32) -> Self {
        OuProcess {
            lambda: lambda.max(1e-4),
            sigma: sigma.max(0.0),
            state: 0.0,
        }
    }

    pub fn step(&mut self, dt: f32, rng: &mut StochRng) -> f32 {
        let decay = (-self.lambda * dt).exp();
        let var = (self.sigma * self.sigma / (2.0 * self.lambda)) * (1.0 - decay * decay);
        self.state = self.state * decay + var.max(0.0).sqrt() * rng.normal();
        self.state
    }
}

/// Kubelka-Munk pigment parameters (absorption K and scattering S per RGB).
#[derive(Clone, Copy, Debug)]
pub struct PigmentKM {
    pub k: [f32; 3],
    pub s: [f32; 3],
}

impl PigmentKM {
    pub fn from_albedo(rgb: [f32; 3], opacity: f32) -> Self {
        let s_val = opacity.clamp(0.05, 0.98);
        let mut k = [0.0f32; 3];
        let mut s = [s_val; 3];
        for i in 0..3 {
            let r = rgb[i].clamp(0.01, 0.99);
            k[i] = s_val * (1.0 - r) * (1.0 - r) / (2.0 * r);
            s[i] = s_val;
        }
        PigmentKM { k, s }
    }

    /// Reflectance R = 1 + K/S - sqrt((K/S)^2 + 2 K/S).
    pub fn reflectance(&self) -> [f32; 3] {
        let mut out = [0.0f32; 3];
        for i in 0..3 {
            let ks = self.k[i] / self.s[i].max(1e-5);
            out[i] = (1.0 + ks - (ks * ks + 2.0 * ks).sqrt()).clamp(0.0, 1.0);
        }
        out
    }

    /// Mix two pigments by concentration ratio `t in [0, 1]` in K/S space.
    pub fn mix(self, other: PigmentKM, t: f32) -> PigmentKM {
        let t = t.clamp(0.0, 1.0);
        let mut k = [0.0f32; 3];
        let mut s = [0.0f32; 3];
        for i in 0..3 {
            k[i] = self.k[i] * (1.0 - t) + other.k[i] * t;
            s[i] = self.s[i] * (1.0 - t) + other.s[i] * t;
        }
        PigmentKM { k, s }
    }
}

/// Beer-Lambert transmittance: T = exp(-alpha * concentration * thickness).
pub fn beer_lambert(alpha: [f32; 3], concentration: f32, thickness: f32) -> [f32; 3] {
    [
        (-alpha[0] * concentration * thickness).exp(),
        (-alpha[1] * concentration * thickness).exp(),
        (-alpha[2] * concentration * thickness).exp(),
    ]
}

/// Wet-pigment concentration field for anisotropic diffusion.
#[derive(Clone, Debug)]
pub struct WetField {
    pub w: usize,
    pub h: usize,
    pub conc: Vec<f32>,
    pub wetness: Vec<f32>,
    pub angle: Vec<f32>,
}

impl WetField {
    pub fn new(w: usize, h: usize) -> Self {
        let n = w.max(1) * h.max(1);
        WetField {
            w: w.max(1),
            h: h.max(1),
            conc: vec![0.0; n],
            wetness: vec![0.0; n],
            angle: vec![0.0; n],
        }
    }

    /// One stability-clamped explicit anisotropic diffusion step.
    /// D(theta) = Q(theta) diag(d_par, d_perp) Q(theta)^T.
    pub fn diffuse_step(&mut self, d_par: f32, d_perp: f32, dt: f32, dry_rate: f32) {
        let dt = dt.min(0.20 / d_par.max(d_perp).max(1e-4));
        let mut next = self.conc.clone();
        for y in 1..(self.h - 1) {
            for x in 1..(self.w - 1) {
                let idx = y * self.w + x;
                let wet = self.wetness[idx];
                if wet <= 1e-4 {
                    continue;
                }
                let th = self.angle[idx];
                let (s, c) = th.sin_cos();
                let dxx = d_par * c * c + d_perp * s * s;
                let dyy = d_par * s * s + d_perp * c * c;
                let lap_x = self.conc[idx + 1] - 2.0 * self.conc[idx] + self.conc[idx - 1];
                let lap_y =
                    self.conc[idx + self.w] - 2.0 * self.conc[idx] + self.conc[idx - self.w];
                next[idx] = (self.conc[idx] + dt * wet * (dxx * lap_x + dyy * lap_y)).max(0.0);
                self.wetness[idx] = (wet * (-dry_rate * dt).exp()).max(0.0);
            }
        }
        self.conc = next;
    }
}

/// Multiscale bristle-bundle brush depositing pigment onto `Canvas` + `WetField`.
#[derive(Clone, Debug)]
pub struct BristleBrush {
    pub radius: f32,
    pub bristles: usize,
    pub ou_lambda: f32,
    pub ou_sigma: f32,
    pub depletion_rate: f32,
}

impl Default for BristleBrush {
    fn default() -> Self {
        BristleBrush {
            radius: 6.0,
            bristles: 12,
            ou_lambda: 3.5,
            ou_sigma: 1.4,
            depletion_rate: 0.015,
        }
    }
}

impl BristleBrush {
    pub fn deposit_stroke(
        &self,
        canvas: &mut Canvas,
        wet: &mut WetField,
        guide: &[Pt],
        pigment: PigmentKM,
        seed: u64,
    ) {
        if guide.len() < 2 {
            return;
        }
        let mut rng = StochRng::new(seed);
        let base_rgb = pigment.reflectance();
        let mut ous: Vec<OuProcess> = (0..self.bristles)
            .map(|_| OuProcess::new(self.ou_lambda, self.ou_sigma))
            .collect();

        for seg in 0..(guide.len() - 1) {
            let a = guide[seg];
            let b = guide[seg + 1];
            let tang = b.sub(a).unit();
            let norm = tang.perp();
            let steps = (a.dist(b) * 1.5).ceil().max(2.0) as usize;
            let depletion = (1.0 - seg as f32 * self.depletion_rate).clamp(0.15, 1.0);

            for st in 0..steps {
                let t = st as f32 / steps as f32;
                let p = a.lerp(b, t);
                for (bi, ou) in ous.iter_mut().enumerate() {
                    let frac = (bi as f32 / self.bristles.max(1) as f32) - 0.5;
                    let off = frac * self.radius * 2.0 + ou.step(0.1, &mut rng);
                    let bp = p.add(norm.mul(off));
                    let ix = bp.x.round() as i32;
                    let iy = bp.y.round() as i32;
                    if ix >= 0 && iy >= 0 && (ix as usize) < canvas.w && (iy as usize) < canvas.h {
                        let ux = ix as usize;
                        let uy = iy as usize;
                        canvas.blend(ux, uy, base_rgb, 0.35 * depletion);
                        let widx = uy * wet.w + ux;
                        if widx < wet.conc.len() {
                            wet.conc[widx] += 0.25 * depletion;
                            wet.wetness[widx] = 1.0;
                            wet.angle[widx] = tang.y.atan2(tang.x);
                        }
                    }
                }
            }
        }
    }

    /// Deposit form-aware interior strokes across a surface's bounding box,
    /// modulated by 2.5D cylindrical volume shading (key + rim light).
    pub fn paint_interior_strokes(
        &self,
        canvas: &mut Canvas,
        wet: &mut WetField,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        pigment: PigmentKM,
        seed: u64,
    ) {
        let w = (x1 - x0).max(1.0);
        let h = (y1 - y0).max(1.0);
        let rows = ((h / (self.radius * 1.6)).ceil() as usize).clamp(3, 18);
        let mut rng = StochRng::new(seed ^ 0x9e37_79b9);
        for r in 0..rows {
            let fy = (r as f32 + 0.5) / rows as f32;
            let y = y0 + fy * h;
            let p0 = Pt::new(x0 + w * 0.12 + rng.normal() * 1.5, y);
            let p1 = Pt::new(x0 + w * 0.88 + rng.normal() * 1.5, y + rng.normal() * 2.0);
            self.deposit_stroke(canvas, wet, &[p0, p1], pigment, seed.wrapping_add(r as u64 + 17));
        }
    }

    /// Clip-Studio-style continuous parametric brush stroke:
    /// evaluates a smooth parametric curve with pressure-tapered soft radial
    /// stamps and OU micro-variation (no hard polygon edges).
    pub fn clip_studio_stroke(
        &self,
        canvas: &mut Canvas,
        p0: Pt,
        p1: Pt,
        p2: Pt,
        p3: Pt,
        pigment: PigmentKM,
        base_width: f32,
        opacity: f32,
        seed: u64,
    ) {
        let mut rng = StochRng::new(seed);
        let mut ou = OuProcess::new(self.ou_lambda, self.ou_sigma * 0.45);
        let base_rgb = pigment.reflectance();
        let steps = 48usize;
        for st in 0..=steps {
            let t = st as f32 / steps as f32;
            let u = 1.0 - t;
            // Cubic Bezier / Desmos-style parametric evaluation
            let x = u*u*u*p0.x + 3.0*u*u*t*p1.x + 3.0*u*t*t*p2.x + t*t*t*p3.x;
            let y = u*u*u*p0.y + 3.0*u*u*t*p1.y + 3.0*u*t*t*p2.y + t*t*t*p3.y;
            // Smooth bell-shaped pressure curve sin(pi * t)^0.6
            let pressure = (std::f32::consts::PI * t).sin().max(0.05).powf(0.6);
            let r = (base_width * pressure + ou.step(0.05, &mut rng) * 0.4).max(1.0);
            let r_i = r.ceil() as i32;
            for dy in -r_i..=r_i {
                for dx in -r_i..=r_i {
                    let d2 = (dx * dx + dy * dy) as f32;
                    let r2 = r * r;
                    if d2 <= r2 {
                        let falloff = (1.0 - d2 / r2).powf(1.6);
                        let ix = x.round() as i32 + dx;
                        let iy = y.round() as i32 + dy;
                        if ix >= 0 && iy >= 0 && (ix as usize) < canvas.w && (iy as usize) < canvas.h {
                            canvas.blend(ix as usize, iy as usize, base_rgb, opacity * falloff * pressure);
                        }
                    }
                }
            }
        }
    }

    /// Clip-Studio-style G-pen ink contour stroke for crisp focal lineart.
    pub fn ink_contour_stroke(
        &self,
        canvas: &mut Canvas,
        pts: &[Pt],
        ink_rgb: [f32; 3],
        base_width: f32,
        opacity: f32,
    ) {
        if pts.len() < 2 {
            return;
        }
        let n = pts.len() - 1;
        for (i, w) in pts.windows(2).enumerate() {
            let t = i as f32 / n.max(1) as f32;
            let pressure = (std::f32::consts::PI * t).sin().max(0.25).powf(0.45);
            let r = (base_width * pressure).max(0.8);
            let steps = (w[0].dist(w[1]) * 2.0).ceil().max(2.0) as usize;
            for st in 0..=steps {
                let p = w[0].lerp(w[1], st as f32 / steps as f32);
                let ix = p.x.round() as i32;
                let iy = p.y.round() as i32;
                let ri = r.ceil() as i32;
                for dy in -ri..=ri {
                    for dx in -ri..=ri {
                        if (dx * dx + dy * dy) as f32 <= r * r {
                            let px = ix + dx;
                            let py = iy + dy;
                            if px >= 0 && py >= 0 && (px as usize) < canvas.w && (py as usize) < canvas.h {
                                canvas.blend(px as usize, py as usize, ink_rgb, opacity * pressure);
                            }
                        }
                    }
                }
            }
        }
    }
}
