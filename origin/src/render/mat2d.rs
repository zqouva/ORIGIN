//! Material shading for the 2D composer (generation 1).
//!
//! Generation 0 shaded each shape by blending two flat colours against one
//! Lambert term, which is why every frame read as vector art. This module keeps
//! the same 2D composition — no geometry, no camera, no mesh — but gives each
//! surface an actual material:
//!
//! * albedo is a linear-space colour modulated by procedural texture,
//! * a per-material height field drives a bump normal (grain, pores, weave),
//! * specular response is per material (glaze, brushed metal, matte plaster),
//! * shadows are marched through the same shape field, so they have soft edges
//!   and land on the table instead of being a painted ellipse,
//! * occlusion darkens where shapes crowd each other,
//! * depth of field and aerial haze separate foreground from background,
//! * the frame is rendered in linear light and tone mapped, so highlights roll
//!   off instead of clipping to a flat band.
//!
//! Everything is deterministic: the seed only enters through the hash noise.

use crate::image::Rgb;
use crate::l4;

type V3 = [f32; 3];

#[inline]
fn v3(x: f32, y: f32, z: f32) -> V3 {
    [x, y, z]
}
#[inline]
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
#[inline]
fn scale(a: V3, s: f32) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
#[inline]
fn cmul(a: V3, b: V3) -> V3 {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}
#[inline]
fn mixv(a: V3, b: V3, t: f32) -> V3 {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}
#[inline]
fn srgb_to_linear(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
#[inline]
fn linear_to_srgb(c: f32) -> f32 {
    let c = c.max(0.0);
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

// ------------------------------------------------------------------- noise --

#[inline]
fn hash2(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = seed
        ^ (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

#[inline]
fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn noise2(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor();
    let yi = y.floor();
    let fx = smooth(x - xi);
    let fy = smooth(y - yi);
    let (ix, iy) = (xi as i32, yi as i32);
    let a = hash2(ix, iy, seed);
    let b = hash2(ix + 1, iy, seed);
    let c = hash2(ix, iy + 1, seed);
    let d = hash2(ix + 1, iy + 1, seed);
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}

fn fbm2(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 0.5;
    let mut freq = 1.0;
    let mut norm = 0.0;
    for i in 0..octaves {
        sum += amp * noise2(x * freq, y * freq, seed.wrapping_add(i * 7919));
        norm += amp;
        amp *= 0.5;
        freq *= 2.03;
    }
    sum / norm.max(1e-6)
}

// --------------------------------------------------------------- materials --

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Material {
    Ceramic,
    Wood,
    Skin,
    Hair,
    Fabric,
    Metal,
    Stone,
    Plaster,
    Leaf,
    Glass,
    Window,
    Asphalt,
}

#[derive(Clone, Copy)]
struct Surface {
    /// Albedo multiplier from texture.
    tint: V3,
    /// Height in [-1, 1], used for the bump normal.
    height: f32,
    /// Roughness offset.
    rough: f32,
    /// Radiance added by the surface itself.
    emit: f32,
}

const PLAIN: Surface = Surface {
    tint: [1.0, 1.0, 1.0],
    height: 0.0,
    rough: 0.0,
    emit: 0.0,
};

/// Sample a material at canvas coordinates (u, v), both in 0..1.
fn sample(mat: Material, u: f32, v: f32, seed: u32) -> Surface {
    match mat {
        Material::Ceramic => {
            // Glaze mottling plus a slow vertical gradient, and a fine speckle
            // that catches the light as the normal turns.
            let m = fbm2(u * 14.0, v * 14.0, 2, seed);
            let fine = fbm2(u * 60.0, v * 60.0, 2, seed ^ 0x1111);
            let k = 1.0 - 0.045 * m - 0.025 * fine;
            Surface {
                tint: v3(k, k, k * 1.012),
                height: 0.05 * m + 0.05 * fine,
                rough: 0.05 * m,
                emit: 0.0,
            }
        }
        Material::Wood => {
            // Rings: a warped radial coordinate, then a streak along the grain.
            // Frequencies stay low enough that a 640px frame does not alias them
            // into moire, which is what a per-pixel texture at 120 cycles does.
            let cx = u - 0.5;
            let cy = (v - 0.72) * 2.2;
            let r = (cx * cx + cy * cy).sqrt();
            let warp = fbm2(u * 3.0, v * 3.0, 2, seed);
            let ring = (r * 22.0 + warp * 4.0).sin() * 0.5 + 0.5;
            let grain = fbm2(u * 5.0, v * 42.0, 2, seed ^ 0x51);
            let k = 0.74 + 0.30 * ring.powf(1.5) + 0.08 * grain;
            Surface {
                tint: v3(k, k * 0.96, k * 0.91),
                height: ring * 0.45 + grain * 0.25,
                rough: 0.05 * grain,
                emit: 0.0,
            }
        }
        Material::Skin => {
            let pore = fbm2(u * 90.0, v * 90.0, 2, seed);
            let blush = fbm2(u * 7.0, v * 7.0, 2, seed ^ 0x33);
            Surface {
                tint: v3(
                    1.0 + 0.05 * blush - 0.025 * pore,
                    0.99 + 0.02 * blush - 0.02 * pore,
                    0.96 + 0.01 * blush - 0.015 * pore,
                ),
                height: pore * 0.35,
                rough: 0.02,
                emit: 0.0,
            }
        }
        Material::Hair => {
            let strand = fbm2(u * 30.0, v * 420.0, 3, seed);
            let k = 0.68 + 0.62 * strand;
            Surface {
                tint: v3(k, k * 0.95, k * 0.90),
                height: strand * 0.8,
                rough: 0.10 * strand,
                emit: 0.0,
            }
        }
        Material::Fabric => {
            let weave = (u * 260.0).sin() * (v * 260.0).sin();
            let slub = fbm2(u * 14.0, v * 14.0, 2, seed);
            let k = 0.92 + 0.05 * weave + 0.08 * slub;
            Surface {
                tint: v3(k, k, k),
                height: weave * 0.12,
                rough: 0.03,
                emit: 0.0,
            }
        }
        Material::Metal => {
            let brushed = fbm2(u * 400.0, v * 9.0, 2, seed);
            let scuff = fbm2(u * 3.0, v * 3.0, 2, seed ^ 0x99);
            let k = 0.88 + 0.18 * brushed + 0.10 * scuff;
            Surface {
                tint: v3(k, k, k),
                height: brushed * 0.25,
                rough: 0.06 * brushed,
                emit: 0.0,
            }
        }
        Material::Stone => {
            let g = fbm2(u * 22.0, v * 22.0, 4, seed);
            let crack = 1.0 - (fbm2(u * 60.0, v * 60.0, 2, seed ^ 0x77).abs() * 7.0).min(1.0);
            let k = 0.82 + 0.28 * g - 0.20 * crack;
            Surface {
                tint: v3(k, k, k * 1.02),
                height: g * 0.7 + crack * 0.3,
                rough: 0.05 * g,
                emit: 0.0,
            }
        }
        Material::Plaster => {
            let g = fbm2(u * 40.0, v * 40.0, 2, seed);
            let blotch = fbm2(u * 5.0, v * 5.0, 2, seed ^ 0x22);
            let k = 0.94 + 0.07 * g + 0.04 * blotch;
            Surface {
                tint: v3(k, k, k),
                height: g * 0.4,
                rough: 0.02,
                emit: 0.0,
            }
        }
        Material::Leaf => {
            let s = fbm2(u * 60.0, v * 60.0, 3, seed);
            let vein = (u * 900.0).sin().abs();
            Surface {
                tint: v3(0.80 + 0.30 * s, 0.88 + 0.34 * s - 0.1 * vein, 0.76 + 0.22 * s),
                height: s * 0.6 + vein * 0.2,
                rough: 0.03,
                emit: 0.0,
            }
        }
        Material::Glass => {
            let s = fbm2(u * 4.0, v * 60.0, 2, seed);
            Surface {
                tint: v3(0.85 + 0.2 * s, 0.9 + 0.2 * s, 0.95 + 0.15 * s),
                height: s * 0.15,
                rough: 0.0,
                emit: 0.0,
            }
        }
        Material::Asphalt => {
            let g = fbm2(u * 45.0, v * 45.0, 3, seed);
            let aggregate = noise2(u * 210.0, v * 210.0, seed ^ 0xab);
            let k = 0.55 + 0.45 * g + 0.20 * (aggregate - 0.85).max(0.0);
            Surface {
                tint: v3(k, k, k * 1.04),
                height: g * 0.6 + aggregate * 0.4,
                rough: 0.12 * g,
                emit: 0.0,
            }
        }
        Material::Window => {
            let ux = (u * 34.0).rem_euclid(1.0);
            let vy = (v * 46.0).rem_euclid(1.0);
            let inside = ux > 0.26 && ux < 0.74 && vy > 0.24 && vy < 0.76;
            if inside {
                let lit = hash2((u * 34.0).floor() as i32, (v * 46.0).floor() as i32, seed);
                if lit > 0.45 {
                    return Surface {
                        tint: v3(1.0, 0.90, 0.72),
                        height: 0.0,
                        rough: 0.0,
                        emit: 0.28 + 0.30 * lit,
                    };
                }
                Surface {
                    tint: v3(0.55, 0.58, 0.62),
                    height: 0.0,
                    rough: 0.0,
                    emit: 0.05,
                }
            } else {
                Surface {
                    tint: v3(0.92, 0.92, 0.94),
                    height: 0.05,
                    rough: 0.0,
                    emit: 0.0,
                }
            }
        }
    }
}

/// How a material reflects: roughness, metalness, specular gain.
fn brdf(mat: Material) -> (f32, f32, f32) {
    match mat {
        Material::Ceramic => (0.18, 0.0, 1.15),
        Material::Wood => (0.55, 0.0, 0.45),
        Material::Skin => (0.42, 0.0, 0.55),
        Material::Hair => (0.30, 0.0, 0.75),
        Material::Fabric => (0.85, 0.0, 0.22),
        Material::Metal => (0.22, 0.9, 1.35),
        Material::Stone => (0.72, 0.0, 0.40),
        Material::Plaster => (0.90, 0.0, 0.20),
        Material::Leaf => (0.48, 0.0, 0.55),
        Material::Glass => (0.06, 0.0, 1.8),
        Material::Window => (0.20, 0.0, 0.9),
        Material::Asphalt => (0.68, 0.0, 0.35),
    }
}

// ------------------------------------------------------------------- shapes --

/// Height profile of a part. This is what makes a shape read as a cylinder, a
/// sphere or a flat card, and it is what the bump normal is built from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Profile {
    Flat,
    Dome,
    /// Vertical cylinder: curvature only across x.
    Cylinder,
    /// Horizontal capsule: curvature only across y.
    Roll,
}

struct Part {
    sdf: Box<dyn Fn(f32, f32) -> f32 + Send + Sync>,
    albedo: V3,
    mat: Material,
    profile: Profile,
    /// Depth in 0..1 for depth of field and layering (0 = far).
    z: f32,
    /// Height field amplitude in normalised units.
    lift: f32,
    /// Draw a dark contact line at the silhouette.
    ink: bool,
    emissive: f32,
}

// --------------------------------------------------------------- geometry --

#[inline]
fn sd_ellipse(px: f32, py: f32, cx: f32, cy: f32, rx: f32, ry: f32) -> f32 {
    let qx = (px - cx) / rx.max(1e-4);
    let qy = (py - cy) / ry.max(1e-4);
    (qx * qx + qy * qy).sqrt() - 1.0
}

#[inline]
fn sd_round_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32, r: f32) -> f32 {
    let pax = px - ax;
    let pay = py - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let h = ((pax * bax + pay * bay) / (bax * bax + bay * bay).max(1e-6)).clamp(0.0, 1.0);
    ((pax - bax * h).powi(2) + (pay - bay * h).powi(2)).sqrt() - r
}

fn build(kind: &str, pal: &[V3; 5], seed: u64) -> Vec<Part> {
    let rnd = ((seed % 1000) as f32 / 1000.0 - 0.5) * 0.03;
    let key = kind.split_whitespace().next().unwrap_or(kind);
    let mut p: Vec<Part> = Vec::new();

    match key {
        "mug" | "cup" | "bowl" | "vase" | "bottle" => {
            let cx = 0.47 + rnd;
            let cy = 0.575;
            let rx = 0.135;
            let ry = 0.125;
            let top = cy - ry;
            // Handle first, so the body covers its inner join.
            p.push(Part {
                sdf: Box::new(move |x, y| {
                    // Half sunk into the body, so it reads as attached.
                    let outer = sd_ellipse(x, y, cx + rx * 0.82, cy, rx * 0.46, ry * 0.72);
                    let inner = sd_ellipse(x, y, cx + rx * 0.90, cy, rx * 0.24, ry * 0.44);
                    outer.max(-inner)
                }),
                albedo: pal[1],
                mat: Material::Ceramic,
                profile: Profile::Cylinder,
                z: 0.56,
                lift: 0.55,
                ink: true,
                emissive: 0.0,
            });
            // Body.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, cx, cy, rx, ry, 0.05)),
                albedo: pal[1],
                mat: Material::Ceramic,
                profile: Profile::Cylinder,
                z: 0.50,
                lift: 1.0,
                ink: true,
                emissive: 0.0,
            });
            // Rim: the top surface, seen as an ellipse. Lighter, because it
            // faces the key light.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, top + 0.008, rx * 0.96, 0.026)),
                albedo: mixv(pal[1], pal[4], 0.22),
                mat: Material::Ceramic,
                profile: Profile::Roll,
                z: 0.52,
                lift: 0.5,
                ink: false,
                emissive: 0.0,
            });
            // Interior: dark, because the wall blocks the key light.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, top + 0.014, rx * 0.78, 0.019)),
                albedo: scale(pal[1], 0.20),
                mat: Material::Ceramic,
                profile: Profile::Dome,
                z: 0.54,
                lift: 0.35,
                ink: false,
                emissive: 0.0,
            });
        }
        "portrait" | "face" | "person" | "figure" => {
            let cx = 0.5 + rnd;
            let skin = mixv(pal[3], pal[2], 0.42);
            // Shoulders: a trapezoid that widens towards the bottom and is
            // cropped by the frame, which is what makes a bust read as a bust
            // instead of a ball under a head.
            p.push(Part {
                sdf: Box::new(move |x, y| {
                    let t = ((y - 0.70) / 0.36).clamp(0.0, 1.0);
                    sd_round_box(x, y, cx, 0.88, 0.20 + 0.26 * t, 0.20, 0.06)
                }),
                albedo: mixv(pal[1], pal[0], 0.45),
                mat: Material::Fabric,
                profile: Profile::Dome,
                z: 0.20,
                lift: 0.7,
                ink: true,
                emissive: 0.0,
            });
            // Hair mass, behind the head: it reads as hair because the face
            // covers its lower middle, not because a ring is drawn.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.475, 0.098, 0.120)),
                albedo: [pal[1][0] * 0.16, pal[1][1] * 0.14, pal[1][2] * 0.17],
                mat: Material::Hair,
                profile: Profile::Dome,
                z: 0.40,
                lift: 0.85,
                ink: false,
                emissive: 0.0,
            });
            // Neck, then head over it.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, cx, 0.655, 0.036, 0.060, 0.02)),
                albedo: scale(skin, 0.78),
                mat: Material::Skin,
                profile: Profile::Cylinder,
                z: 0.55,
                lift: 0.5,
                ink: false,
                emissive: 0.0,
            });
            p.push(Part {
                sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, 0.500, 0.076, 0.100)),
                albedo: skin,
                mat: Material::Skin,
                profile: Profile::Dome,
                z: 0.62,
                lift: 1.0,
                ink: true,
                emissive: 0.0,
            });
        }
        "street" | "city" | "house" | "tower" | "bridge" => {
            let mut x = 0.01;
            let mut i = 0;
            while x < 0.99 && i < 7 {
                let wdt = 0.09 + ((i as f32 * 1.7 + rnd).sin().abs()) * 0.10;
                let hgt = 0.16 + ((i as f32 * 2.3).cos().abs()) * 0.34;
                let col = if i % 2 == 0 { pal[3] } else { pal[1] };
                let cx = x + wdt / 2.0;
                p.push(Part {
                    sdf: Box::new(move |px, py| {
                        sd_round_box(px, py, cx, 0.62 - hgt, wdt / 2.0, hgt, 0.004)
                    }),
                    albedo: scale(col, 0.9),
                    mat: Material::Window,
                    profile: Profile::Flat,
                    z: 0.15 + (i as f32) * 0.03,
                    lift: 0.10,
                    ink: true,
                    emissive: 0.0,
                });
                x += wdt + 0.02;
                i += 1;
            }
            p.push(Part {
                sdf: Box::new(move |px, py| sd_segment(px, py, 0.16, 0.60, 0.16, 0.20, 0.005)),
                albedo: v3(0.35, 0.36, 0.38),
                mat: Material::Metal,
                profile: Profile::Cylinder,
                z: 0.72,
                lift: 0.35,
                ink: false,
                emissive: 0.0,
            });
            p.push(Part {
                sdf: Box::new(move |px, py| sd_ellipse(px, py, 0.16, 0.185, 0.022, 0.022)),
                albedo: v3(1.0, 0.82, 0.55),
                mat: Material::Glass,
                profile: Profile::Dome,
                z: 0.74,
                lift: 0.5,
                ink: false,
                emissive: 2.2,
            });
        }
        "room" | "window" | "desk" | "table" | "chair" | "book" | "lamp" => {
            // Full-bleed back wall: a room, not a panel on a gradient.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, 0.5, 0.34, 0.60, 0.40, 0.002)),
                albedo: mixv(scale(pal[0], 1.4), pal[4], 0.35),
                mat: Material::Plaster,
                profile: Profile::Flat,
                z: 0.05,
                lift: 0.04,
                ink: false,
                emissive: 0.0,
            });
            // Desk top, seen slightly from above: a wide slab with thickness.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, 0.50, 0.665, 0.58, 0.055, 0.012)),
                albedo: scale(pal[3], 0.80),
                mat: Material::Wood,
                profile: Profile::Flat,
                z: 0.40,
                lift: 0.12,
                ink: true,
                emissive: 0.0,
            });
            // Lamp: base, stem and shade, standing on the desk.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, 0.24, 0.60, 0.075, 0.010, 0.005)),
                albedo: v3(0.22, 0.22, 0.24),
                mat: Material::Metal,
                profile: Profile::Flat,
                z: 0.55,
                lift: 0.2,
                ink: true,
                emissive: 0.0,
            });
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, 0.24, 0.48, 0.008, 0.13, 0.004)),
                albedo: v3(0.24, 0.24, 0.26),
                mat: Material::Metal,
                profile: Profile::Cylinder,
                z: 0.56,
                lift: 0.6,
                ink: false,
                emissive: 0.0,
            });
            p.push(Part {
                sdf: Box::new(move |x, y| {
                    // Trapezoid shade: wider at the bottom.
                    let t = ((y - 0.28) / 0.13).clamp(0.0, 1.0);
                    let half = 0.055 + 0.055 * t;
                    sd_round_box(x, y, 0.24, 0.345, half, 0.065, 0.01)
                }),
                albedo: mixv(pal[2], pal[4], 0.4),
                mat: Material::Fabric,
                profile: Profile::Dome,
                z: 0.60,
                lift: 0.5,
                ink: true,
                emissive: 0.7,
            });
            // A book on the desk, for scale and a second shadow.
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, 0.62, 0.625, 0.10, 0.022, 0.004)),
                albedo: pal[1],
                mat: Material::Fabric,
                profile: Profile::Flat,
                z: 0.58,
                lift: 0.15,
                ink: true,
                emissive: 0.0,
            });
        }
        "tree" | "flower" | "mountain" | "sea" | "boat" | "fruit" => {
            p.push(Part {
                sdf: Box::new(move |x, y| sd_segment(x, y, 0.5, 0.80, 0.5, 0.46, 0.022)),
                albedo: scale(pal[3], 0.55),
                mat: Material::Wood,
                profile: Profile::Cylinder,
                z: 0.45,
                lift: 0.5,
                ink: true,
                emissive: 0.0,
            });
            for i in 0..5 {
                let a = i as f32 * 1.1 + rnd * 8.0;
                let cx = 0.5 + a.cos() * 0.075;
                let cy = 0.40 + a.sin() * 0.055;
                let r = 0.085 + 0.02 * (i as f32).sin();
                p.push(Part {
                    sdf: Box::new(move |x, y| sd_ellipse(x, y, cx, cy, r * 1.25, r)),
                    albedo: pal[2],
                    mat: Material::Leaf,
                    profile: Profile::Dome,
                    z: 0.55 + i as f32 * 0.02,
                    lift: 0.9,
                    ink: true,
                    emissive: 0.0,
                });
            }
        }
        _ => {
            let cx = 0.5 + rnd;
            p.push(Part {
                sdf: Box::new(move |x, y| sd_round_box(x, y, cx, 0.56, 0.15, 0.15, 0.05)),
                albedo: pal[1],
                mat: Material::Stone,
                profile: Profile::Dome,
                z: 0.55,
                lift: 1.0,
                ink: true,
                emissive: 0.0,
            });
        }
    }
    p
}

// ---------------------------------------------------------------- lighting --

struct Light {
    /// Unit direction towards the key light, in canvas space.
    key: [f32; 2],
    key_col: V3,
    key_gain: f32,
    fill: [f32; 2],
    fill_col: V3,
    fill_gain: f32,
    sky_low: V3,
    sky_high: V3,
}

fn lights(pal: &[V3; 5], temp: f32) -> Light {
    let warm = temp.clamp(-1.0, 1.0);
    Light {
        key: [-0.46 + 0.18 * warm, -0.80],
        key_col: v3(
            1.0 + 0.24 * warm,
            1.0 - 0.02 * warm.abs(),
            1.0 - 0.30 * warm,
        ),
        key_gain: 2.1,
        fill: [0.78, 0.42],
        fill_col: v3(0.55, 0.66, 0.92),
        fill_gain: 0.55,
        sky_low: mixv(scale(pal[3], 0.55), v3(0.40, 0.42, 0.48), 0.5),
        sky_high: mixv(scale(pal[0], 1.0), v3(0.08, 0.11, 0.20), 0.45),
    }
}

fn sky(d: [f32; 2], l: &Light) -> V3 {
    let t = ((d[1] * 0.5 + 0.5).clamp(0.0, 1.0)).powf(0.7);
    let base = mixv(l.sky_low, l.sky_high, t);
    let s = (d[0] * -l.key[0] + d[1] * -l.key[1]).max(0.0);
    add(base, scale(l.key_col, s.powf(5.0) * 0.35))
}

// ----------------------------------------------------------------- shadow --

/// March from (u, v) towards the light through the shape field. Returns
/// visibility in 0..1: soft where the gap is small, zero when something is in
/// the way. This is what gives a shape a real cast shadow.
fn visibility(parts: &[Part], u: f32, v: f32, l: [f32; 2]) -> f32 {
    // A point on a shape is inside that shape's own field, so the shape that
    // the sample sits on must not occlude it. Every other shape may.
    let mut home = Vec::with_capacity(parts.len());
    for part in parts {
        home.push((part.sdf)(u, v) < 0.0);
    }
    let mut res = 1.0f32;
    let mut t = 0.004f32;
    for _ in 0..22 {
        let px = u + l[0] * t;
        let py = v + l[1] * t;
        let mut d = f32::MAX;
        for (i, part) in parts.iter().enumerate() {
            if home[i] {
                continue;
            }
            d = d.min((part.sdf)(px, py));
        }
        if d < 0.0006 {
            return 0.0;
        }
        res = res.min(d / (t * 0.55).max(1e-4) * 0.9);
        t += d.clamp(0.0025, 0.03);
        if t > 0.55 {
            break;
        }
    }
    res.clamp(0.0, 1.0).powf(0.8)
}

/// Distance from a point to the nearest shape. Used for contact occlusion.
fn clearance(parts: &[Part], u: f32, v: f32) -> f32 {
    let mut d = f32::MAX;
    for part in parts {
        d = d.min((part.sdf)(u, v).abs());
    }
    d
}

// ------------------------------------------------------------------ render --

struct Frame<'a> {
    parts: &'a [Part],
    light: &'a Light,
    seed: u32,
    /// Height-field amplitude in pixels, so silhouettes round consistently.
    ///
    /// Precomputed visibility and occlusion grids keep the per-pixel cost down.
    shadow: &'a [f32],
    ao: &'a [f32],
    gw: usize,
    gh: usize,
    ground: Material,
    /// Centre and radii of each part, computed once instead of per pixel.
    bbox: &'a [(f32, f32, f32, f32)],
    /// Part indices sorted far to near.
    order: &'a [usize],
}

#[inline]
fn sample_grid(g: &[f32], gw: usize, gh: usize, u: f32, v: f32) -> f32 {
    let x = (u * gw as f32 - 0.5).clamp(0.0, gw as f32 - 1.0);
    let y = (v * gh as f32 - 0.5).clamp(0.0, gh as f32 - 1.0);
    let (x0, y0) = (x.floor() as usize, y.floor() as usize);
    let (x1, y1) = ((x0 + 1).min(gw - 1), (y0 + 1).min(gh - 1));
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let a = g[y0 * gw + x0] + (g[y0 * gw + x1] - g[y0 * gw + x0]) * fx;
    let b = g[y1 * gw + x0] + (g[y1 * gw + x1] - g[y1 * gw + x0]) * fx;
    a + (b - a) * fy
}

/// Normal of a part's own height field, including the material bump.
fn part_normal(
    part: &Part,
    u: f32,
    v: f32,
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    seed: u32,
) -> V3 {
    let (hu, hv) = match part.profile {
        Profile::Flat => (0.0, 0.0),
        Profile::Dome => {
            let qx = (u - cx) / rx;
            let qy = (v - cy) / ry;
            let k = (1.0 - (qx * qx + qy * qy)).max(1e-4).sqrt();
            (-qx / k, -qy / k)
        }
        Profile::Cylinder => {
            let qx = (u - cx) / rx;
            let k = (1.0 - qx * qx).max(1e-4).sqrt();
            (-qx / k, 0.0)
        }
        Profile::Roll => {
            let qy = (v - cy) / ry;
            let k = (1.0 - qy * qy).max(1e-4).sqrt();
            (0.0, -qy / k)
        }
    };
    // Bump: the material height field's slope, in canvas units.
    let e = 1.5 / 640.0;
    let h0 = sample(part.mat, u, v, seed).height;
    let hx = sample(part.mat, u + e, v, seed).height;
    let hy = sample(part.mat, u, v + e, seed).height;
    // Bump strength stays low: a high-frequency height field at one pixel per
    // sample turns into stipple, not texture.
    let bump = 0.008;
    let n = [
        -(hu * part.lift * 0.55 + (hx - h0) / e * bump),
        -(hv * part.lift * 0.55 + (hy - h0) / e * bump),
        1.0,
    ];
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-6);
    [n[0] / len, n[1] / len, n[2] / len]
}

fn pixel(f: &Frame, x: usize, y: usize, w: usize, h: usize, grid: usize) -> V3 {
    let mut acc = v3(0.0, 0.0, 0.0);
    let n = (grid * grid) as f32;
    for sy in 0..grid {
        for sx in 0..grid {
            let jx = hash2(x as i32 * 7 + sx as i32, y as i32, f.seed ^ 0x1234);
            let jy = hash2(x as i32, y as i32 * 7 + sy as i32, f.seed ^ 0x4321);
            let u = (x as f32 + (sx as f32 + jx) / grid as f32) / w as f32;
            let v = (y as f32 + (sy as f32 + jy) / grid as f32) / h as f32;
            acc = add(acc, shade_at(f, u, v, w, h));
        }
    }
    scale(acc, 1.0 / n)
}

fn shade_at(f: &Frame, u: f32, v: f32, w: usize, h: usize) -> V3 {
    let l = f.light;
    let horizon = 0.68;
    // Background: vertical gradient with a soft key glow, sampled from the sky.
    let mut col = if v < horizon {
        let d = [0.0, 1.0 - v / horizon * 2.0];
        let mut c = sky(d, l);
        let dx = (u - 0.34) * (w as f32 / h as f32);
        let dy = v - 0.30;
        let glow = (-(dx * dx + dy * dy) / 0.30).exp();
        c = add(c, scale(l.key_col, glow * 0.35));
        c
    } else {
        // Floor: wood or stone depending on the scene, shaded by the same light
        // and texture as the objects, so the two belong to one image.
        let d = [0.0, 1.0];
        let base = sky(d, l);
        mixv(base, scale(l.sky_low, 0.7), 0.55)
    };

    // Floor texture, using the ground material chosen by the scene.
    if v >= horizon {
        let t = ((v - horizon) / (1.0 - horizon)).clamp(0.0, 1.0);
        let g = sample(f.ground, u * 1.6, v * 1.2, f.seed);
        let shade_k = 0.55 + 0.45 * (1.0 - t);
        col = cmul(col, cmul(g.tint, v3(shade_k, shade_k, shade_k)));
    }

    // Objects, back to front. The order is by depth, so a nearer part covers a
    // farther one regardless of the order the scene was assembled in.
    let px = 1.0 / w as f32;
    for &pi in f.order {
        let part = &f.parts[pi];
        let d = (part.sdf)(u, v);
        // Anti-aliased coverage: a one-pixel ramp at the silhouette.
        let cover = (-d / (px * 1.1) + 0.5).clamp(0.0, 1.0);
        if cover <= 0.0 {
            continue;
        }
        let (cx, cy, rx, ry) = f.bbox[pi];
        if rx <= 0.0 {
            continue;
        }
        let nrm = part_normal(part, u, v, cx, cy, rx, ry, f.seed);
        let surf = sample(part.mat, u, v, f.seed);
        let (rough, metal, spec_gain) = brdf(part.mat);
        let albedo = cmul(part.albedo, surf.tint);

        let vis = sample_grid(f.shadow, f.gw, f.gh, u, v);
        let ao = sample_grid(f.ao, f.gw, f.gh, u, v);

        // Key direction lifted out of the canvas plane; view is +z.
        let light_vec = [l.key[0], l.key[1], 0.55];
        let ll = (light_vec[0] * light_vec[0]
            + light_vec[1] * light_vec[1]
            + light_vec[2] * light_vec[2])
            .sqrt();
        let ldir = [
            light_vec[0] / ll,
            light_vec[1] / ll,
            light_vec[2] / ll,
        ];
        let ndl = (nrm[0] * ldir[0] + nrm[1] * ldir[1] + nrm[2] * ldir[2]).max(0.0);
        // Half vector between the light and the viewer (0, 0, 1).
        let hv = [ldir[0], ldir[1], ldir[2] + 1.0];
        let hl = (hv[0] * hv[0] + hv[1] * hv[1] + hv[2] * hv[2]).sqrt().max(1e-6);
        let ndh = ((nrm[0] * hv[0] + nrm[1] * hv[1] + nrm[2] * hv[2]) / hl).max(0.0);
        let shininess = (2.0 / (rough * rough + 0.02)).clamp(6.0, 220.0);
        let spec = ndh.powf(shininess) * spec_gain * (0.35 + 0.9 * metal);
        let fres = (1.0 - nrm[2].clamp(0.0, 1.0)).powi(3) * (0.25 + 0.5 * metal);

        let fill_ndl = (nrm[0] * l.fill[0] + nrm[1] * l.fill[1] + nrm[2] * 0.5).max(0.0);
        let ambient = mixv(l.sky_low, l.sky_high, (nrm[1] * 0.5 + 0.5).clamp(0.0, 1.0));

        let key_rad = scale(l.key_col, l.key_gain * ndl * vis);
        let mut c = cmul(albedo, key_rad);
        c = add(c, scale(cmul(albedo, ambient), 0.55 * ao));
        c = add(c, scale(cmul(albedo, l.fill_col), l.fill_gain * fill_ndl * ao * 0.7));
        c = add(c, scale(l.key_col, spec * vis * 0.85));
        c = add(c, cmul(scale(l.key_col, fres * vis * 0.35), albedo));
        c = add(c, scale(albedo, surf.emit * 2.0 + part.emissive));

        // Ink: a dark rim at the silhouette, multiplied into the shaded colour
        // so it follows the material instead of painting a flat black outline.
        if part.ink {
            let band = (1.0 - (-d / (px * 1.7)).clamp(0.0, 1.0)).powf(2.0) * 0.5;
            c = scale(c, 1.0 - band);
        }
        col = mixv(col, c, cover);
    }
    col
}

// --------------------------------------------------------------- post pass --

fn box_blur(src: &[V3], w: usize, h: usize, r: usize) -> Vec<V3> {
    let mut tmp = vec![v3(0.0, 0.0, 0.0); w * h];
    let mut out = vec![v3(0.0, 0.0, 0.0); w * h];
    for y in 0..h {
        for x in 0..w {
            let mut acc = v3(0.0, 0.0, 0.0);
            let mut n = 0.0;
            for d in 0..=(r * 2) {
                let xx = (x as i32 + d as i32 - r as i32).clamp(0, w as i32 - 1) as usize;
                acc = add(acc, src[y * w + xx]);
                n += 1.0;
            }
            tmp[y * w + x] = scale(acc, 1.0 / n);
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = v3(0.0, 0.0, 0.0);
            let mut n = 0.0;
            for d in 0..=(r * 2) {
                let yy = (y as i32 + d as i32 - r as i32).clamp(0, h as i32 - 1) as usize;
                acc = add(acc, tmp[yy * w + x]);
                n += 1.0;
            }
            out[y * w + x] = scale(acc, 1.0 / n);
        }
    }
    out
}

fn tonemap(c: V3) -> V3 {
    let f = |x: f32| {
        let x = x.max(0.0) * 1.08;
        ((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14)).clamp(0.0, 1.0)
    };
    v3(f(c[0]), f(c[1]), f(c[2]))
}

/// Compose a frame with per-material shading.
pub fn compose(
    w: usize,
    h: usize,
    seed: u64,
    pal: &[[f32; 3]; 5],
    kind: &str,
    params: &l4::Params,
    zoom: f32,
    exposure: f32,
    samples: usize,
) -> Rgb {
    let w = w.max(16);
    let h = h.max(16);
    let pal_lin: [V3; 5] = [0, 1, 2, 3, 4].map(|i| {
        v3(
            srgb_to_linear(pal[i][0]),
            srgb_to_linear(pal[i][1]),
            srgb_to_linear(pal[i][2]),
        )
    });
    let parts = build(kind, &pal_lin, seed);
    let light = lights(&pal_lin, params.temp);
    let seed32 = seed as u32 ^ 0x9e37_79b9;
    let key = kind.split_whitespace().next().unwrap_or(kind);
    let ground = match key {
        "street" | "city" | "bridge" => Material::Asphalt,
        "room" | "desk" | "table" | "book" => Material::Wood,
        "mug" | "cup" | "bowl" | "vase" | "bottle" => Material::Wood,
        _ => Material::Stone,
    };

    // Visibility and occlusion grids, at quarter resolution.
    let gw = (w / 4).max(8);
    let gh = (h / 4).max(8);
    let mut shadow = vec![1.0f32; gw * gh];
    let mut ao = vec![1.0f32; gw * gh];
    for gy in 0..gh {
        for gx in 0..gw {
            let u = (gx as f32 + 0.5) / gw as f32;
            let v = (gy as f32 + 0.5) / gh as f32;
            shadow[gy * gw + gx] = visibility(&parts, u, v, light.key);
            let clear = clearance(&parts, u, v);
            ao[gy * gw + gx] = (clear / 0.035).clamp(0.0, 1.0).powf(0.6);
        }
    }

    // Footprint of every part, sampled once. Used for the height profile, so a
    // shape smaller than a pixel cell still gets a normal instead of vanished.
    let mut bbox = vec![(0.0f32, 0.0f32, 0.0f32, 0.0f32); parts.len()];
    let steps = 128;
    for (pi, part) in parts.iter().enumerate() {
        let (mut u0, mut v0, mut u1, mut v1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        for iy in 0..steps {
            for ix in 0..steps {
                let su = ix as f32 / (steps - 1) as f32;
                let sv = iy as f32 / (steps - 1) as f32;
                if (part.sdf)(su, sv) < 0.0 {
                    u0 = u0.min(su);
                    v0 = v0.min(sv);
                    u1 = u1.max(su);
                    v1 = v1.max(sv);
                }
            }
        }
        if u1 > u0 && v1 > v0 {
            bbox[pi] = (
                (u0 + u1) * 0.5,
                (v0 + v1) * 0.5,
                ((u1 - u0) * 0.5).max(0.004),
                ((v1 - v0) * 0.5).max(0.004),
            );
        }
    }

    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by(|a, b| {
        parts[*a]
            .z
            .partial_cmp(&parts[*b].z)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let frame = Frame {
        parts: &parts,
        light: &light,
        seed: seed32,
        shadow: &shadow,
        ao: &ao,
        gw,
        gh,
        ground,
        bbox: &bbox,
        order: &order,
    };

    let grid = samples.clamp(1, 3);
    // Framing: `zoom` tightens the frame, which is how the correction loop
    // reacts to a subject that is too small in shot.
    let zoom_k = (1.0 / zoom.clamp(0.6, 2.2)).clamp(0.55, 1.6);
    let mut buf = vec![v3(0.0, 0.0, 0.0); w * h];
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(4);
    let rows = (h + threads - 1) / threads;
    std::thread::scope(|s| {
        for (ti, chunk) in buf.chunks_mut(rows * w).enumerate() {
            let frame = &frame;
            s.spawn(move || {
                let y0 = ti * rows;
                for (i, line) in chunk.chunks_mut(w).enumerate() {
                    let y = y0 + i;
                    for (x, px) in line.iter_mut().enumerate() {
                        // Canvas coordinates rescaled around the centre by the
                        // zoom factor, before anything samples the shapes.
                        *px = if (zoom_k - 1.0).abs() < 1e-3 {
                            pixel(frame, x, y, w, h, grid)
                        } else {
                            let cx = (x as f32 / w as f32 - 0.5) * zoom_k + 0.5;
                            let cy = (y as f32 / h as f32 - 0.5) * zoom_k + 0.5;
                            shade_at(frame, cx, cy, w, h)
                        };
                    }
                }
            });
        }
    });

    // Bloom from the bright pass, then depth-of-field mixing.
    let blurred = box_blur(&buf, w, h, 3);
    let blurred2 = box_blur(&blurred, w, h, 2);
    let mut out = Rgb::new(w, h);
    let focus = 0.52f32;
    let k = params.contrast.clamp(0.5, 2.5);
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let c = buf[i];
            // Coarse depth cue: the top of the frame is background.
            let v = y as f32 / h as f32;
            let depth = (v * 0.85 + 0.10).clamp(0.0, 1.0);
            let coc = (((depth - focus).abs() - 0.12).max(0.0) * 1.5).clamp(0.0, 0.55);
            let mixed = mixv(c, blurred2[i], coc);
            let bright = tonemap(mixed);
            let glow = scale(blurred[i], 0.04);
            let mut c2 = add(bright, scale(glow, 0.6));
            c2 = tonemap(c2);

            let u = x as f32 / w as f32 - 0.5;
            let vv = y as f32 / h as f32 - 0.5;
            let r = (u * u + vv * vv).sqrt() * 1.6;
            let vig = (1.0 - 0.26 * r * r).clamp(0.58, 1.0);
            let grain = (hash2(x as i32, y as i32, seed32) - 0.5) * params.grain.max(0.0) * 0.10;
            let e = exposure.clamp(0.4, 3.0) * 1.0;
            let mut px = [0.0f32; 3];
            for ch in 0..3 {
                let lin = c2[ch] * vig * e;
                let srgb = linear_to_srgb(lin) + grain;
                px[ch] = ((srgb - 0.5) * k + 0.5).clamp(0.0, 1.0);
            }
            out.setf(x, y, px);
        }
    }
    out
}
