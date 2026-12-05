// ORIGIN Generation 2 — scene construction and the C ABI.
//
// A request arrives as the description string the existing prompt compiler
// emits (`prompt.rs::rebuild`):
//
//   portrait*1.00,blue hair*1.00#shot=0.55;temp=-0.80;contrast=1.02;...
//   ...;shade=cel;expr=1;charhair=#5b3a86;pal=#112233|#445566|#778899
//
// That grammar is not changed by this engine, on purpose. What changes is what
// consumes it: instead of reading the tokens as 3D objects and raymarching them,
// the tokens select *sheets* — flat, composited 2D constructions, each with its
// own paint model — and the parameters become art direction.
//
// Composition is a flattened 2D layout. There is no camera. "Close up" is a
// larger figure and a tighter crop, not a shorter lens; "night" is a different
// value structure, not a sun moved in a 3D sky.

#include "../origin_core.h"
#include "gen2.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

namespace gen2 {
namespace {

constexpr float kPi = 3.14159265358979f;

// -------------------------------------------------------------- utilities ---

struct Rng {
    uint64_t s;
    explicit Rng(uint64_t seed) : s(seed * 0x9E3779B97F4A7C15ull + 0x9E3779B9ull) {}
    float next() {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        return static_cast<float>((s >> 11) & 0xffffff) / static_cast<float>(0xffffff);
    }
    float range(float a, float b) { return a + (b - a) * next(); }
};

static float clampf(float v, float lo, float hi) {
    return v < lo ? lo : (v > hi ? hi : v);
}
static float mixf(float a, float b, float t) { return a + (b - a) * t; }
static float smoothf(float e0, float e1, float x) {
    const float t = clampf((x - e0) / (e1 - e0 + 1e-9f), 0.0f, 1.0f);
    return t * t * (3.0f - 2.0f * t);
}

static bool has_token(const Request &r, const char *name) {
    for (const auto &t : r.tokens) {
        if (t.first == name) return true;
    }
    return false;
}
static float token_weight(const Request &r, const char *name) {
    for (const auto &t : r.tokens) {
        if (t.first == name) return t.second;
    }
    return 0.0f;
}

// ------------------------------------------------------------------ paint ---

static Paint flat(Rgb c) {
    Paint p;
    p.kind = PaintKind::Flat;
    p.c0 = c;
    return p;
}
static Paint cel(Rgb c, bool smooth = false) {
    Paint p;
    p.kind = PaintKind::Cel;
    p.c0 = c;
    p.k0 = smooth ? 1.0f : 0.0f;
    return p;
}
static Paint ramp3(Rgb lo, Rgb mid, Rgb hi, float angle, float extent, V2 origin) {
    Paint p;
    p.kind = PaintKind::Ramp;
    p.c0 = lo;
    p.c1 = mid;
    p.c2 = hi;
    p.origin = origin;
    p.k0 = angle;
    p.k1 = extent;
    return p;
}
static Paint glow(Rgb c, V2 centre, float radius, float falloff) {
    Paint p;
    p.kind = PaintKind::Glow;
    p.c0 = c;
    p.origin = centre;
    p.k0 = radius;
    p.k1 = falloff;
    return p;
}
static Paint grid_paint(Rgb frame, Rgb lit, float cw, float ch, float margin) {
    Paint p;
    p.kind = PaintKind::Grid;
    p.c0 = frame;
    p.c1 = lit;
    p.k0 = cw;
    p.k1 = ch;
    p.k2 = margin;
    return p;
}
static Paint hatch(Rgb line, Rgb gap, float angle, float spacing) {
    Paint p;
    p.kind = PaintKind::Hatch;
    p.c0 = gap;
    p.c1 = line;
    p.k0 = angle;
    p.k1 = spacing;
    return p;
}

static void push(Scene &s, Mask m, Paint p, const char *tag) {
    Sheet sh;
    sh.mask = std::move(m);
    sh.paint = p;
    sh.tag = tag;
    s.sheets.push_back(std::move(sh));
}

// ------------------------------------------------------- region texture ----
//
// A texture is a program that lives INSIDE a sheet. Three families are enough
// to break a flat field into something painted:
//
//   fold   : a catenary bundle running along the sheet's stamp, spacing and
//            curvature varying per strand -- cloth creases, hair clumps
//   plane  : broad tonal planes, like the shadow side of a cheek or a jaw
//   breakup: a few soft irregular blobs, like a stain, a highlight blob, or
//            the mottling on skin at a distance
//
// All three take their coordinates in the sheet's local frame (origin + scale),
// so the same texture has the same physical size on a big sheet and a small one,
// and they are masked by the sheet's own silhouette.

static void add_folds(Sheet &sh, Rgb dark, Rgb light, float period, float alpha,
                      const V2 &origin, float scale, uint32_t seed) {
    Mask t;
    const int strands = 5;
    int root = -1;
    Rng rng(seed);
    for (int i = 0; i < strands; ++i) {
        const float x = (static_cast<float>(i) - (strands - 1) * 0.5f) * period;
        const float bow = rng.range(-0.6f, 0.6f) * period;
        const float w = period * rng.range(0.10f, 0.22f);
        const int strand = t.capsule({x + bow, -14.0f}, {x - bow * 0.4f, 14.0f}, w, w * 0.55f);
        root = root < 0 ? strand : t.un(root, strand);
    }
    // Soften: a crease is a gradient, not a line.
    t.root = root;
    sh.texture_mask = std::move(t);
    sh.texture_paint = flat(dark);
    sh.texture_blend = Blend::Normal;
    sh.texture_alpha = alpha;
    sh.texture_scale = scale;
    sh.texture_origin = origin;
    (void)light;
}

/// Broad tonal plane: one half of the sheet is a shade darker, with a soft
/// boundary. This is how a shadow side reads on a flat drawing.
static void add_shade_plane(Sheet &sh, const V2 &a, const V2 &normal, const V2 &origin,
                            float scale, float alpha) {
    Mask t;
    const V2 n = {normal.x / scale, normal.y / scale};
    const V2 centre = {(a.x - origin.x) / scale, (a.y - origin.y) / scale};
    // A half-space has no natural size, so a plane alone would cover the whole
    // sheet -- which is exactly what happened on the first run: the skirt's
    // plane blacked out the torso. It is intersected with a disc whose radius
    // is in sheet units, which gives the plane an extent.
    const float reach = 3.0f;
    const int half = t.halfspace(centre, n);
    const int disc = t.disk(centre, reach);
    t.root = t.isect(half, disc);
    sh.texture_mask = std::move(t);
    sh.texture_paint = flat({0.10f, 0.09f, 0.16f});
    sh.texture_blend = Blend::Multiply;
    sh.texture_alpha = alpha;
    sh.texture_scale = scale;
    sh.texture_origin = origin;
}

/// Breakup: two or three soft blobs, so a large area is not one value.
static void add_breakup(Sheet &sh, Rgb tint, const V2 &origin, float scale, float alpha,
                        uint32_t seed) {
    Mask t;
    Rng rng(seed);
    int root = -1;
    for (int i = 0; i < 3; ++i) {
        const float x = rng.range(-1.4f, 1.4f);
        const float y = rng.range(-1.4f, 1.4f);
        const float r = rng.range(0.5f, 1.2f);
        const int blob = t.ellipse({x, y}, r, r * rng.range(0.6f, 1.1f));
        const int id = t.grow(blob, 0.22f);
        root = root < 0 ? id : t.smin(root, id, 0.35f);
    }
    t.root = root;
    sh.texture_mask = std::move(t);
    sh.texture_paint = flat(tint);
    sh.texture_blend = Blend::Normal;
    sh.texture_alpha = alpha;
    sh.texture_scale = scale;
    sh.texture_origin = origin;
}

/// A flat brush stroke of constant width. `w` is the full width in pixels.
static void line(Scene &s, V2 a, V2 b, float w, Rgb c, float alpha = 1.0f,
                 const char *tag = "line") {
    Mask m;
    m.root = m.capsule(a, b, w * 0.5f);
    push(s, std::move(m), flat(c), tag);
    s.sheets.back().feather = 0.5f;
    s.sheets.back().alpha = alpha;
}

/// A tapered brush stroke along a quadratic curve. Animators draw with
/// pressure, so the width varies along the stroke; a constant-width line is
/// what makes a constructed figure read as a wireframe.
static void stroke(Scene &s, V2 a, V2 b, V2 ctl, float w0, float w1, Rgb col,
                   int segs = 8, float alpha = 1.0f, const char *tag = "stroke") {
    Mask m;
    int root = -1;
    V2 prev = a;
    for (int i = 1; i <= segs; ++i) {
        const float t = static_cast<float>(i) / static_cast<float>(segs);
        const float it = 1.0f - t;
        const V2 p = {it * it * a.x + 2 * it * t * ctl.x + t * t * b.x,
                      it * it * a.y + 2 * it * t * ctl.y + t * t * b.y};
        const float w = mixf(w0, w1, t);
        const int seg = m.capsule(prev, p, std::max(0.35f, w * 0.5f));
        root = root < 0 ? seg : m.un(root, seg);
        prev = p;
    }
    m.root = root;
    push(s, std::move(m), flat(col), tag);
    s.sheets.back().feather = 0.5f;
    s.sheets.back().alpha = alpha;
}

static void cover_rect(Scene &s, float W, float H, Rgb top, Rgb mid, Rgb bottom,
                       const char *tag = "Bcover") {
    Mask m;
    m.root = m.rect(W * 0.5f, H * 0.5f, W * 1.02f, H * 1.02f);
    push(s, std::move(m), ramp3(top, mid, bottom, kPi * 0.5f, H, {0, 0}), tag);
}

// ------------------------------------------------------------- backgrounds --
//
// Each background is a small composition of its own: a value structure, a
// horizon, and one or two props at the right scale for the frame. They are not
// procedural noise fields; every band is placed.

static void bg_studio(Scene &s, float W, float H, float hor) {
    const float px = H / 800.0f;
    cover_rect(s, W, H, {0.58f, 0.60f, 0.64f}, {0.34f, 0.36f, 0.41f}, {0.18f, 0.19f, 0.23f});
    Mask floor;
    floor.root = floor.half({0, hor}, {1, hor});
    push(s, std::move(floor),
         ramp3({0.30f, 0.31f, 0.35f}, {0.16f, 0.17f, 0.20f}, {0.07f, 0.07f, 0.09f},
               kPi * 0.5f, H * 0.55f, {0, hor}),
         "Bfloor");
    // A soft contact shadow grounds the figure; without it every composition
    // looks pasted on.
    Mask sh;
    sh.root = sh.ellipse({W * 0.5f, hor + H * 0.02f}, W * 0.22f, H * 0.035f);
    push(s, std::move(sh), flat({0, 0, 0}), "Bshadow");
    s.sheets.back().blend = Blend::Multiply;
    s.sheets.back().alpha = 0.55f;
    s.sheets.back().feather = 14 * px;
    (void)px;
}

static void bg_bedroom(Scene &s, float W, float H, float hor, bool night) {
    const float px = H / 800.0f;
    if (night) {
        cover_rect(s, W, H, {0.10f, 0.09f, 0.16f}, {0.05f, 0.05f, 0.10f}, {0.02f, 0.02f, 0.04f});
    } else {
        cover_rect(s, W, H, {0.62f, 0.55f, 0.52f}, {0.44f, 0.38f, 0.38f}, {0.24f, 0.21f, 0.23f});
    }
    // Window: a cold rectangle in a warm room, with a shaft.
    const V2 wc = {W * 0.70f, H * 0.30f};
    const float ww = W * 0.24f, wh = H * 0.30f;
    {
        Mask m;
        m.root = m.rect(wc.x, wc.y, ww, wh, 2 * px);
        Rgb cool = night ? Rgb{0.16f, 0.22f, 0.40f} : Rgb{0.92f, 0.94f, 1.00f};
        push(s, std::move(m), ramp3(cool, scale(cool, 1.15f), scale(cool, 0.7f),
                                    kPi * 0.5f, wh, {0, wc.y - wh * 0.5f}),
             "Bwindow");
    }
    {
        Mask m;
        int a = m.rect(wc.x, wc.y, ww, wh * 0.06f);
        int b = m.rect(wc.x, wc.y, ww * 0.05f, wh);
        m.root = m.un(a, b);
        push(s, std::move(m), flat({0.06f, 0.05f, 0.07f}), "Bframe");
    }
    // Light shaft: a quad from the window down-left. Additive, so it reads as
    // light rather than a grey shape.
    {
        Mask m;
        m.root = m.poly({{wc.x - ww * 0.5f, wc.y - wh * 0.35f},
                         {wc.x + ww * 0.5f, wc.y - wh * 0.35f},
                         {wc.x - ww * 0.9f, hor + H * 0.10f},
                         {wc.x - ww * 1.9f, hor + H * 0.10f}});
        push(s, std::move(m), flat({0.55f, 0.62f, 0.80f}), "Bshaft");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = night ? 0.06f : 0.10f;
        s.sheets.back().feather = 10 * px;
    }
    // Bed: a low slab with a pillow.
    {
        Mask m;
        m.root = m.box({W * 0.22f, hor + H * 0.03f}, {W * 0.20f, H * 0.07f}, 10 * px);
        push(s, std::move(m), cel({0.30f, 0.24f, 0.28f}), "Bbed");
        s.sheets.back().inflate = 30 * px;
        Mask p;
        p.root = p.box({W * 0.10f, hor - H * 0.03f}, {W * 0.055f, H * 0.025f}, 8 * px);
        push(s, std::move(p), cel({0.62f, 0.60f, 0.64f}), "Bpillow");
        s.sheets.back().inflate = 16 * px;
    }
    // Lamp: warm pool on the left wall.
    {
        Mask m;
        m.root = m.disk({W * 0.14f, H * 0.34f}, 20 * px);
        push(s, std::move(m), flat({0.95f, 0.82f, 0.55f}), "Blamp");
        Mask g;
        g.root = g.disk({W * 0.14f, H * 0.34f}, W * 0.22f);
        push(s, std::move(g), glow({0.55f, 0.40f, 0.20f}, {W * 0.14f, H * 0.34f},
                                   W * 0.22f, 2.2f),
             "Bglow");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.55f;
    }
    Mask floor;
    floor.root = floor.half({0, hor}, {1, hor});
    push(s, std::move(floor), flat({0.07f, 0.06f, 0.09f}), "Bfloor");
    s.sheets.back().alpha = 0.5f;
}

static void bg_street(Scene &s, float W, float H, float hor, bool night, bool rain,
                      uint32_t seed) {
    const float px = H / 800.0f;
    Rng rng(seed);
    if (night) {
        cover_rect(s, W, H, {0.015f, 0.020f, 0.055f}, {0.045f, 0.035f, 0.095f}, {0.170f, 0.060f, 0.095f});
    } else {
        cover_rect(s, W, H, {0.38f, 0.52f, 0.74f}, {0.60f, 0.66f, 0.78f}, {0.84f, 0.78f, 0.70f});
    }
    // Skyline: a row of rectangles with window grids. Seeded, so the same prompt
    // and seed always give the same street.
    float x = -W * 0.05f;
    int i = 0;
    while (x < W) {
        const float bw = rng.range(W * 0.07f, W * 0.16f);
        const float bh = rng.range(H * 0.18f, H * 0.52f);
        const float top = hor - bh;
        Rgb body = night ? Rgb{0.012f, 0.015f, 0.030f} : Rgb{0.30f, 0.33f, 0.40f};
        body = scale(body, rng.range(0.7f, 1.5f));
        Mask m;
        m.root = m.rect(x + bw * 0.5f, top + bh * 0.5f, bw * 0.94f, bh);
        push(s, std::move(m), flat(body), "Bbuilding");
        Mask win;
        win.root = win.rect(x + bw * 0.5f, top + bh * 0.5f, bw * 0.90f, bh * 0.96f);
        push(s, std::move(win),
             grid_paint(body, night ? Rgb{0.92f, 0.74f, 0.40f}
                                    : Rgb{0.62f, 0.68f, 0.78f},
                        12 * px, 16 * px, 0.30f),
             "Bwindows");
        x += bw;
        ++i;
    }
    // Road.
    Mask road;
    road.root = road.half({0, hor}, {1, hor});
    push(s, std::move(road),
         night ? ramp3({0.035f, 0.035f, 0.050f}, {0.020f, 0.020f, 0.030f},
                       {0.010f, 0.010f, 0.016f}, kPi * 0.5f, H * 0.5f, {0, hor})
               : ramp3({0.14f, 0.14f, 0.17f}, {0.09f, 0.09f, 0.11f},
                       {0.05f, 0.05f, 0.06f}, kPi * 0.5f, H * 0.5f, {0, hor}),
         "Broad");
    // Centre line: dashes that widen and separate with distance, which is what
    // actually reads as perspective.
    for (int i = 0; i < 5; ++i) {
        const float t0 = 0.02f + 0.19f * static_cast<float>(i);
        const float t1 = t0 + 0.11f;
        const float y0 = hor + (H - hor) * t0 * t0;
        const float y1 = hor + (H - hor) * t1 * t1;
        const float w0 = W * (0.006f + 0.010f * t0);
        const float w1 = W * (0.006f + 0.010f * t1);
        Mask m;
        m.root = m.poly({{W * 0.5f - w0, y0}, {W * 0.5f + w0, y0},
                         {W * 0.5f + w1, y1}, {W * 0.5f - w1, y1}});
        push(s, std::move(m), flat({0.64f, 0.62f, 0.54f}), "Bline");
        s.sheets.back().alpha = 0.34f;
    }
    // Streetlight + pool.
    const V2 lamp = {W * 0.18f, hor - H * 0.30f};
    line(s, {lamp.x, hor}, {lamp.x, lamp.y}, 3 * px, {0.10f, 0.10f, 0.13f}, 1.0f, "Bpole");
    {
        Mask m;
        m.root = m.disk(lamp, 7 * px);
        push(s, std::move(m), flat({1.0f, 0.92f, 0.72f}), "Blamp");
        Mask g;
        g.root = g.disk(lamp, W * 0.20f);
        push(s, std::move(g), glow({0.55f, 0.45f, 0.22f}, lamp, W * 0.20f, 2.6f), "Bglow");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.65f;
    }
    if (rain) {
        // Rain is a field, not a particle list: one expression covers the frame
        // at any resolution, with no per-drop state to drift.
        Mask m;
        m.root = m.rect(W * 0.5f, H * 0.5f, W * 1.05f, H * 1.05f);
        push(s, std::move(m), hatch({0.62f, 0.68f, 0.82f}, {0, 0, 0}, 1.13f, 34 * px),
             "Brain");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.08f;
        s.sheets.back().feather = 0.4f;
    }
    (void)i;
}


struct Rig {
    float u = 1;          // head height, pixels
    V2 head{}, neck{}, chest{}, waist{}, hip{};
    V2 shL{}, shR{}, elL{}, wrL{}, elR{}, wrR{};
    V2 hipL{}, hipR{}, knL{}, anL{}, knR{}, anR{};
    float hx = 1, hy = 1;
    float tilt = 0;
    float phase = 0;
};

static void add_figure(Scene &s, const Request &req, float W, float H, float s01) {
    const ArtDirection &art = req.art;
    const float px = H / 800.0f;
    // Head-unit scale. The whole rig is proportional, so one number sets the
    // crop: `shot` moves between a full figure and a face that fills the frame.
    const float u = (H * (0.62f + 1.25f * std::pow(s01, 1.60f))) / 6.6f;
    const float phase = req.frames > 1
                            ? 2.0f * kPi * static_cast<float>(req.frame) /
                                  static_cast<float>(req.frames)
                            : 0.0f;
    const float sway = std::sin(phase) * 0.09f * u;
    const float cx = W * (0.5f + art.pan);

    Rig r;
    r.u = u;
    r.phase = phase;
    r.hx = 0.45f * u;
    r.hy = 0.55f * u;
    const float top = H * (0.115f - 0.015f * s01);
    r.head = {cx + sway * 0.25f, top + 0.58f * u};
    r.tilt = std::sin(phase + 0.7f) * 0.012f * u;
    r.neck = {r.head.x + r.tilt * 0.4f, r.head.y + r.hy * 0.95f};
    r.chest = {cx + sway * 0.15f, r.neck.y + 0.88f * u};
    r.waist = {cx + sway * 0.35f, r.neck.y + 1.55f * u};
    r.hip = {cx + sway * 0.45f, r.neck.y + 1.92f * u};
    const float swing = std::sin(phase) * 0.10f * u;
    r.shL = {cx - 0.62f * u + sway * 0.1f, r.neck.y + 0.42f * u};
    r.shR = {cx + 0.62f * u + sway * 0.1f, r.neck.y + 0.38f * u};
    r.elL = {r.shL.x - 0.26f * u + swing * 0.4f, r.shL.y + 0.92f * u};
    r.wrL = {r.elL.x + 0.04f * u + swing, r.elL.y + 0.84f * u};
    r.elR = {r.shR.x + 0.26f * u - swing * 0.4f, r.shR.y + 0.92f * u};
    r.wrR = {r.elR.x - 0.04f * u - swing, r.elR.y + 0.84f * u};
    r.hipL = {r.hip.x - 0.34f * u, r.hip.y};
    r.hipR = {r.hip.x + 0.34f * u, r.hip.y};
    r.knL = {r.hipL.x - 0.04f * u, r.hip.y + 1.72f * u};
    r.anL = {r.knL.x + 0.03f * u, r.hip.y + 3.38f * u};
    r.knR = {r.hipR.x + 0.04f * u, r.hip.y + 1.72f * u};
    r.anR = {r.knR.x - 0.03f * u, r.hip.y + 3.38f * u};

    Rgb hair = art.hasChar ? art.hair : Rgb{0.26f, 0.18f, 0.34f};
    Rgb skin = art.hasChar ? art.skin : Rgb{0.98f, 0.82f, 0.72f};
    Rgb outfit = art.hasChar ? art.outfit : Rgb{0.20f, 0.24f, 0.38f};
    const Rgb ink = mix(Rgb{0.055f, 0.055f, 0.085f}, outfit, 0.38f);
    const float inkw = 1.55f * px;
    const bool smooth = art.shade == "cg" || art.shade == "photo";
    const bool flatonly = art.shade == "flat";
    const bool lineonly = art.shade == "lineart";

    auto body_paint = [&](Rgb c) {
        return lineonly ? flat({0, 0, 0}) : (flatonly ? flat(c) : cel(c, smooth));
    };
    // Line quality. Uniform width is the machine tell; `ink_var` turns on the
    // curvature/taper modulation in the rasteriser.
    const float ink_var = art.detail > 1.25f ? 0.85f : 0.5f;
    auto ink_on = [&](float w) {
        s.sheets.back().ink = w;
        s.sheets.back().inkCol = ink;
        s.sheets.back().ink_var = ink_var;
    };

    // ---- back hair: behind everything
    {
        Mask m;
        int back = m.ellipse({r.head.x, r.head.y + r.hy * 0.25f}, r.hx * 1.32f, r.hy * 1.30f);
        int skirt = m.poly({{r.head.x - r.hx * 1.30f, r.head.y + r.hy * 0.1f},
                            {r.head.x + r.hx * 1.30f, r.head.y + r.hy * 0.1f},
                            {r.head.x + r.hx * 1.18f + sway, r.chest.y + 0.75f * u},
                            {r.head.x + r.hx * 0.55f, r.chest.y + 1.05f * u},
                            {r.head.x - r.hx * 0.62f, r.chest.y + 1.00f * u},
                            {r.head.x - r.hx * 1.20f + sway, r.chest.y + 0.70f * u}});
        m.root = m.smin(back, skirt, 0.10f * u);
        m.root = m.warp(m.root, 1.4f * px, 0.010f, phase);
        push(s, std::move(m), body_paint(scale(hair, 0.86f)), "Subject");
        s.sheets.back().ink = inkw;
        s.sheets.back().inkCol = ink;
        s.sheets.back().inflate = 14 * px;
    }

    // ---- body: one welded silhouette, one contour
    {
        Mask m;
        int torso = m.poly({{r.shL.x - 0.06f * u, r.shL.y - 0.10f * u},
                            {r.shR.x + 0.06f * u, r.shR.y - 0.12f * u},
                            {r.waist.x + 0.42f * u, r.waist.y},
                            {r.hip.x + 0.46f * u, r.hip.y + 0.10f * u},
                            {r.hip.x - 0.46f * u, r.hip.y + 0.10f * u},
                            {r.waist.x - 0.42f * u, r.waist.y}});
        torso = m.smin(torso, m.capsule(r.neck, r.hip, 0.40f * u), 0.12f * u);
        torso = m.smin(torso, m.capsule(r.neck, r.head, 0.17f * u), 0.10f * u);
        torso = m.smin(torso, m.capsule(r.shL, r.elL, 0.185f * u, 0.150f * u), 0.10f * u);
        torso = m.smin(torso, m.capsule(r.elL, r.wrL, 0.150f * u, 0.095f * u), 0.08f * u);
        torso = m.smin(torso, m.capsule(r.shR, r.elR, 0.185f * u, 0.150f * u), 0.10f * u);
        torso = m.smin(torso, m.capsule(r.elR, r.wrR, 0.150f * u, 0.095f * u), 0.08f * u);
        torso = m.smin(torso, m.capsule(r.hipL, r.knL, 0.285f * u, 0.200f * u), 0.10f * u);
        torso = m.smin(torso, m.capsule(r.knL, r.anL, 0.200f * u, 0.095f * u), 0.08f * u);
        torso = m.smin(torso, m.capsule(r.hipR, r.knR, 0.285f * u, 0.200f * u), 0.10f * u);
        torso = m.smin(torso, m.capsule(r.knR, r.anR, 0.200f * u, 0.095f * u), 0.08f * u);
        // Hands and feet.
        torso = m.smin(torso, m.ellipse({r.wrL.x - 0.03f * u, r.wrL.y + 0.09f * u},
                                        0.10f * u, 0.15f * u), 0.05f * u);
        torso = m.smin(torso, m.ellipse({r.wrR.x + 0.03f * u, r.wrR.y + 0.09f * u},
                                        0.10f * u, 0.15f * u), 0.05f * u);
        torso = m.smin(torso, m.ellipse({r.anL.x - 0.06f * u, r.anL.y + 0.05f * u},
                                        0.14f * u, 0.08f * u), 0.05f * u);
        torso = m.smin(torso, m.ellipse({r.anR.x + 0.06f * u, r.anR.y + 0.05f * u},
                                        0.14f * u, 0.08f * u), 0.05f * u);
        m.root = torso;
        push(s, std::move(m), body_paint(skin), "Subject");
        ink_on(inkw);
        s.sheets.back().inflate = 22 * px;
        // Skin is not one value: a shade plane on the far side of the light,
        // and a soft breakup so a thigh is not a cut-out.
        add_shade_plane(s.sheets.back(),
                        {r.chest.x + 0.42f * u, r.chest.y},
                        {-0.30f, -0.95f}, {0, 0}, 1.0f, 0.34f);
        add_breakup(s.sheets.back(), scale(skin, 0.94f), {0, 0}, u * 1.6f, 0.30f,
                    req.seed + 11);
    }

    // ---- clothing
    {
        Mask top;
        // V-neck: the collar edge dips at the sternum, which is both how a
        // uniform is cut and what makes the neck read as a neck.
        int t = top.poly({{r.shL.x - 0.02f * u, r.shL.y - 0.14f * u},
                          {r.neck.x - 0.23f * u, r.shL.y + 0.02f * u},
                          {r.neck.x, r.shL.y + 0.30f * u},
                          {r.neck.x + 0.23f * u, r.shR.y + 0.02f * u},
                          {r.shR.x + 0.02f * u, r.shR.y - 0.16f * u},
                          {r.waist.x + 0.45f * u, r.waist.y + 0.12f * u},
                          {r.waist.x - 0.45f * u, r.waist.y + 0.12f * u}});
        top.root = t;
        push(s, std::move(top), body_paint(outfit), "Subject");
        ink_on(inkw * 0.85f);
        s.sheets.back().inflate = 18 * px;
        // Cloth: folds that follow the body down, plus a shade plane under the
        // bust line. Folds are anchored to the torso so they run vertically.
        add_folds(s.sheets.back(), scale(outfit, 0.88f), scale(outfit, 1.04f),
                  0.32f * u, 0.22f, {r.chest.x, r.chest.y}, 1.0f, req.seed + 3);
        add_shade_plane(s.sheets.back(), {r.chest.x + 0.30f * u, r.chest.y},
                        {-0.35f, -0.94f}, {0, 0}, 1.0f, 0.30f);

        // Skirt: a trapezoid with a wavy hem, the shape that says "uniform".
        Mask sk;
        std::vector<V2> hem;
        const float hy0 = r.hip.y + 1.15f * u;
        for (int i = 0; i <= 6; ++i) {
            const float t01 = static_cast<float>(i) / 6.0f;
            const float x = mixf(r.hip.x - 0.78f * u, r.hip.x + 0.78f * u, t01);
            hem.push_back({x, hy0 + std::sin(t01 * 9.42f + 1.1f) * 0.035f * u});
        }
        std::vector<V2> poly = {{r.waist.x - 0.44f * u, r.waist.y + 0.05f * u},
                                {r.waist.x + 0.44f * u, r.waist.y + 0.05f * u}};
        for (auto it = hem.rbegin(); it != hem.rend(); ++it) poly.push_back(*it);
        sk.root = sk.poly(poly);
        push(s, std::move(sk), body_paint(scale(outfit, 0.78f)), "Subject");
        ink_on(inkw);
        s.sheets.back().inflate = 20 * px;
        // The pleats are the whole reason a skirt reads as cloth. They are soft
        // and low-contrast on purpose: a hard crease at this size reads as a
        // stain, and that is what the first attempt produced.
        add_folds(s.sheets.back(), scale(outfit, 0.92f), scale(outfit, 0.95f),
                  0.26f * u, 0.10f, {r.hip.x, r.hip.y}, 1.0f, req.seed + 5);

        // Sleeves and boots, so the limbs read as clothed without a second rig.
        Mask sl;
        sl.root = sl.capsule({r.shL.x, r.shL.y + 0.06f * u},
                              {mixf(r.shL.x, r.elL.x, 0.82f), mixf(r.shL.y, r.elL.y, 0.82f)},
                              0.190f * u, 0.150f * u);
        push(s, std::move(sl), body_paint(scale(outfit, 0.92f)), "Subject");
        ink_on(inkw * 0.8f);
        Mask sr;
        sr.root = sr.capsule({r.shR.x, r.shR.y + 0.06f * u},
                              {mixf(r.shR.x, r.elR.x, 0.82f), mixf(r.shR.y, r.elR.y, 0.82f)},
                              0.190f * u, 0.150f * u);
        push(s, std::move(sr), body_paint(scale(outfit, 0.92f)), "Subject");
        ink_on(inkw * 0.8f);

        Mask boots;
        boots.root = boots.smin(
            boots.capsule({r.anL.x, r.anL.y - 1.05f * u}, r.anL, 0.16f * u, 0.12f * u),
            boots.capsule({r.anR.x, r.anR.y - 1.05f * u}, r.anR, 0.16f * u, 0.12f * u),
            0.04f * u);
        push(s, std::move(boots), body_paint(scale(outfit, 0.55f)), "Subject");
        ink_on(inkw * 0.8f);

        // Elbow and knee creases, drawn as sheets rather than shading: a fold
        // that is not at the joint is what makes cloth look painted on.
        for (const V2 &j : {r.elL, r.elR}) {
            stroke(s, {j.x - 0.13f * u, j.y - 0.02f * u}, {j.x + 0.13f * u, j.y + 0.04f * u},
                   {j.x, j.y + 0.07f * u}, 1.6f * px, 1.0f * px, scale(outfit, 0.62f),
                   5, 0.55f, "fold");
        }
        for (const V2 &j : {r.knL, r.knR}) {
            stroke(s, {j.x - 0.15f * u, j.y - 0.03f * u}, {j.x + 0.15f * u, j.y + 0.02f * u},
                   {j.x, j.y - 0.06f * u}, 1.5f * px, 1.0f * px, scale(outfit, 0.55f),
                   5, 0.45f, "fold");
        }
    }

    // ---- head, ears, face, hair
    const V2 hc = r.head;
    {
        Mask m;
        int skull = m.ellipse(hc, r.hx, r.hy);
        int jaw = m.capsule({hc.x, hc.y - r.hy * 0.10f},
                            {hc.x + r.tilt * 0.2f, hc.y + r.hy * 0.92f},
                            r.hx * 0.72f, r.hx * 0.30f);
        int earL = m.ellipse({hc.x - r.hx * 0.96f, hc.y + r.hy * 0.10f}, r.hx * 0.13f,
                             r.hy * 0.18f);
        int earR = m.ellipse({hc.x + r.hx * 0.96f, hc.y + r.hy * 0.10f}, r.hx * 0.13f,
                             r.hy * 0.18f);
        m.root = m.smin(m.smin(skull, jaw, 0.12f * r.hx), m.un(earL, earR), 0.04f * r.hx);
        push(s, std::move(m), body_paint(skin), "Subject");
        ink_on(inkw);
        s.sheets.back().inflate = 26 * px;
        // The shadow side of a face: under the fringe and down one cheek. Two
        // planes, because a face is not lit evenly and a flat face reads as a
        // mask.
        add_shade_plane(s.sheets.back(), {hc.x + r.hx * 0.05f, hc.y},
                        {-0.55f, -0.83f}, {0, 0}, 1.0f, 0.26f);
        add_shade_plane(s.sheets.back(), {hc.x, hc.y + r.hy * 0.62f},
                        {0.0f, 0.55f}, {0, 0}, 1.0f, 0.30f);
    }

    // Face. Eyes are the whole read of a character; everything else is support.
    {
        const float open = art.expr == 1 ? 0.80f : (art.expr == 2 ? 0.72f : (art.expr == 3 ? 0.88f : 1.0f));
        const float blink = req.frames > 1
                                ? 1.0f - smoothf(0.90f, 0.97f, std::fabs(std::sin(phase * 2.0f)))
                                : 1.0f;
        const float ry = r.hy * 0.245f * open * (0.25f + 0.75f * blink);
        const V2 eyeL = {hc.x - r.hx * 0.40f, hc.y + r.hy * 0.13f};
        const V2 eyeR = {hc.x + r.hx * 0.40f, hc.y + r.hy * 0.13f};
        const float ex = r.hx * 0.27f;
        const Rgb white{0.99f, 0.96f, 0.95f};
        const Rgb iris = mix(hair, Rgb{0.05f, 0.06f, 0.10f}, 0.25f);
        for (int e = 0; e < 2; ++e) {
            const V2 c = e ? eyeR : eyeL;
            if (blink < 0.28f) {
                // Closed eye: a single confident curve, not a squeezed ellipse.
                stroke(s, {c.x - ex, c.y}, {c.x + ex, c.y},
                       {c.x, c.y + ry * 0.6f + 1.0f * px}, 2.6f * px, 1.4f * px, ink, 6, 1.0f,
                       "face");
                continue;
            }
            Mask w;
            w.root = w.ellipse(c, ex, std::max(0.8f, ry));
            push(s, std::move(w), flat(white), "face");
            Mask ir;
            ir.root = ir.ellipse({c.x, c.y + ry * 0.10f}, ex * 0.62f, ry * 0.92f);
            push(s, std::move(ir), ramp3(scale(iris, 0.55f), iris, scale(iris, 1.7f),
                                         kPi * 0.5f, ry * 1.6f, {0, c.y - ry}),
                 "face");
            Mask pu;
            pu.root = pu.ellipse({c.x, c.y + ry * 0.12f}, ex * 0.26f, ry * 0.44f);
            push(s, std::move(pu), flat({0.02f, 0.02f, 0.03f}), "face");
            Mask hi;
            hi.root = hi.disk({c.x - ex * 0.30f, c.y - ry * 0.34f}, ex * 0.22f);
            push(s, std::move(hi), flat({1, 1, 1}), "face");
            // Upper lash line: thick at the outer corner, thinning inward.
            const float outer = e ? 1.0f : -1.0f;
            stroke(s, {c.x - outer * ex * 1.02f, c.y - ry * 0.80f},
                   {c.x + outer * ex * 1.06f, c.y - ry * 0.92f},
                   {c.x + outer * ex * 0.10f, c.y - ry * 1.85f},
                   2.9f * px, 1.5f * px, ink, 7, 1.0f, "face");
            line(s, {c.x - ex * 0.85f, c.y + ry * 0.92f}, {c.x + ex * 0.70f, c.y + ry * 0.98f},
                 1.1f * px, ink, 0.45f, "face");
        }
        // Brows.
        const float browY = hc.y - r.hy * 0.16f;
        stroke(s, {hc.x - r.hx * 0.60f, browY}, {hc.x - r.hx * 0.20f, browY - r.hy * 0.03f},
               {hc.x - r.hx * 0.40f, browY - r.hy * 0.10f}, 2.0f * px, 1.2f * px,
               scale(hair, 0.55f), 5, 0.85f, "face");
        stroke(s, {hc.x + r.hx * 0.60f, browY}, {hc.x + r.hx * 0.20f, browY - r.hy * 0.03f},
               {hc.x + r.hx * 0.40f, browY - r.hy * 0.10f}, 2.0f * px, 1.2f * px,
               scale(hair, 0.55f), 5, 0.85f, "face");
        // Nose: one short stroke. Any more and a flat drawing reads as a mask.
        stroke(s, {hc.x + r.hx * 0.02f, hc.y + r.hy * 0.30f},
               {hc.x + r.hx * 0.10f, hc.y + r.hy * 0.42f},
               {hc.x + r.hx * 0.03f, hc.y + r.hy * 0.44f}, 1.5f * px, 0.9f * px,
               mix(skin, ink, 0.45f), 3, 0.8f, "face");
        // Mouth.
        const float my = hc.y + r.hy * 0.58f;
        const float mw = r.hx * 0.20f;
        if (art.expr == 1) {
            stroke(s, {hc.x - mw, my - r.hy * 0.02f}, {hc.x + mw, my - r.hy * 0.02f},
                   {hc.x, my + r.hy * 0.11f}, 2.2f * px, 2.2f * px,
                   mix(skin, Rgb{0.45f, 0.10f, 0.12f}, 0.75f), 6, 0.95f, "face");
        } else if (art.expr == 3) {
            stroke(s, {hc.x - mw, my + r.hy * 0.02f}, {hc.x + mw, my + r.hy * 0.02f},
                   {hc.x, my - r.hy * 0.05f}, 2.0f * px, 2.0f * px,
                   mix(skin, ink, 0.55f), 6, 0.9f, "face");
        } else {
            stroke(s, {hc.x - mw * 0.8f, my}, {hc.x + mw * 0.8f, my},
                   {hc.x, my + r.hy * 0.045f}, 1.8f * px, 1.8f * px,
                   mix(skin, ink, 0.5f), 6, 0.9f, "face");
        }
        // Blush.
        for (int e = 0; e < 2; ++e) {
            const V2 c = e ? eyeR : eyeL;
            Mask b;
            b.root = b.ellipse({c.x, c.y + ry * 2.1f}, ex * 0.85f, ry * 0.55f);
            push(s, std::move(b), flat({0.90f, 0.42f, 0.40f}), "face");
            s.sheets.back().alpha = 0.30f;
            s.sheets.back().feather = 5 * px;
        }
    }

    // Hair: a skull cap, then a fringe of pointed locks hanging from its edge.
    // The cap is what stops the forehead from reading as a bare dome; the locks
    // are what make it hair rather than a helmet.
    {
        Mask capm;
        const int dome = capm.ellipse({hc.x, hc.y - r.hy * 0.08f}, r.hx * 1.06f, r.hy * 1.00f);
        const int below = capm.half({0, hc.y - r.hy * 0.34f}, {1, hc.y - r.hy * 0.34f});
        int root = capm.sub(dome, below);

        const float tips[5] = {0.30f, 0.04f, 0.18f, -0.04f, 0.26f};
        for (int i = 0; i < 5; ++i) {
            const float t = static_cast<float>(i) / 4.0f;
            const float x = mixf(hc.x - r.hx * 0.86f, hc.x + r.hx * 0.86f, t);
            const float tipY = hc.y + tips[i] * r.hy - r.hy * 0.06f;
            std::vector<V2> lock = {{x - r.hx * 0.17f, hc.y - r.hy * 0.72f},
                                    {x + r.hx * 0.19f, hc.y - r.hy * 0.72f},
                                    {x + r.hx * 0.07f, tipY - r.hy * 0.14f},
                                    {x - r.hx * 0.02f, tipY}};
            root = capm.un(root, capm.poly(lock));
        }
        // Side locks past the jaw: the two shapes that frame a face.
        for (int e = 0; e < 2; ++e) {
            const float side = e ? 1.0f : -1.0f;
            const int lock = capm.capsule({hc.x + side * r.hx * 0.96f, hc.y - r.hy * 0.48f},
                                          {hc.x + side * r.hx * 1.14f, hc.y + r.hy * 1.32f},
                                          r.hx * 0.19f, r.hx * 0.09f);
            root = capm.un(root, lock);
        }
        capm.root = capm.warp(root, 0.9f * px, 0.012f, phase * 0.7f);
        push(s, std::move(capm), body_paint(hair), "Subject");
        s.sheets.back().ink = inkw * 0.9f;
        s.sheets.back().inkCol = ink;
        s.sheets.back().inflate = 12 * px;
    }

    // Hair sheen: a band of light across the crown, the anime "angel ring".
    {
        Mask m;
        int band = m.ellipse({hc.x, hc.y - r.hy * 0.74f}, r.hx * 0.86f, r.hy * 0.10f);
        m.root = m.sub(band, m.ellipse({hc.x, hc.y - r.hy * 0.78f}, r.hx * 0.66f, r.hy * 0.02f));
        push(s, std::move(m), hatch({0.95f, 0.93f, 0.86f}, {0, 0, 0}, 0.28f, 5.5f * px),
             "hairlight");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.20f;
        s.sheets.back().feather = 3 * px;
    }

    // Ribbon: the one accessory that reads at any size.
    if (has_token(req, "glossy") || req.art.expr == 1) {
        const V2 rb = {hc.x + r.hx * 0.62f, hc.y - r.hy * 0.92f};
        Mask m;
        m.root = m.smin(m.ellipse({rb.x - r.hx * 0.22f, rb.y}, r.hx * 0.26f, r.hy * 0.16f),
                        m.ellipse({rb.x + r.hx * 0.22f, rb.y}, r.hx * 0.26f, r.hy * 0.16f),
                        0.04f * r.hx);
        push(s, std::move(m), cel({0.72f, 0.12f, 0.18f}), "Subject");
        s.sheets.back().ink = inkw * 0.8f;
    }
}

// --------------------------------------------------------------- objects ----

static void add_still_life(Scene &s, const Request &req, float W, float H) {
    const float px = H / 800.0f;
    const float cx = W * (0.5f + req.art.pan);
    const float hor = H * 0.66f;
    // Table.
    Mask table;
    table.root = table.half({0, hor}, {1, hor});
    push(s, std::move(table),
         ramp3({0.36f, 0.26f, 0.19f}, {0.22f, 0.16f, 0.12f}, {0.10f, 0.07f, 0.06f},
               kPi * 0.5f, H * 0.5f, {0, hor}),
         "Btable");
    // Contact shadow, then the object.
    {
        Mask m;
        m.root = m.ellipse({cx, hor + H * 0.02f}, W * 0.20f, H * 0.030f);
        push(s, std::move(m), flat({0, 0, 0}), "Bshadow");
        s.sheets.back().blend = Blend::Multiply;
        s.sheets.back().alpha = 0.55f;
        s.sheets.back().feather = 12 * px;
    }
    const float base = hor - H * 0.005f;

    if (has_token(req, "mug") || (!has_token(req, "bottle") && !has_token(req, "console"))) {
        const float bw = W * 0.075f, bh = H * 0.115f;
        Mask body;
        body.root = body.box({cx, base - bh}, {bw, bh}, bw * 0.14f);
        push(s, std::move(body), cel({0.86f, 0.84f, 0.80f}), "Subject");
        s.sheets.back().ink = 1.4f * px;
        s.sheets.back().inflate = 16 * px;
        Mask handle;
        handle.root = handle.sub(handle.ellipse({cx + bw * 1.02f, base - bh}, bw * 0.52f, bh * 0.62f),
                                 handle.ellipse({cx + bw * 1.02f, base - bh}, bw * 0.30f, bh * 0.40f));
        push(s, std::move(handle), cel({0.84f, 0.82f, 0.78f}), "Subject");
        s.sheets.back().ink = 1.4f * px;
        Mask rim;
        rim.root = rim.ellipse({cx, base - bh * 2.0f + 1.0f * px}, bw * 0.98f, bh * 0.14f);
        push(s, std::move(rim), ramp3({0.18f, 0.09f, 0.05f}, {0.30f, 0.15f, 0.08f},
                                      {0.12f, 0.06f, 0.04f}, kPi * 0.5f, bh * 0.3f,
                                      {0, base - bh * 2.0f}),
             "Subject");
        s.sheets.back().ink = 1.2f * px;
        // Steam, because a still life needs one moving thing.
        for (int i = 0; i < 3; ++i) {
            const float x = cx + (i - 1) * bw * 0.42f;
            stroke(s, {x, base - bh * 2.15f}, {x + (i - 1) * 6 * px, base - bh * 3.3f},
                   {x + (i - 1) * -10 * px, base - bh * 2.7f}, 2.0f * px, 0.8f * px,
                   {0.80f, 0.82f, 0.86f}, 7, 0.25f, "steam");
        }
    }
    if (has_token(req, "bottle")) {
        const float bw = W * 0.048f, bh = H * 0.24f;
        Mask body;
        body.root = body.smin(body.box({cx - W * 0.07f, base - bh * 0.5f}, {bw, bh * 0.5f}, bw * 0.22f),
                              body.capsule({cx - W * 0.07f, base - bh * 0.95f},
                                           {cx - W * 0.07f, base - bh * 1.30f},
                                           bw * 0.30f, bw * 0.24f),
                              0.02f * W);
        push(s, std::move(body), cel({0.16f, 0.30f, 0.24f}), "Subject");
        s.sheets.back().ink = 1.3f * px;
        Mask cap;
        cap.root = cap.box({cx - W * 0.07f, base - bh * 1.36f}, {bw * 0.28f, bh * 0.06f}, 2 * px);
        push(s, std::move(cap), cel({0.55f, 0.42f, 0.20f}), "Subject");
        line(s, {cx - W * 0.07f - bw * 0.45f, base - bh * 0.30f},
             {cx - W * 0.07f - bw * 0.45f, base - bh * 0.85f}, 2.4f * px,
             {0.55f, 0.70f, 0.62f}, 0.55f, "highlight");
    }
    if (has_token(req, "lamp")) {
        const V2 lp = {cx + W * 0.16f, base - H * 0.30f};
        Mask shade;
        shade.root = shade.poly({{lp.x - W * 0.075f, lp.y + H * 0.06f},
                                 {lp.x + W * 0.075f, lp.y + H * 0.06f},
                                 {lp.x + W * 0.042f, lp.y - H * 0.04f},
                                 {lp.x - W * 0.042f, lp.y - H * 0.04f}});
        push(s, std::move(shade), cel({0.88f, 0.70f, 0.30f}), "Subject");
        s.sheets.back().ink = 1.3f * px;
        line(s, {lp.x, lp.y + H * 0.06f}, {lp.x, base}, 3 * px, {0.12f, 0.12f, 0.14f});
        Mask bulb;
        bulb.root = bulb.ellipse({lp.x, lp.y + H * 0.055f}, W * 0.045f, H * 0.010f);
        push(s, std::move(bulb), glow({1.0f, 0.86f, 0.55f}, {lp.x, lp.y + H * 0.055f},
                                      W * 0.16f, 1.8f),
             "Bglow");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.75f;
    }
    (void)token_weight;
}

// ------------------------------------------------------------------ build ---

}  // namespace

Scene build(const Request &req) {
    Scene s;
    s.art = req.art;
    const float W = static_cast<float>(std::max(32, req.width));
    const float H = static_cast<float>(std::max(32, req.height));
    const float px = H / 800.0f;
    const float s01 = clampf((req.art.shot + 1.0f) * 0.5f, 0.0f, 1.0f);
    const bool chara = has_token(req, "portrait");
    const bool night = has_token(req, "night");

    // Light rig: temperature decides the key tint and the shadow hue, exactly as
    // it does when a colourist picks a shadow colour off the key.
    Light key;
    const float ang = -2.15f + req.art.key_angle;
    key.dir = {std::cos(ang), std::sin(ang)};
    key.tint = req.art.temp < -0.15f ? Rgb{1.0f, 0.86f, 0.66f}
               : req.art.temp > 0.15f ? Rgb{0.80f, 0.88f, 1.0f}
                                      : Rgb{1.0f, 0.98f, 0.95f};
    key.shadow = req.art.temp < -0.15f ? Rgb{0.60f, 0.66f, 0.90f}
                 : req.art.temp > 0.15f ? Rgb{0.72f, 0.78f, 0.96f}
                                        : Rgb{0.66f, 0.70f, 0.90f};
    key.ambient = 0.30f;
    key.rim = 0.30f;
    if (has_token(req, "soft light")) {
        key.ambient = 0.44f;
        key.rim = 0.18f;
    }
    if (has_token(req, "dramatic lighting")) {
        key.ambient = 0.14f;
        key.rim = 0.65f;
        key.key = 1.18f;
    }
    if (has_token(req, "backlit")) {
        key.dir = {0.10f, -0.92f};
        key.rim = 0.95f;
        key.ambient = 0.22f;
    }
    s.key = key;
    s.lights = 1 + (key.rim > 0 ? 1 : 0);

    // Background selection. Explicit tokens win; the temperature decides time.
    if (has_token(req, "street")) {
        s.background = "street";
        bg_street(s, W, H, H * 0.60f, night, has_token(req, "rain"), req.seed);
    } else if (has_token(req, "bedroom")) {
        s.background = "bedroom";
        bg_bedroom(s, W, H, H * 0.68f, night);
    } else if (has_token(req, "desk") || has_token(req, "studio")) {
        s.background = "studio";
        bg_studio(s, W, H, H * 0.68f);
    } else if (has_token(req, "rain")) {
        s.background = "street";
        bg_street(s, W, H, H * 0.60f, true, true, req.seed);
    } else {
        s.background = "studio";
        bg_studio(s, W, H, H * 0.70f);
    }

    // A landscape with no subject is a landscape, not a table in the street.
    // Still life only appears when the prompt actually names a prop.
    const bool props = has_token(req, "mug") || has_token(req, "bottle") ||
                       has_token(req, "console") || has_token(req, "desk") ||
                       has_token(req, "studio") || has_token(req, "pedestal") ||
                       has_token(req, "lamp");
    if (chara) {
        add_figure(s, req, W, H, s01);
    } else if (props) {
        add_still_life(s, req, W, H);
    }

    if (has_token(req, "rain") && s.background != "street") {
        Mask m;
        m.root = m.rect(W * 0.5f, H * 0.5f, W * 1.05f, H * 1.05f);
        push(s, std::move(m), hatch({0.62f, 0.68f, 0.82f}, {0, 0, 0}, 1.13f, 11 * px),
             "Brain");
        s.sheets.back().blend = Blend::Add;
        s.sheets.back().alpha = 0.20f;
    }
    return s;
}

// ------------------------------------------------------------------ parse ---

Request parse(const std::string &description, int w, int h, uint32_t seed, int frame,
              int frames) {
    Request req;
    req.width = w;
    req.height = h;
    req.seed = seed;
    req.frame = frame;
    req.frames = std::max(1, frames);

    const size_t hash = description.find('#');
    const std::string toks = hash == std::string::npos ? description
                                                       : description.substr(0, hash);
    const std::string opts = hash == std::string::npos ? std::string()
                                                       : description.substr(hash + 1);
    size_t pos = 0;
    while (pos <= toks.size()) {
        const size_t comma = toks.find(',', pos);
        std::string item = toks.substr(pos, comma == std::string::npos ? std::string::npos
                                                                      : comma - pos);
        const size_t star = item.rfind('*');
        if (star != std::string::npos) {
            const std::string name = item.substr(0, star);
            float wgt = 1.0f;
            if (std::sscanf(item.c_str() + star + 1, "%f", &wgt) == 1 && !name.empty()) {
                req.tokens.emplace_back(name, clampf(wgt, 0.05f, 4.0f));
            }
        } else if (!item.empty()) {
            req.tokens.emplace_back(item, 1.0f);
        }
        if (comma == std::string::npos) break;
        pos = comma + 1;
    }

    pos = 0;
    while (pos <= opts.size()) {
        const size_t semi = opts.find(';', pos);
        std::string item = opts.substr(pos, semi == std::string::npos ? std::string::npos
                                                                     : semi - pos);
        const size_t eq = item.find('=');
        if (eq != std::string::npos) {
            const std::string k = item.substr(0, eq);
            const std::string v = item.substr(eq + 1);
            float f = 0;
            if (k == "shot" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.shot = f;
            else if (k == "temp" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.temp = f;
            else if (k == "contrast" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.contrast = f;
            else if (k == "sat" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.saturation = f;
            else if (k == "detail" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.detail = f;
            else if (k == "grain" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.grain = f;
            else if (k == "fog" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.fog = f;
            else if (k == "exposure" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.exposure = f;
            else if (k == "expr" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.expr = static_cast<int>(f);
            else if (k == "lens" && std::sscanf(v.c_str(), "%f", &f) == 1) req.art.lens = f;
            else if (k == "shade") req.art.shade = v;
            else if (k == "module") req.art.module = v;
            else if (k == "charhair") { req.art.hair = from_hex(v); req.art.hasChar = true; }
            else if (k == "charskin") { req.art.skin = from_hex(v); req.art.hasChar = true; }
            else if (k == "charoutfit") { req.art.outfit = from_hex(v); req.art.hasChar = true; }
            else if (k == "pal") {
                std::vector<std::string> parts;
                size_t q = 0;
                while (q <= v.size()) {
                    const size_t bar = v.find('|', q);
                    parts.push_back(v.substr(q, bar == std::string::npos ? std::string::npos
                                                                        : bar - q));
                    if (bar == std::string::npos) break;
                    q = bar + 1;
                }
                if (parts.size() == 3) {
                    for (int i = 0; i < 3; ++i) req.art.pal[i] = from_hex(parts[i]);
                    req.art.hasPal = true;
                }
            }
        }
        if (semi == std::string::npos) break;
        pos = semi + 1;
    }
    return req;
}

// ------------------------------------------------------------ refinement ----

namespace {

float evaluation_score(const Metrics &m) {
    // The contract, in the only terms a still frame can be checked on without a
    // learned scorer: the subject fills a readable share of the frame, the frame
    // is balanced, the value range is used, and there is visible structure.
    const float cov = clampf(1.0f - std::fabs(m.coverage - 0.26f) / 0.26f, 0.0f, 1.0f);
    const float edge = clampf(1.0f - std::fabs(m.edge - 0.45f) / 0.45f, 0.0f, 1.0f);
    return 0.42f * cov + 0.22f * m.balance + 0.21f * m.contrast + 0.15f * edge;
}

}  // namespace

int refine(Scene &scene, const Request &req, int budget) {
    if (budget <= 0) return 0;
    const float W = static_cast<float>(std::max(32, req.width));
    const float H = static_cast<float>(std::max(32, req.height));
    const float scale = 240.0f / std::max(W, H);
    const int lw = std::max(48, static_cast<int>(W * scale));
    const int lh = std::max(48, static_cast<int>(H * scale));

    auto score_of = [&](const Request &r) -> float {
        Scene t = build(r);
        Metrics m;
        render(t, lw, lh, &m);
        return evaluation_score(m);
    };

    Request best_req = req;
    float best = score_of(best_req);
    int steps = 1;
    // Coordinate descent over three composition knobs. Small budget on purpose:
    // this is test-time search, and it has to stay cheaper than the render it
    // improves.
    const float pans[] = {-0.05f, 0.05f};
    const float shots[] = {-0.06f, 0.06f};
    const float angles[] = {-0.28f, 0.28f};
    for (int round = 0; round < 2 && steps < budget; ++round) {
        for (float v : pans) {
            if (steps >= budget) break;
            Request r = best_req;
            r.art.pan = clampf(r.art.pan + v, -0.35f, 0.35f);
            const float s = score_of(r);
            ++steps;
            if (s > best) { best = s; best_req = r; }
        }
        for (float v : shots) {
            if (steps >= budget) break;
            Request r = best_req;
            r.art.shot = clampf(r.art.shot + v, -1.0f, 1.0f);
            const float s = score_of(r);
            ++steps;
            if (s > best) { best = s; best_req = r; }
        }
        for (float v : angles) {
            if (steps >= budget) break;
            Request r = best_req;
            r.art.key_angle = clampf(r.art.key_angle + v, -1.2f, 1.2f);
            const float s = score_of(r);
            ++steps;
            if (s > best) { best = s; best_req = r; }
        }
    }
    scene = build(best_req);
    return steps;
}

Image generate(const Request &req, Metrics *out, int *refine_steps) {
    Request r = req;
    if (r.width <= 0) r.width = 768;
    if (r.height <= 0) r.height = 960;
    r.width = std::min(r.width, 4096);
    r.height = std::min(r.height, 4096);
    if (r.width < 48) r.width = 48;
    if (r.height < 48) r.height = 48;

    Scene scene = build(r);
    int steps = 0;
    if (r.search && r.frames <= 1) steps = refine(scene, r, 13);
    Metrics m;
    Image img = render(scene, r.width, r.height, &m);
    const Metrics stats = measure(img);
    m.balance = stats.balance;
    m.contrast = m.contrast > 0 ? m.contrast : stats.contrast;
    m.edge = stats.edge;
    m.colorfulness = stats.colorfulness;
    m.search = evaluation_score(m);
    m.steps = steps;
    if (out) *out = m;
    if (refine_steps) *refine_steps = steps;
    return img;
}

}  // namespace gen2

// -------------------------------------------------------------------- ABI ---

extern "C" int origin_generate(const char *description, int width, int height,
                               unsigned seed, int frame, int frame_count,
                               origin_image *out, origin_scene_metrics *metrics) {
    if (!description || !out) {
        origin_set_error("generate: null description or output");
        return 0;
    }
    const auto t0 = std::chrono::steady_clock::now();
    gen2::Request req = gen2::parse(description, width, height, seed, frame, frame_count);
    gen2::Metrics m;
    gen2::Image img = gen2::generate(req, &m, nullptr);
    if (img.rgb.empty()) {
        origin_set_error("generate: empty frame");
        return 0;
    }
    const size_t n = img.rgb.size();
    unsigned char *buf = static_cast<unsigned char *>(std::malloc(n));
    if (!buf) {
        origin_set_error("generate: out of memory");
        return 0;
    }
    std::memcpy(buf, img.rgb.data(), n);
    out->data = buf;
    out->width = img.w;
    out->height = img.h;
    out->channels = 3;

    if (metrics) {
        std::memset(metrics, 0, sizeof(*metrics));
        metrics->seconds =
            std::chrono::duration<double>(std::chrono::steady_clock::now() - t0).count();
        metrics->width = img.w;
        metrics->height = img.h;
        metrics->objects = m.sheets;      // sheets composed
        metrics->lights = m.lights;       // light rigs in the scene
        metrics->frame = frame;
        metrics->frames = frame_count;
        std::snprintf(metrics->method, sizeof(metrics->method), "gen2/sheet-2d");
    }
    return 1;
}
