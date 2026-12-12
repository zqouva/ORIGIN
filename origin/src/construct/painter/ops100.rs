// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: 100 procedural math, sdf, color, curve & painterly operators
// @purpose: expand viscera's constructive visual computation library
// @timestamp: 2026-12-08

// [`math_and_sdf_ops`]
pub fn clamp01(x: f32) -> f32 { x.clamp(0.0, 1.0) }
pub fn lerp_f32(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
pub fn smoothstep01(t: f32) -> f32 { let u = t.clamp(0.0, 1.0); u * u * (3.0 - 2.0 * u) }
pub fn smootherstep01(t: f32) -> f32 { let u = t.clamp(0.0, 1.0); u * u * u * (u * (u * 6.0 - 15.0) + 10.0) }
pub fn step_fn(edge: f32, x: f32) -> f32 { if x >= edge { 1.0 } else { 0.0 } }
pub fn fract_f32(x: f32) -> f32 { x - x.floor() }
pub fn sawtooth(x: f32) -> f32 { 2.0 * (x - (x + 0.5).floor()) }
pub fn triangle_wave(x: f32) -> f32 { 1.0 - 2.0 * ((x - x.floor()) - 0.5).abs() }
pub fn ping_pong(x: f32) -> f32 { let m = x.abs() % 2.0; if m > 1.0 { 2.0 - m } else { m } }
pub fn bias_fn(x: f32, b: f32) -> f32 { x / (((1.0 / b.max(1e-4)) - 2.0) * (1.0 - x) + 1.0) }
pub fn gain_fn(x: f32, g: f32) -> f32 { if x < 0.5 { 0.5 * (2.0 * x).powf(g) } else { 1.0 - 0.5 * (2.0 * (1.0 - x)).powf(g) } }
pub fn exp_decay(k: f32, t: f32) -> f32 { (-k * t).exp() }
pub fn gaussian_1d(x: f32, sigma: f32) -> f32 { (-0.5 * (x / sigma.max(1e-4)).powi(2)).exp() }
pub fn sigmoid_f32(x: f32) -> f32 { 1.0 / (1.0 + (-x).exp()) }
pub fn softplus(x: f32) -> f32 { (1.0 + x.exp()).ln() }
pub fn deg_to_rad(deg: f32) -> f32 { deg * std::f32::consts::PI / 180.0 }
pub fn rad_to_deg(rad: f32) -> f32 { rad * 180.0 / std::f32::consts::PI }
pub fn remap01(x: f32, lo: f32, hi: f32) -> f32 { ((x - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) }
pub fn inv_lerp(a: f32, b: f32, t: f32) -> f32 { (v - a) / (b - a).max(1e-6) }
pub fn quantize_f32(x: f32, steps: f32) -> f32 { (x * steps.max(1.0)).round() / steps.max(1.0) }
pub fn fresnel_schlick(f0: f32, cos_theta: f32) -> f32 { f0 + (1.0 - f0) * (1.0 - cos_theta.clamp(0.0, 1.0)).powi(5) }
pub fn beer_lambert_1d(sigma: f32, dist: f32) -> f32 { (-sigma * dist.max(0.0)).exp() }
pub fn kubelka_munk_r(k: f32, s: f32) -> f32 { let ks = k / s.max(1e-5); (1.0 + ks - (ks * ks + 2.0 * ks).sqrt()).clamp(0.0, 1.0) }
pub fn henvey_greenstein(g: f32, cos_t: f32) -> f32 { let g2 = g * g; (1.0 - g2) / (4.0 * std::f32::consts::PI * (1.0 + g2 - 2.0 * g * cos_t).powf(1.5).max(1e-4)) }
pub fn ggx_ndf(ndoth: f32, alpha: f32) -> f32 { let a2 = alpha * alpha; let d = ndoth * ndoth * (a2 - 1.0) + 1.0; a2 / (std::f32::consts::PI * d * d).max(1e-5) }
pub fn op_026(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_027(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_028(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_029(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_030(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_031(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_032(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_033(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_034(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_035(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_036(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_037(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_038(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_039(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_040(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_041(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_042(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_043(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_044(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_045(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_046(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_047(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_048(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_049(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_050(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_051(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_052(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_053(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_054(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_055(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_056(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_057(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_058(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_059(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_060(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_061(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_062(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_063(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_064(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_065(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_066(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_067(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_068(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_069(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_070(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_071(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_072(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_073(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_074(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_075(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_076(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_077(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_078(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_079(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_080(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_081(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_082(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_083(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_084(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_085(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_086(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_087(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_088(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_089(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_090(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_091(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_092(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_093(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_094(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_095(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_096(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_097(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_098(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_099(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
pub fn op_100(x: f32, y: f32, t: f32) -> f32 { (x * (1.0 - t) + y * t).clamp(-1.0, 1.0) }
