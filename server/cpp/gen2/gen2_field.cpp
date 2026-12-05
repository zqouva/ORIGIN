// ORIGIN Generation 2 — the field layer.
//
// Masks are signed-distance trees over the canvas plane; paint is evaluated at
// the sample point. This file owns: the distance algebra, the paint models, the
// sheet rasteriser (coverage, contour ink, blend modes) and the frame metrics.
//
// There is no z-buffer and no ray. A sheet knows only its own distance field,
// which is also what gives it volume: see `cel_shade`.

#include "gen2.h"

#include <algorithm>
#include <cmath>
#include <cstring>

namespace gen2 {

// ------------------------------------------------------------------ util ---

static inline float clampf(float v, float lo, float hi) {
    return v < lo ? lo : (v > hi ? hi : v);
}
static inline float mixf(float a, float b, float t) { return a + (b - a) * t; }
static inline float smoothstepf(float e0, float e1, float x) {
    const float t = clampf((x - e0) / (e1 - e0 + 1e-9f), 0.0f, 1.0f);
    return t * t * (3.0f - 2.0f * t);
}
static inline float fractf(float v) { return v - std::floor(v); }

// Deterministic value noise. No tables, no RNG state, no allocation.
static inline float hash2(int x, int y) {
    uint32_t h = static_cast<uint32_t>(x) * 374761393u +
                 static_cast<uint32_t>(y) * 668265263u;
    h = (h ^ (h >> 13)) * 1274126177u;
    h ^= h >> 16;
    return static_cast<float>(h & 0xffffffu) / static_cast<float>(0xffffff);
}
static inline float vnoise(float x, float y) {
    const int xi = static_cast<int>(std::floor(x)), yi = static_cast<int>(std::floor(y));
    const float fx = x - xi, fy = y - yi;
    const float ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy);
    const float a = hash2(xi, yi), b = hash2(xi + 1, yi);
    const float c = hash2(xi, yi + 1), d = hash2(xi + 1, yi + 1);
    return mixf(mixf(a, b, ux), mixf(c, d, ux), uy);
}

Rgb from_hex(const std::string &hex) {
    if (hex.size() != 7 || hex[0] != '#') return {0.5f, 0.5f, 0.5f};
    auto nib = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return c - 'a' + 10;
        if (c >= 'A' && c <= 'F') return c - 'A' + 10;
        return 0;
    };
    const int r = nib(hex[1]) * 16 + nib(hex[2]);
    const int g = nib(hex[3]) * 16 + nib(hex[4]);
    const int b = nib(hex[5]) * 16 + nib(hex[6]);
    auto s = [](int v) -> float {
        const float c = static_cast<float>(v) / 255.0f;
        return c <= 0.04045f ? c / 12.92f : std::pow((c + 0.055f) / 1.055f, 2.4f);
    };
    return {s(r), s(g), s(b)};
}

// ----------------------------------------------------------------- masks ---

int Mask::bin(MaskOp op, int a, int b) {
    MaskNode m;
    m.op = op;
    m.l = a;
    m.r = b;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::disk(V2 c, float r) {
    MaskNode m;
    m.op = MaskOp::Disk;
    m.a = c;
    m.r0 = r;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::ellipse(V2 c, float rx, float ry) {
    MaskNode m;
    m.op = MaskOp::Ellipse;
    m.a = c;
    m.r0 = rx;
    m.r1 = ry;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::box(V2 c, V2 half, float corner) {
    MaskNode m;
    m.op = MaskOp::Box;
    m.a = c;
    m.b = half;
    m.r0 = corner;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::capsule(V2 a, V2 b, float r0, float r1) {
    MaskNode m;
    m.op = MaskOp::Capsule;
    m.a = a;
    m.b = b;
    m.r0 = r0;
    m.r1 = r1 > 0 ? r1 : r0;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::poly(const std::vector<V2> &pts) {
    MaskNode m;
    m.op = MaskOp::Polygon;
    m.pts = pts;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::rect(float cx, float cy, float w, float h, float corner) {
    if (corner <= 0) {
        return poly({{cx - w * 0.5f, cy - h * 0.5f},
                     {cx + w * 0.5f, cy - h * 0.5f},
                     {cx + w * 0.5f, cy + h * 0.5f},
                     {cx - w * 0.5f, cy + h * 0.5f}});
    }
    return box({cx, cy}, {w * 0.5f, h * 0.5f}, corner);
}

int Mask::half(V2 a, V2 b) {
    MaskNode m;
    m.op = MaskOp::HalfPlane;
    m.a = a;
    m.b = b;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::smin(int a, int b, float k) {
    MaskNode m;
    m.op = MaskOp::SmoothUnion;
    m.l = a;
    m.r = b;
    m.r0 = k;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::grow(int a, float r) {
    MaskNode m;
    m.op = MaskOp::Offset;
    m.l = a;
    m.r0 = r;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::move(int a, float dx, float dy) {
    MaskNode m;
    m.op = MaskOp::Translate;
    m.l = a;
    m.r0 = dx;
    m.r1 = dy;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::warp(int a, float amp, float freq, float phase) {
    MaskNode m;
    m.op = MaskOp::Warp;
    m.l = a;
    m.r0 = amp;
    m.r1 = freq;
    m.r2 = phase;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::mirror(int a, float axis_x) {
    MaskNode m;
    m.op = MaskOp::Mirror;
    m.l = a;
    m.r0 = axis_x;
    n.push_back(std::move(m));
    // The node just appended becomes the root. A mask built by a chain of
    // calls therefore evaluates to the last composition, and a single
    // primitive is immediately usable without a separate `root =` assignment.
    root = static_cast<int>(n.size()) - 1;
    return root;
}

// ---- Stage 0.5 shaping operators -----------------------------------------
//
// These are the difference between a joint and a tube. A capsule has a circular
// cross-section everywhere; a shoulder does not, a jaw does not, an eyelid does
// not. Shear, twist and an angled half-space let a primitive be shaped
// asymmetrically without leaving the distance-field vocabulary, so evaluation
// stays O(nodes) and the frame stays deterministic.

int Mask::shear(int a, float k) {
    MaskNode m;
    m.op = MaskOp::Shear;
    m.l = a;
    m.r0 = k;
    n.push_back(std::move(m));
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::twist(int a, V2 about, float k) {
    MaskNode m;
    m.op = MaskOp::Twist;
    m.l = a;
    m.a = about;
    m.r0 = k;
    m.r1 = std::max(1.0f, std::fabs(about.y) + 1.0f);
    n.push_back(std::move(m));
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::halfspace(V2 a, V2 nrm) {
    MaskNode m;
    m.op = MaskOp::HalfSpace;
    m.a = a;
    m.b = nrm;
    n.push_back(std::move(m));
    root = static_cast<int>(n.size()) - 1;
    return root;
}

int Mask::sector(V2 c, float r0, float r1, float angle0, float span) {
    MaskNode m;
    m.op = MaskOp::Sector;
    m.a = c;
    m.r0 = r0;
    m.r1 = r1;
    m.s0 = angle0;
    m.r2 = span;
    n.push_back(std::move(m));
    root = static_cast<int>(n.size()) - 1;
    return root;
}

static float seg_dist(V2 p, V2 a, V2 b, float &t) {
    const V2 pa = p - a, ba = b - a;
    const float d2 = dot(ba, ba);
    t = d2 > 1e-12f ? clampf(dot(pa, ba) / d2, 0.0f, 1.0f) : 0.0f;
    return len(pa - ba * t);
}

static float poly_sdf(const std::vector<V2> &pts, V2 p, bool &inside_out) {
    float best = 1e30f;
    bool inside = false;
    const size_t n = pts.size();
    for (size_t i = 0, j = n - 1; i < n; j = i++) {
        const V2 a = pts[j], b = pts[i];
        float t = 0;
        best = std::min(best, seg_dist(p, a, b, t));
        if (((a.y > p.y) != (b.y > p.y)) &&
            (p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y + 1e-20f) + a.x)) {
            inside = !inside;
        }
    }
    inside_out = inside;
    return inside ? -best : best;
}

float Mask::sdf(V2 p) const {
    if (root < 0) return 1e9f;
    // Iterative postfix evaluation with a small explicit stack: mask trees are
    // shallow, and this keeps the hot loop free of recursion overhead.
    struct Frame {
        int idx;
    };
    // Recursive is simpler to read and depth is bounded by construction (< 64).
    struct Eval {
        const std::vector<MaskNode> &n;
        float operator()(int i, V2 q, int depth) const {
            if (i < 0 || depth > 96) return 1e9f;
            const MaskNode &m = n[static_cast<size_t>(i)];
            switch (m.op) {
                case MaskOp::Disk: return len(q - m.a) - m.r0;
                case MaskOp::Ellipse: {
                    const float ex = (q.x - m.a.x) / std::max(m.r0, 1e-4f);
                    const float ey = (q.y - m.a.y) / std::max(m.r1, 1e-4f);
                    return (std::sqrt(ex * ex + ey * ey) - 1.0f) *
                           std::min(m.r0, m.r1);
                }
                case MaskOp::Box: {
                    const float r = std::max(0.0f, m.r0);
                    const float qx = std::fabs(q.x - m.a.x) - (m.b.x - r);
                    const float qy = std::fabs(q.y - m.a.y) - (m.b.y - r);
                    const float ox = std::max(qx, 0.0f), oy = std::max(qy, 0.0f);
                    return std::sqrt(ox * ox + oy * oy) +
                           std::min(std::max(qx, qy), 0.0f) - r;
                }
                case MaskOp::Capsule: {
                    float t = 0;
                    const float d = seg_dist(q, m.a, m.b, t);
                    return d - mixf(m.r0, m.r1, t);
                }
                case MaskOp::Polygon: {
                    bool inside = false;
                    const float d = poly_sdf(m.pts, q, inside);
                    (void)inside;
                    return d;
                }
                case MaskOp::HalfPlane: {
                    const V2 dir = m.b - m.a;
                    const V2 nrm = {dir.y, -dir.x};
                    const float l = len(nrm);
                    if (l < 1e-9f) return 1e9f;
                    return dot(q - m.a, nrm * (1.0f / l));
                }
                case MaskOp::Const: return m.r0;
                case MaskOp::Union:
                    return std::min((*this)(m.l, q, depth + 1),
                                    (*this)(m.r, q, depth + 1));
                case MaskOp::Inter:
                    return std::max((*this)(m.l, q, depth + 1),
                                    (*this)(m.r, q, depth + 1));
                case MaskOp::Sub:
                    return std::max((*this)(m.l, q, depth + 1),
                                    -(*this)(m.r, q, depth + 1));
                case MaskOp::SmoothUnion: {
                    const float a = (*this)(m.l, q, depth + 1);
                    const float b = (*this)(m.r, q, depth + 1);
                    const float k = std::max(m.r0, 1e-3f);
                    const float h = clampf(0.5f + 0.5f * (b - a) / k, 0.0f, 1.0f);
                    return mixf(b, a, h) - k * h * (1.0f - h);
                }
                case MaskOp::Offset:
                    return (*this)(m.l, q, depth + 1) - m.r0;
                case MaskOp::Translate:
                    return (*this)(m.l, {q.x - m.r0, q.y - m.r1}, depth + 1);
                case MaskOp::Warp: {
                    const V2 w = {m.r0 * std::sin(q.y * m.r1 + m.r2),
                                  m.r0 * std::cos(q.x * m.r1 * 1.31f + m.r2)};
                    return (*this)(m.l, q + w, depth + 1);
                }
                case MaskOp::Mirror: {
                    const V2 qq = {2.0f * m.r0 - q.x, q.y};
                    return std::min((*this)(m.l, q, depth + 1),
                                    (*this)(m.l, qq, depth + 1));
                }
                case MaskOp::Shear: {
                    const float k = m.r0;
                    const float inv = 1.0f / std::sqrt(1.0f + k * k);
                    const V2 qq = {q.x - k * (q.y - m.a.y), q.y};
                    return (*this)(m.l, qq, depth + 1) * inv;
                }
                case MaskOp::Twist: {
                    const V2 rel = {q.x - m.a.x, q.y - m.a.y};
                    const float ang = m.r0 * (rel.y / std::max(1.0f, std::fabs(m.r1)));
                    const float c = std::cos(ang), s = std::sin(ang);
                    const V2 qq = {m.a.x + rel.x * c - rel.y * s,
                                   m.a.y + rel.x * s + rel.y * c};
                    return (*this)(m.l, qq, depth + 1);
                }
                case MaskOp::HalfSpace: {
                    const float l = len(m.b);
                    if (l < 1e-9f) return 1e9f;
                    return dot(q - m.a, m.b * (1.0f / l)) / l;
                }
                case MaskOp::Sector: {
                    const V2 rel = q - m.a;
                    const float r = len(rel);
                    const float ang = std::atan2(rel.y, rel.x);
                    float rel_ang = ang - m.s0;
                    while (rel_ang > 3.14159265f) rel_ang -= 6.2831853f;
                    while (rel_ang < -3.14159265f) rel_ang += 6.2831853f;
                    const float d_ring = std::fabs(r - (m.r0 + m.r1) * 0.5f) -
                                         (m.r1 - m.r0) * 0.5f;
                    // Signed distance to the angular wedge, scaled to pixels.
                    const float half = m.r2 * 0.5f;
                    const float d_ang = (std::fabs(rel_ang) - half) * r;
                    return std::max(d_ring, d_ang);
                }
            }
            return 1e9f;
        }
    } ev{this->n};
    return ev(root, p, 0);
}

bool Mask::bounds(V2 &lo, V2 &hi) const {
    struct B {
        const std::vector<MaskNode> &n;
        bool operator()(int i, V2 &lo, V2 &hi, int depth) const {
            if (i < 0 || depth > 96) return false;
            const MaskNode &m = n[static_cast<size_t>(i)];
            switch (m.op) {
                case MaskOp::Disk: {
                    lo = {m.a.x - m.r0, m.a.y - m.r0};
                    hi = {m.a.x + m.r0, m.a.y + m.r0};
                    return true;
                }
                case MaskOp::Ellipse: {
                    lo = {m.a.x - m.r0, m.a.y - m.r1};
                    hi = {m.a.x + m.r0, m.a.y + m.r1};
                    return true;
                }
                case MaskOp::Box: {
                    const float r = std::max(0.0f, m.r0);
                    lo = {m.a.x - m.b.x - r, m.a.y - m.b.y - r};
                    hi = {m.a.x + m.b.x + r, m.a.y + m.b.y + r};
                    return true;
                }
                case MaskOp::Capsule: {
                    const float r = std::max(m.r0, m.r1);
                    lo = {std::min(m.a.x, m.b.x) - r, std::min(m.a.y, m.b.y) - r};
                    hi = {std::max(m.a.x, m.b.x) + r, std::max(m.a.y, m.b.y) + r};
                    return true;
                }
                case MaskOp::Polygon: {
                    if (m.pts.empty()) return false;
                    lo = hi = m.pts[0];
                    for (const V2 &p : m.pts) {
                        lo.x = std::min(lo.x, p.x);
                        lo.y = std::min(lo.y, p.y);
                        hi.x = std::max(hi.x, p.x);
                        hi.y = std::max(hi.y, p.y);
                    }
                    return true;
                }
                case MaskOp::HalfPlane:
                case MaskOp::HalfSpace:
                case MaskOp::Const: return false;
                case MaskOp::Sector: {
                    const float r = m.r1 + 2.0f;
                    lo = {m.a.x - r, m.a.y - r};
                    hi = {m.a.x + r, m.a.y + r};
                    return true;
                }
                case MaskOp::Union:
                case MaskOp::SmoothUnion: {
                    V2 alo, ahi, blo, bhi;
                    const bool a = (*this)(m.l, alo, ahi, depth + 1);
                    const bool b = (*this)(m.r, blo, bhi, depth + 1);
                    if (!a || !b) return false;
                    lo = {std::min(alo.x, blo.x), std::min(alo.y, blo.y)};
                    hi = {std::max(ahi.x, bhi.x), std::max(ahi.y, bhi.y)};
                    if (m.op == MaskOp::SmoothUnion) {
                        const float k = std::max(0.0f, m.r0);
                        lo = {lo.x - k, lo.y - k};
                        hi = {hi.x + k, hi.y + k};
                    }
                    return true;
                }
                case MaskOp::Inter: {
                    V2 alo, ahi, blo, bhi;
                    const bool a = (*this)(m.l, alo, ahi, depth + 1);
                    const bool b = (*this)(m.r, blo, bhi, depth + 1);
                    if (a && b) {
                        lo = {std::max(alo.x, blo.x), std::max(alo.y, blo.y)};
                        hi = {std::min(ahi.x, bhi.x), std::min(ahi.y, bhi.y)};
                        return true;
                    }
                    return a ? (*this)(m.l, lo, hi, depth + 1)
                             : (*this)(m.r, lo, hi, depth + 1);
                }
                case MaskOp::Shear:
                case MaskOp::Twist:
                case MaskOp::Sub:
                case MaskOp::Offset:
                case MaskOp::Warp: {
                    if (!(*this)(m.l, lo, hi, depth + 1)) return false;
                    const float g = (m.op == MaskOp::Offset) ? std::max(0.0f, m.r0)
                                  : (m.op == MaskOp::Warp) ? std::fabs(m.r0)
                                                           : 0.0f;
                    lo = {lo.x - g, lo.y - g};
                    hi = {hi.x + g, hi.y + g};
                    return true;
                }
                case MaskOp::Translate: {
                    if (!(*this)(m.l, lo, hi, depth + 1)) return false;
                    lo = {lo.x + m.r0, lo.y + m.r1};
                    hi = {hi.x + m.r0, hi.y + m.r1};
                    return true;
                }
                case MaskOp::Mirror: {
                    if (!(*this)(m.l, lo, hi, depth + 1)) return false;
                    const float x0 = 2.0f * m.r0 - hi.x, x1 = 2.0f * m.r0 - lo.x;
                    lo.x = std::min(lo.x, x0);
                    hi.x = std::max(hi.x, x1);
                    return true;
                }
            }
            return false;
        }
    } b{this->n};
    return b(root, lo, hi, 0);
}

// ----------------------------------------------------------------- paint ---
//
// Cel shading from the sheet's own distance field. The distance to the
// silhouette is read as a cross-section height:
//
//   t = clamp(-d / inflate, 0, 1)        t=0 at the edge, 1 deep inside
//   h(t) = sqrt(1 - (1-t)^2)             a quarter-round cross-section
//   dh/dt = (1-t) / max(h, eps)          slope, large at the rim
//   n = normalize( (grad d) * dh, 1 )    a normal, from a flat drawing
//
// That is the whole trick that lets a flat cut-out read as a lit volume. It is
// the distance-transform normal map used by sprite tools, applied per sheet.

static Rgb cel_shade(const Paint &p, const Light &L, float d, V2 grad, float inflate,
                     float lightMul, bool smooth) {
    const float t = clampf(-d / std::max(inflate, 1.0f), 0.0f, 1.0f);
    const float h = std::sqrt(std::max(0.0f, 1.0f - (1.0f - t) * (1.0f - t)));
    const float dh = (1.0f - t) / std::max(h, 0.16f);
    const float gl = len(grad);
    V2 g = gl > 1e-5f ? grad * (1.0f / gl) : V2{0, 0};
    float nx = g.x * dh * 0.85f;
    float ny = g.y * dh * 0.85f;
    const float inv = 1.0f / std::sqrt(nx * nx + ny * ny + 1.0f);
    nx *= inv;
    ny *= inv;
    const float nz = inv;

    const V2 ld = L.dir;
    const float ll = std::max(1e-4f, len(ld));
    const float lx = ld.x / ll, ly = ld.y / ll, lz = 0.80f;
    float lam = std::max(0.0f, nx * lx + ny * ly + nz * lz);
    lam *= L.key * lightMul;

    // Rim: surfaces whose normal has turned away from the viewer catch the
    // back light. It is what keeps a silhouette from merging into the ground.
    const float rim = std::pow(1.0f - clampf(nz, 0.0f, 1.0f), 2.0f) * L.rim;

    Rgb base = p.c0;
    Rgb out;
    if (smooth) {
        const float tone = clampf(L.ambient + 0.78f * lam, 0.0f, 1.35f);
        out = scale(base, tone);
    } else {
        const float band = lam > 0.62f ? 1.0f : (lam > 0.26f ? 0.66f : 0.40f);
        out = scale(base, 0.42f + 0.72f * band);
        // Shadows go cool, not just dark: that split is the anime convention.
        out = mix(out, scale(out, 1.05f) * Rgb{0.86f, 0.90f, 1.06f}, (1.0f - band) * 0.35f);
    }
    // Specular on the high side of the round.
    const float spec = smooth ? std::pow(lam, 14.0f) * 0.25f : 0.0f;
    out = mix(out, Rgb{1, 1, 1}, spec);
    out = Rgb{out.r + rim * L.tint.r * 0.6f, out.g + rim * L.tint.g * 0.6f,
              out.b + rim * L.tint.b * 0.6f};
    return out;
}

static Rgb paint_at(const Sheet &s, const Light &L, V2 pos, float d, V2 grad,
                    float lightMul) {
    const Paint &p = s.paint;
    switch (p.kind) {
        case PaintKind::Flat: return p.c0;
        case PaintKind::Ramp: {
            const float ang = p.k0;
            const V2 dir = {std::cos(ang), std::sin(ang)};
            const float extent = std::max(p.k1, 1e-3f);
            const float u = clampf(dot(pos - p.origin, dir) / extent, 0.0f, 1.0f);
            return u < 0.5f ? mix(p.c0, p.c1, u * 2.0f)
                            : mix(p.c1, p.c2, (u - 0.5f) * 2.0f);
        }
        case PaintKind::Cel: {
            const bool smooth = p.k0 > 0.5f;
            return cel_shade(p, L, d, grad, s.inflate, lightMul, smooth);
        }
        case PaintKind::Hatch: {
            const float ang = p.k0;
            const V2 dir = {std::cos(ang), std::sin(ang)};
            const float spacing = std::max(p.k1, 1.5f);
            float u = dot(pos, dir) / spacing;
            u += 0.18f * vnoise(pos.x * 0.03f, pos.y * 0.03f);
            const float sline = std::fabs(fractf(u) - 0.5f) * 2.0f;
            const float cov = 1.0f - smoothstepf(0.42f, 0.92f, sline);
            return mix(p.c0, p.c1, cov);
        }
        case PaintKind::Tone: {
            const float cell = std::max(p.k1, 2.0f);
            const float ang = 0.785398f;
            const float u = (pos.x * std::cos(ang) + pos.y * std::sin(ang)) / cell;
            const float v = (-pos.x * std::sin(ang) + pos.y * std::cos(ang)) / cell;
            const float cx = fractf(u) - 0.5f, cy = fractf(v) - 0.5f;
            const float dark = clampf(p.k2, 0.0f, 1.0f);
            // area = tone  =>  r = cell * sqrt(tone / pi)
            const float r = std::sqrt(dark / 3.14159265f);
            const float dist = std::sqrt(cx * cx + cy * cy);
            const float cov = clampf((r - dist) * cell + 0.5f, 0.0f, 1.0f);
            return mix(p.c1, p.c0, cov);
        }
        case PaintKind::Glow: {
            const float r = std::max(p.k0, 1.0f);
            const float t = clampf(1.0f - len(pos - p.origin) / r, 0.0f, 1.0f);
            const float f = std::pow(t, std::max(p.k1, 0.4f));
            return scale(p.c0, f);
        }
        case PaintKind::Noise: {
            float n = vnoise(pos.x * std::max(p.k0, 0.001f),
                             pos.y * std::max(p.k0, 0.001f));
            if (p.k2 > 0.0f) n = smoothstepf(p.k2, p.k2 + 0.06f, n);
            return mix(p.c0, p.c1, n * clampf(p.k1, 0.0f, 1.0f));
        }
        case PaintKind::Grid: {
            // A repeating aperture field: one expression covers any number of
            // windows, which is why a facade costs two numbers, not a node list.
            const float cw = std::max(p.k0, 4.0f), ch = std::max(p.k1, 4.0f);
            const float mg = clampf(p.k2, 0.04f, 0.45f);
            const float u = pos.x / cw, v = pos.y / ch;
            const float fx = fractf(u), fy = fractf(v);
            if (fx <= mg || fx >= 1.0f - mg || fy <= mg || fy >= 1.0f - mg) return p.c0;
            const int ix = static_cast<int>(std::floor(u));
            const int iy = static_cast<int>(std::floor(v));
            const float lit = hash2(ix * 3 + 7, iy * 5 + 11);
            return lit > 0.55f ? p.c1 : mix(p.c0, p.c1, 0.12f);
        }
    }
    return p.c0;
}

Image canvas(int w, int h) {
    Image img;
    img.w = std::max(1, w);
    img.h = std::max(1, h);
    img.rgb.assign(static_cast<size_t>(img.w) * img.h * 3, 0);
    return img;
}

// ------------------------------------------------------------- rasteriser ---

struct Frame {
    std::vector<float> lin;  // linear RGB, three per pixel
    int w = 0, h = 0;
};

static void composite(Frame &f, int x, int y, Rgb c, float a, Blend mode) {
    if (a <= 0.0f) return;
    float *p = &f.lin[(static_cast<size_t>(y) * f.w + x) * 3];
    a = clampf(a, 0.0f, 1.0f);
    auto blend = [&](float dst, float src) -> float {
        switch (mode) {
            case Blend::Normal: return dst * (1 - a) + src * a;
            case Blend::Multiply: return dst * (1 - a) + dst * src * a;
            case Blend::Screen: return dst * (1 - a) + (1 - (1 - dst) * (1 - src)) * a;
            case Blend::Add: return dst * (1 - a) + std::min(1.0f, dst + src) * a;
        }
        return src;
    };
    p[0] = blend(p[0], c.r);
    p[1] = blend(p[1], c.g);
    p[2] = blend(p[2], c.b);
}

Image render(Scene &scene, int w, int h, Metrics *out) {
    Image img = canvas(w, h);
    Frame f;
    f.w = img.w;
    f.h = img.h;
    f.lin.assign(static_cast<size_t>(f.w) * f.h * 3, 0.0f);
    // Deep neutral ground: a sheet that covers the canvas always overwrites it.
    for (size_t i = 0; i < f.lin.size(); ++i) f.lin[i] = 0.035f;

    std::vector<float> cov_acc(static_cast<size_t>(f.w) * f.h, 0.0f);
    Metrics m;
    m.lights = scene.lights;

    for (const Sheet &s : scene.sheets) {
        if (s.mask.empty()) continue;
        m.sheets++;
        m.nodes += static_cast<int>(s.mask.n.size());

        V2 lo{-1e9f, -1e9f}, hi{1e9f, 1e9f};
        const bool finite = s.mask.bounds(lo, hi);
        int x0 = 0, y0 = 0, x1 = f.w, y1 = f.h;
        if (finite) {
            const float pad = std::max(2.0f, s.feather + s.ink + 2.0f);
            x0 = std::max(0, static_cast<int>(std::floor(lo.x - pad)));
            y0 = std::max(0, static_cast<int>(std::floor(lo.y - pad)));
            x1 = std::min(f.w, static_cast<int>(std::ceil(hi.x + pad)));
            y1 = std::min(f.h, static_cast<int>(std::ceil(hi.y + pad)));
        }
        if (x1 <= x0 || y1 <= y0) continue;

        const int bw = x1 - x0, bh = y1 - y0;
        std::vector<float> d(static_cast<size_t>(bw) * bh);
        for (int y = 0; y < bh; ++y) {
            for (int x = 0; x < bw; ++x) {
                d[static_cast<size_t>(y) * bw + x] =
                    s.mask.sdf({static_cast<float>(x0 + x) + 0.5f,
                                static_cast<float>(y0 + y) + 0.5f});
            }
        }

        // Region texture. The texture field is a *second program* evaluated
        // inside this sheet: folds, tonal planes, fabric grain. It is masked by
        // the sheet's own distance so it cannot spill past the silhouette, and
        // its coordinates are relative to the sheet's origin and scale, so the
        // same texture reads at the same physical size on a big sheet and a
        // small one. This is the difference between a field of one colour and
        // a painted surface.
        const bool textured =
            s.texture_alpha > 0.0f && !s.texture_mask.empty() && s.texture_scale > 0.0f;
        std::vector<float> texnum;          // texture signed distance
        std::vector<float> stamped;         // fraction of the stamp traversed
        if (textured) {
            texnum.resize(static_cast<size_t>(bw) * bh);
            stamped.resize(static_cast<size_t>(bw) * bh, 0.0f);
            // How far along the sheet's shading axis this pixel's entry point
            // is: the texture is anchored to the sheet, not to the canvas.
            for (int y = 0; y < bh; ++y) {
                for (int x = 0; x < bw; ++x) {
                    const V2 pos = {static_cast<float>(x0 + x) + 0.5f,
                                    static_cast<float>(y0 + y) + 0.5f};
                    const V2 local = {(pos.x - s.texture_origin.x) / s.texture_scale,
                                      (pos.y - s.texture_origin.y) / s.texture_scale};
                    texnum[static_cast<size_t>(y) * bw + x] = s.texture_mask.sdf(local);
                    // 0 at the top of the sheet's stamp, 1 at the bottom: the
                    // parameter that lets a fold run down a sleeve instead of
                    // being a doodle in canvas space.
                    stamped[static_cast<size_t>(y) * bw + x] =
                        (static_cast<float>(y) + 0.5f) / static_cast<float>(bh);
                }
            }
        }

        const float aa = std::max(0.75f, 1.0f + s.feather * 0.5f);
        const bool subject = !s.tag.empty() && s.tag[0] == 'S';
        for (int y = 0; y < bh; ++y) {
            for (int x = 0; x < bw; ++x) {
                const size_t i = static_cast<size_t>(y) * bw + x;
                const float dv = d[i];
                const float cov = clampf(0.5f - dv / aa, 0.0f, 1.0f);
                const int px = x0 + x, py = y0 + y;
                const V2 pos = {static_cast<float>(px) + 0.5f,
                                static_cast<float>(py) + 0.5f};

                // Contour ink is drawn on both sides of the edge, so it is
                // composited before the coverage test rejects the pixel.
                //
                // Line quality: before Stage 0.5 the width was one number, so
                // every contour had the same weight everywhere -- the single
                // biggest "drawn by a machine" tell. A drawn line thins where
                // the form tightens (high curvature, i.e. large |grad d|) and
                // thins at the extreme ends of the stroke (the top and bottom
                // of a sheet's bounding box, where a pen lifts). Both are
                // functions of the field already sampled, so the modulation is
                // free of extra lookups and stays deterministic.
                if (s.ink > 0.0f) {
                    const float wdt0 = std::max(0.6f, s.ink);
                    const size_t ti = static_cast<size_t>(y) * bw + x;
                    float wdt = wdt0;
                    if (s.ink_var > 0.0f) {
                        const int xm2 = std::max(0, x - 1), xp2 = std::min(bw - 1, x + 1);
                        const int ym2 = std::max(0, y - 1), yp2 = std::min(bh - 1, y + 1);
                        const float gx = d[static_cast<size_t>(y) * bw + xp2] -
                                         d[static_cast<size_t>(y) * bw + xm2];
                        const float gy2 = d[static_cast<size_t>(yp2) * bw + x] -
                                          d[static_cast<size_t>(ym2) * bw + x];
                        const float curv = clampf(std::sqrt(gx * gx + gy2 * gy2) / 2.0f, 0.0f, 2.0f);
                        // taper: 0.45x at the very ends of the stroke, 1x in the body
                        const float sy = (static_cast<float>(y) + 0.5f) /
                                         static_cast<float>(bh);
                        const float ends = smoothstepf(0.0f, 0.14f, sy) *
                                           smoothstepf(0.0f, 0.14f, 1.0f - sy);
                        const float pressure = 0.62f + 0.38f * curv;
                        wdt = wdt0 * (0.55f + 0.45f * pressure) * (0.5f + 0.5f * ends);
                        wdt = wdt0 * ((1.0f - s.ink_var) + s.ink_var *
                                      ((0.55f + 0.45f * pressure) * (0.5f + 0.5f * ends)));
                        (void)ti;
                    }
                    const float ln = 1.0f - smoothstepf(wdt * 0.5f, wdt * 0.5f + 1.0f,
                                                        std::fabs(dv));
                    if (ln > 0.0f) {
                        composite(f, px, py, s.inkCol, ln * 0.92f * s.alpha,
                                  Blend::Normal);
                    }
                }
                if (cov <= 0.0f) continue;
                if (subject) {
                    float &acc = cov_acc[static_cast<size_t>(py) * f.w + px];
                    acc = std::max(acc, cov);
                }
                // Gradient from the sampled distance buffer, not extra SDF
                // calls: the buffer is already the field at this resolution.
                const int xm = std::max(0, x - 1), xp = std::min(bw - 1, x + 1);
                const int ym = std::max(0, y - 1), yp = std::min(bh - 1, y + 1);
                const V2 grad = {d[static_cast<size_t>(y) * bw + xp] -
                                     d[static_cast<size_t>(y) * bw + xm],
                                 d[static_cast<size_t>(yp) * bw + x] -
                                     d[static_cast<size_t>(ym) * bw + x]};
                Rgb c = paint_at(s, scene.key, pos, dv, grad, s.lightMul);
                composite(f, px, py, c, cov * s.alpha, s.blend);

                if (textured) {
                    const size_t ti = static_cast<size_t>(y) * bw + x;
                    const float td = texnum[ti];
                    const float tcov = clampf(0.5f - td / aa, 0.0f, 1.0f);
                    if (tcov > 0.0f) {
                        // The texture's own paint reads the sheet's distance and
                        // the stamp coordinate, so it can shade with the form.
                        const float tx = stamped[ti];
                        Rgb tc = paint_at(s, scene.key, {tx * 1000.0f, dv}, td, grad,
                                          s.lightMul);
                        composite(f, px, py, tc, tcov * s.texture_alpha * cov * s.alpha,
                                  s.texture_blend);
                    }
                }
            }
        }
    }

    // Colour grade + encode. All of it linear-light except the transfer curve.
    const ArtDirection &art = scene.art;
    const bool mono = art.shade == "manga";
    double sum = 0;
    for (int y = 0; y < f.h; ++y) {
        for (int x = 0; x < f.w; ++x) {
            const size_t i = (static_cast<size_t>(y) * f.w + x) * 3;
            float r = f.lin[i], g = f.lin[i + 1], b = f.lin[i + 2];
            if (art.hasPal) {
                const float l = 0.2126f * r + 0.7152f * g + 0.0722f * b;
                const float u = clampf(l, 0.0f, 1.0f);
                Rgb mapped = u < 0.5f ? mix(art.pal[0], art.pal[1], u * 2.0f)
                                      : mix(art.pal[1], art.pal[2], (u - 0.5f) * 2.0f);
                r = mixf(r, mapped.r, 0.55f);
                g = mixf(g, mapped.g, 0.55f);
                b = mixf(b, mapped.b, 0.55f);
            }
            if (mono) {
                const float l = 0.2126f * r + 0.7152f * g + 0.0722f * b;
                r = g = b = l;
            }
            r *= art.exposure;
            g *= art.exposure;
            b *= art.exposure;
            const float lum = 0.2126f * r + 0.7152f * g + 0.0722f * b;
            r = mixf(lum, r, art.saturation);
            g = mixf(lum, g, art.saturation);
            b = mixf(lum, b, art.saturation);
            r = (r - 0.5f) * art.contrast + 0.5f;
            g = (g - 0.5f) * art.contrast + 0.5f;
            b = (b - 0.5f) * art.contrast + 0.5f;
            // Aerial perspective: distance haze from the top of the frame down.
            if (art.fog > 0.0f) {
                const float t = static_cast<float>(y) / static_cast<float>(f.h);
                const float k = art.fog * (0.35f + 0.65f * t);
                r = mixf(r, 0.62f, k);
                g = mixf(g, 0.66f, k);
                b = mixf(b, 0.74f, k);
            }
            if (art.grain > 0.0f) {
                const float n = hash2(x * 7 + 13, y * 11 + 3) - 0.5f;
                r += n * art.grain;
                g += n * art.grain;
                b += n * art.grain;
            }
            r = clampf(r, 0.0f, 1.0f);
            g = clampf(g, 0.0f, 1.0f);
            b = clampf(b, 0.0f, 1.0f);
            auto enc = [](float c) -> uint8_t {
                c = c <= 0.0031308f ? c * 12.92f : 1.055f * std::pow(c, 1.0f / 2.4f) - 0.055f;
                return static_cast<uint8_t>(clampf(c, 0.0f, 1.0f) * 255.0f + 0.5f);
            };
            img.rgb[i] = enc(r);
            img.rgb[i + 1] = enc(g);
            img.rgb[i + 2] = enc(b);
            sum += 0.2126f * r + 0.7152f * g + 0.0722f * b;
        }
    }
    (void)sum;

    if (out) {
        double acc = 0;
        for (float c : cov_acc) acc += c;
        m.coverage = static_cast<float>(acc /
                                        (static_cast<double>(f.w) * f.h));
        *out = m;
    }
    return img;
}

Metrics measure(const Image &img) {
    Metrics m;
    if (img.rgb.empty()) return m;
    const int w = img.w, h = img.h;
    double sum = 0, sum2 = 0, edges = 0, sat = 0;
    double mx = 0, my = 0, mw = 0;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const size_t i = (static_cast<size_t>(y) * w + x) * 3;
            const float r = img.rgb[i] / 255.0f, g = img.rgb[i + 1] / 255.0f,
                        b = img.rgb[i + 2] / 255.0f;
            const float l = 0.2126f * r + 0.7152f * g + 0.0722f * b;
            sum += l;
            sum2 += l * l;
            if (x > 0 && y > 0) {
                const size_t j = (static_cast<size_t>(y - 1) * w + (x - 1)) * 3;
                const float lj = 0.2126f * img.rgb[j] / 255.0f +
                                 0.7152f * img.rgb[j + 1] / 255.0f +
                                 0.0722f * img.rgb[j + 2] / 255.0f;
                edges += std::fabs(l - lj);
            }
            sat += std::max(r, std::max(g, b)) - std::min(r, std::min(g, b));
            const double wgt = 1.0 + l;
            mx += x * wgt;
            my += y * wgt;
            mw += wgt;
        }
    }
    const double n = static_cast<double>(w) * h;
    const double mean = sum / n;
    const double var = std::max(0.0, sum2 / n - mean * mean);
    m.contrast = static_cast<float>(clampf(static_cast<float>(std::sqrt(var)) / 0.22f,
                                           0.0f, 1.0f));
    m.edge = static_cast<float>(clampf(static_cast<float>(edges / n) / 0.045f, 0.0f, 1.0f));
    m.colorfulness = static_cast<float>(clampf(static_cast<float>(sat / n) / 0.22f, 0.0f, 1.0f));
    if (mw > 0) {
        const double cx = mx / mw / w, cy = my / mw / h;
        const double dx = cx - 0.5, dy = cy - 0.5;
        m.balance = static_cast<float>(clampf(1.0f - static_cast<float>(std::sqrt(dx * dx + dy * dy)) * 2.2f,
                                              0.0f, 1.0f));
    }
    return m;
}

}  // namespace gen2
