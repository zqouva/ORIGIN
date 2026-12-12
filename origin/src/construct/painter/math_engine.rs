// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: rigorous math engine (catmull-rom, sdfs, structure tensor, kubelka-munk, verlet)
// @purpose: supply exact mathematical primitives for viscera rendering & physics
// @timestamp: 2026-12-12

// [`splines_and_sdfs`]
use crate::construct::curve::Pt;

/// Centripetal Catmull-Rom position at `t in [0, 1]`.
pub fn catmull_rom_pt(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let t2 = t * t;
    let t3 = t2 * t;
    let x = 0.5
        * ((2.0 * p1.x)
            + (-p0.x + p2.x) * t
            + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
            + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
    let y = 0.5
        * ((2.0 * p1.y)
            + (-p0.y + p2.y) * t
            + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
            + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
    Pt::new(x, y)
}

/// Analytic Catmull-Rom tangent at `t in [0, 1]`.
pub fn catmull_rom_tangent(p0: Pt, p1: Pt, p2: Pt, p3: Pt, t: f32) -> Pt {
    let t2 = t * t;
    let dx = 0.5
        * ((-p0.x + p2.x)
            + 2.0 * (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t
            + 3.0 * (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t2);
    let dy = 0.5
        * ((-p0.y + p2.y)
            + 2.0 * (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t
            + 3.0 * (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t2);
    let len = (dx * dx + dy * dy).sqrt().max(1e-6);
    Pt::new(dx / len, dy / len)
}

pub fn sdf_circle(p: Pt, c: Pt, r: f32) -> f32 {
    p.dist(c) - r
}

pub fn sdf_capsule(p: Pt, a: Pt, b: Pt, r: f32) -> f32 {
    let pax = p.x - a.x;
    let pay = p.y - a.y;
    let bax = b.x - a.x;
    let bay = b.y - a.y;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt() - r
}

/// Polynomial smooth-minimum (Inigo Quilez) for organic SDF blending.
pub fn smin_poly(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k.max(1e-5)).clamp(0.0, 1.0);
    b * (1.0 - h) + a * h - k * h * (1.0 - h)
}

// [`physics_and_optics`]
/// 2x2 structure tensor dominant tangent `(tx, ty)` from image gradients `(gx, gy)`.
pub fn coherent_tangent(gx: f32, gy: f32) -> Pt {
    let jxx = gx * gx;
    let jxy = gx * gy;
    let jyy = gy * gy;
    let trace = jxx + jyy;
    let det_term = ((jxx - jyy).powi(2) + 4.0 * jxy * jxy).sqrt();
    let lambda1 = 0.5 * (trace + det_term);
    let vx = lambda1 - jyy;
    let vy = jxy;
    let len = (vx * vx + vy * vy).sqrt().max(1e-6);
    Pt::new(-vy / len, vx / len)
}

/// Bilateral edge-preserving filter weight.
pub fn bilateral_weight(spatial_d2: f32, range_d2: f32, sigma_s: f32, sigma_r: f32) -> f32 {
    (-spatial_d2 / (2.0 * sigma_s * sigma_s).max(1e-6)
        - range_d2 / (2.0 * sigma_r * sigma_r).max(1e-6))
    .exp()
}

/// Verlet cloth/hair integration step.
pub fn verlet_step(pos: Pt, prev: Pt, accel: Pt, damping: f32, dt: f32) -> Pt {
    let vx = (pos.x - prev.x) * damping;
    let vy = (pos.y - prev.y) * damping;
    Pt::new(pos.x + vx + accel.x * dt * dt, pos.y + vy + accel.y * dt * dt)
}
