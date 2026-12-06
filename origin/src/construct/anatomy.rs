//! Parametric anatomy: skeletons plus width profiles, in abstraction units.
//!
//! This module replaces the old limb construction — a ribbon whose width was
//! linearly interpolated between its two ends — with the mechanism described
//! in `docs/VISCERA-RESEARCH.md` §1.4/§2: a limb is a spine (joint positions
//! from the skeleton) plus a *width profile* `w(t)`, `t ∈ [0, 1]`, defined by
//! control widths at fixed knots and interpolated with a Catmull-Rom spline
//! in 1-D. The contour is the pair of offset curves `spine ± n·w/2` joined at
//! the ends. A deltoid bulge, a forearm taper and a calf are then properties
//! of the profile, not of a new shape stamp, and the same generator serves
//! biped arms, biped legs (via authored contours), quadruped legs and tails.
//!
//! All functions are pure, allocation-light (one Vec per contour) and operate
//! in the caller's local units (head-heights for the biped figure, body units
//! for the quadruped). Provenance: `anatomy.profile/1` — developer-authored
//! prior parameters, not learned values (see docs/VISCERA-RESEARCH.md §5).

/// Sample a width profile defined by `(t, half_width)` knots at `t`.
/// Catmull-Rom in 1-D; knots are clamped at the ends so `t` outside the knot
/// range returns the nearest end width instead of extrapolating.
pub fn profile_at(knots: &[(f32, f32)], t: f32) -> f32 {
    if knots.is_empty() {
        return 0.0;
    }
    if knots.len() == 1 || t <= knots[0].0 {
        return knots[0].1;
    }
    let last = knots[knots.len() - 1];
    if t >= last.0 {
        return last.1;
    }
    let mut i = 0;
    while i + 1 < knots.len() && knots[i + 1].0 < t {
        i += 1;
    }
    let (t1, w1) = knots[i];
    let (t2, w2) = knots[i + 1];
    let span = (t2 - t1).max(1e-6);
    let u = ((t - t1) / span).clamp(0.0, 1.0);
    // Finite-difference tangents (Catmull-Rom), scaled to the segment span.
    let w0 = if i == 0 { w1 } else { knots[i - 1].1 };
    let w3 = if i + 2 < knots.len() { knots[i + 2].1 } else { w2 };
    let m1 = (w2 - w0) * 0.5;
    let m2 = (w3 - w1) * 0.5;
    let u2 = u * u;
    let u3 = u2 * u;
    let h00 = 2.0 * u3 - 3.0 * u2 + 1.0;
    let h10 = u3 - 2.0 * u2 + u;
    let h01 = -2.0 * u3 + 3.0 * u2;
    let h11 = u3 - u2;
    (h00 * w1 + h10 * m1 * span + h01 * w2 + h11 * m2 * span).max(0.0)
}

/// `n` evenly spaced profile samples, `t = 0..=1`.
pub fn sample_profile(knots: &[(f32, f32)], n: usize) -> Vec<f32> {
    if n == 0 {
        return Vec::new();
    }
    if n == 1 {
        return vec![profile_at(knots, 0.0)];
    }
    (0..n)
        .map(|i| profile_at(knots, i as f32 / (n - 1) as f32))
        .collect()
}

/// Closed outline of a limb: offset points along the spine normals, left side
/// forward, right side reversed. `half_widths` has one entry per spine point.
/// Joint normals use averaged tangents so the outline does not pinch at bends.
pub fn limb_outline(spine: &[(f32, f32)], half_widths: &[f32]) -> Vec<(f32, f32)> {
    let n = spine.len().min(half_widths.len());
    if n < 2 {
        return Vec::new();
    }
    let mut left = Vec::with_capacity(n);
    let mut right = Vec::with_capacity(n);
    for i in 0..n {
        let prev = spine[i.saturating_sub(1)];
        let next = spine[(i + 1).min(n - 1)];
        let (dx, dy) = (next.0 - prev.0, next.1 - prev.1);
        let len = (dx * dx + dy * dy).sqrt().max(1e-6);
        // Normal in screen space (y down): rotate tangent by +90°.
        let (nx, ny) = (-dy / len, dx / len);
        let w = half_widths[i];
        left.push((spine[i].0 + nx * w, spine[i].1 + ny * w));
        right.push((spine[i].0 - nx * w, spine[i].1 - ny * w));
    }
    left.extend(right.into_iter().rev());
    left
}

/// Convenience: outline a spine by sampling a width profile at its points.
pub fn profiled_limb(spine: &[(f32, f32)], knots: &[(f32, f32)]) -> Vec<(f32, f32)> {
    let widths = sample_profile(knots, spine.len());
    limb_outline(spine, &widths)
}

/// Half-width profiles, in the caller's local units. Knot positions are the
/// anatomical stations of the segment (0 = proximal joint, 1 = distal joint).
pub mod profile {
    /// Upper arm: deltoid mass just below the shoulder, tapering to the elbow.
    pub const UPPER_ARM: &[(f32, f32)] = &[(0.0, 0.150), (0.22, 0.162), (0.55, 0.128), (1.0, 0.098)];
    /// Forearm: muscle bulge in the proximal third, narrow wrist.
    pub const FOREARM: &[(f32, f32)] = &[(0.0, 0.102), (0.30, 0.092), (0.65, 0.068), (1.0, 0.052)];
    /// Quadruped foreleg: shoulder mass, knee, fine cannon, fetlock flare.
    pub const FRONT_LEG: &[(f32, f32)] = &[(0.0, 0.170), (0.35, 0.115), (0.70, 0.080), (1.0, 0.088)];
    /// Quadruped hind leg stations are authored per joint (thigh is much
    /// heavier than the cannon), so callers pass explicit widths instead.
    pub const TAIL: &[(f32, f32)] = &[(0.0, 0.085), (0.30, 0.105), (0.70, 0.058), (1.0, 0.014)];
    /// Bushy tail (fox/wolf): wide through the middle.
    pub const TAIL_BUSHY: &[(f32, f32)] = &[(0.0, 0.100), (0.25, 0.185), (0.60, 0.150), (1.0, 0.030)];
}

/// Closed hand outline in local units. `dir` is the forearm direction
/// (radians from straight-down, matching `figure::joint`), `len`/`width` are
/// hand length and palm width. The outline is a single contour — wrist, palm
/// sides, tapered fingers with a rounded tip, and a thumb wedge on the
/// medial side (`side` +1 = thumb on the +x local side). Not an ellipse.
pub fn hand_outline(
    wrist: (f32, f32),
    dir: f32,
    len: f32,
    width: f32,
    side: f32,
) -> Vec<(f32, f32)> {
    // Local frame: +y along the hand (distal), +x across.
    let (s, c) = dir.sin_cos();
    let to_world = |across: f32, along: f32| -> (f32, f32) {
        (
            wrist.0 + across * c + along * s,
            wrist.1 - across * s + along * c,
        )
    };
    let w = width * 0.5;
    let pts = [
        (-w, 0.0),
        (-w * 1.04, len * 0.34),
        (-w * 0.88, len * 0.68),
        (-w * 0.52, len * 0.92),
        (0.0, len),              // fingertip
        (w * 0.58, len * 0.90),
        (w * 0.92, len * 0.62),
        (side * w * 1.30, len * 0.44), // thumb wedge
        (side * w * 1.06, len * 0.30),
        (w * 0.96, len * 0.16),
        (w, 0.0),
    ];
    pts.iter().map(|&(a, l)| to_world(a, l)).collect()
}

/// Closed shoe/foot outline (front view, toe pointing outward by `side`).
/// `ankle` is the ankle joint in local units; the sole sits `drop` below it.
/// Points: inner ankle → heel → sole → pointed toe → instep → outer ankle.
pub fn foot_outline(ankle: (f32, f32), side: f32, drop: f32) -> Vec<(f32, f32)> {
    let (ax, ay) = ankle;
    let _sole = ay + drop;
    let rel = [
        (-side * 0.085, 0.05),
        (-side * 0.105, drop * 0.62),
        (-side * 0.080, drop - 0.015),
        (side * 0.055, drop),
        (side * 0.205, drop - 0.020), // toe tip
        (side * 0.165, drop - 0.105),
        (side * 0.095, drop * 0.42),
        (side * 0.085, 0.04),
    ];
    rel.iter().map(|&(dx, dy)| (ax + dx, ay + dy)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_endpoints_match_the_knots() {
        assert!((profile_at(profile::UPPER_ARM, 0.0) - 0.150).abs() < 1e-4);
        assert!((profile_at(profile::UPPER_ARM, 1.0) - 0.098).abs() < 1e-4);
        assert!((profile_at(profile::FOREARM, 1.0) - 0.052).abs() < 1e-4);
    }

    #[test]
    fn the_deltoid_bulge_is_wider_than_both_ends() {
        let mid = profile_at(profile::UPPER_ARM, 0.22);
        assert!(mid > profile_at(profile::UPPER_ARM, 0.0));
        assert!(mid > profile_at(profile::UPPER_ARM, 1.0));
    }

    #[test]
    fn the_wrist_is_narrower_than_the_forearm_bulge() {
        assert!(profile_at(profile::FOREARM, 1.0) < profile_at(profile::FOREARM, 0.30));
    }

    #[test]
    fn a_limb_outline_is_closed_and_symmetric_about_the_spine() {
        let spine = [(0.0, 0.0), (0.1, 1.0), (0.3, 2.0)];
        let out = limb_outline(&spine, &[0.2, 0.15, 0.1]);
        assert_eq!(out.len(), 6);
        // Left/right pairs are mirror images across the spine point.
        for i in 0..3 {
            let l = out[i];
            let r = out[5 - i];
            let mx = (l.0 + r.0) * 0.5;
            let my = (l.1 + r.1) * 0.5;
            assert!((mx - spine[i].0).abs() < 1e-3 && (my - spine[i].1).abs() < 1e-3);
        }
    }

    #[test]
    fn a_hand_is_longer_than_it_is_wide_and_points_along_the_forearm() {
        let pts = hand_outline((0.0, 0.0), 0.0, 0.42, 0.16, 1.0);
        let ys: Vec<f32> = pts.iter().map(|p| p.1).collect();
        let xs: Vec<f32> = pts.iter().map(|p| p.0).collect();
        let hgt = ys.iter().cloned().fold(f32::MIN, f32::max) - ys.iter().cloned().fold(f32::MAX, f32::min);
        let wid = xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
        assert!(hgt > wid, "hand {hgt} x {wid}");
        assert!(hgt > 0.40, "hand reaches its stated length: {hgt}");
    }

    #[test]
    fn a_foot_points_outward() {
        let r = foot_outline((0.0, 0.0), 1.0, 0.40);
        let max_x = r.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        let min_x = r.iter().map(|p| p.0).fold(f32::MAX, f32::min);
        assert!(max_x > 0.19 && min_x < -0.07, "toe out to {max_x}, heel to {min_x}");
        let l = foot_outline((0.0, 0.0), -1.0, 0.40);
        let lmax = l.iter().map(|p| p.0).fold(f32::MIN, f32::max);
        assert!(lmax < 0.11, "left foot mirrors: {lmax}");
    }
}
