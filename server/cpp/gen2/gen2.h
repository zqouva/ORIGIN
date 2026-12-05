// ORIGIN Generation 2 — native 2D sheet-stack synthesis.
//
// The picture is not a 3D scene and not a noise field. It is a stack of flat
// sheets, each one a *program*: a signed-distance mask over the canvas plane and
// a paint model evaluated at that point. A sheet is composited into the frame in
// paint order, the way a cel is laid on a background. Volume is faked the way a
// 2D illustrator fakes it: the distance to the sheet's own silhouette is read as
// a cross-section height, and the gradient of that height is a normal to light.
//
// Everything here is a function of the canvas coordinate. There is no camera, no
// z-buffer, no ray. The same request always produces the same bytes, at any
// output resolution, because resolution only changes the sampling rate.
//
// This header is internal to the engine; the public surface is the C ABI in
// origin_core.h (`origin_generate`), which is implemented in gen2_scene.cpp.
#ifndef ORIGIN_GEN2_H
#define ORIGIN_GEN2_H

#include <cmath>
#include <cstdint>
#include <string>
#include <utility>
#include <vector>

namespace gen2 {

struct V2 {
    float x = 0, y = 0;
};
inline V2 v2(float x, float y) { return {x, y}; }
inline V2 operator+(V2 a, V2 b) { return {a.x + b.x, a.y + b.y}; }
inline V2 operator-(V2 a, V2 b) { return {a.x - b.x, a.y - b.y}; }
inline V2 operator*(V2 a, float s) { return {a.x * s, a.y * s}; }
inline float dot(V2 a, V2 b) { return a.x * b.x + a.y * b.y; }
inline float len(V2 a) { return std::sqrt(dot(a, a)); }

struct Rgb {
    float r = 0, g = 0, b = 0;
};
inline Rgb rgb(float r, float g, float b) { return {r, g, b}; }
inline Rgb mix(Rgb a, Rgb b, float t) {
    return {a.r + (b.r - a.r) * t, a.g + (b.g - a.g) * t, a.b + (b.b - a.b) * t};
}
inline Rgb scale(Rgb a, float s) { return {a.r * s, a.g * s, a.b * s}; }
inline Rgb operator*(Rgb a, Rgb b) { return {a.r * b.r, a.g * b.g, a.b * b.b}; }
Rgb from_hex(const std::string &hex);

// --------------------------------------------------------------- masks -----
//
// A mask is a postfix tree of signed-distance nodes. Negative is inside. The
// vocabulary is deliberately small; new operators are added by the discovery
// loop (docs/gen2/I-formalism.md §5), not by hand-editing the renderer.

enum class MaskOp : uint8_t {
    Disk,       // a=centre, r0=radius
    Ellipse,    // a=centre, r0=rx, r1=ry
    Box,        // a=centre, b=half extents, r0=corner radius
    Capsule,    // a,b=ends, r0=radius at a, r1=radius at b (0 = same)
    Polygon,    // pts, closed
    HalfPlane,  // passes through a, normal = perp(b-a); inside where dot<0
    Const,      // r0 = value
    Union,      // l, r
    Inter,      // l, r
    Sub,        // l minus r
    SmoothUnion,// l, r, r0 = blend radius
    Offset,     // l grown by r0 (negative shrinks)
    Translate,  // l moved by (r0, r1)
    Warp,       // l evaluated at p + amp*sin(freq*p + phase)  (hair sway, folds)
    Mirror,     // l mirrored about the vertical line x = r0
    // ---- Stage 0.5: shaping operators -------------------------------------
    Shear,      // x-axis proportional to y: p' = (x + k*y, y), k = r0
    Twist,      // rotate about a by atan(r0)·(y-a.y)  (taper with height)
    HalfSpace,  // a plane with an arbitrary angle: inside where n·(p-a) < 0
    Sector,     // annular wedge: a=centre, r0..r1, angle from r2 spanning r0_span
};

/// The angle parameters of a `Sector` live in the two spare floats; this keeps
/// the node struct identical in size to the rest of the vocabulary.
struct SectorParams {
    float angle0;  // start angle, radians
    float span;    // swept span, radians
};

struct MaskNode {
    MaskOp op = MaskOp::Const;
    V2 a{}, b{};
    float r0 = 0, r1 = 0, r2 = 0;
    float s0 = 0;   // Sector: start angle. Shear: unused.
    int l = -1, r = -1;
    std::vector<V2> pts;
};

class Mask {
  public:
    std::vector<MaskNode> n;
    int root = -1;

    bool empty() const { return root < 0; }

    int disk(V2 c, float r);
    int ellipse(V2 c, float rx, float ry);
    int box(V2 c, V2 half, float corner = 0.0f);
    int capsule(V2 a, V2 b, float r0, float r1 = 0.0f);
    int poly(const std::vector<V2> &pts);
    int rect(float cx, float cy, float w, float h, float corner = 0.0f);
    int half(V2 a, V2 b);
    int un(int a, int b) { return bin(MaskOp::Union, a, b); }
    int isect(int a, int b) { return bin(MaskOp::Inter, a, b); }
    int sub(int a, int b) { return bin(MaskOp::Sub, a, b); }
    int smin(int a, int b, float k);
    int grow(int a, float r);
    int move(int a, float dx, float dy);
    int warp(int a, float amp, float freq, float phase);
    int mirror(int a, float axis_x);
    // ---- Stage 0.5 shaping ----
    int shear(int a, float k);
    int twist(int a, V2 about, float k);
    int halfspace(V2 a, V2 n);
    int sector(V2 c, float r0, float r1, float angle0, float span);

    /// Signed distance at `p` in pixels. Negative inside.
    float sdf(V2 p) const;
    /// Conservative axis-aligned bounds. `ok` is false when the mask has no
    /// finite bound (a half-plane, for instance) and the caller must use the
    /// whole canvas.
    bool bounds(V2 &lo, V2 &hi) const;

  private:
    int bin(MaskOp op, int a, int b);
};

// --------------------------------------------------------------- paint -----
//
// A paint model is what the sheet is *made of*. `Cel` is the illustration
// default: a quantised two-band light read off the sheet's own distance field.
// `Ramp` is a three-stop gradient (skies, hair, cloth). `Hatch` is a directed
// line field (strands, folds, manga tone). `Tone` is a calibrated halftone.
// `Glow` is an additive falloff (lamps, sun). `Noise` is a surface grain.

enum class PaintKind : uint8_t { Flat, Ramp, Cel, Hatch, Tone, Glow, Noise, Grid };

struct Paint {
    PaintKind kind = PaintKind::Flat;
    Rgb c0{}, c1{}, c2{};  // Ramp: low, mid, high. Hatch: gap, line.
    V2 origin{};           // Ramp / Glow anchor point
    float k0 = 0, k1 = 0, k2 = 0;
};

enum class Blend : uint8_t { Normal, Multiply, Screen, Add };

/// The light rig. Two lights plus ambient is enough for cel work: a key from
/// the prompt's temperature, and a rim that separates the sheet from the ground.
struct Light {
    V2 dir{0.35f, -0.55f};
    float key = 1.0f;
    float rim = 0.35f;
    float ambient = 0.30f;
    Rgb tint{1, 1, 1};
    Rgb shadow{0.55f, 0.62f, 0.82f};
};

struct Sheet {
    Mask mask;
    /// Optional region texture: a *second* field evaluated inside this sheet's
    /// mask, composited over the base paint. This is what stops a large area
    /// from being one colour; the texture is a program, not a noise sample.
    Mask texture_mask;
    Paint texture_paint;
    Blend texture_blend = Blend::Normal;
    float texture_alpha = 0.0f;   // 0 = no texture
    float texture_scale = 1.0f;   // px per texture unit (folds follow the sheet)
    V2 texture_origin{};

    Paint paint;
    Blend blend = Blend::Normal;
    float alpha = 1.0f;
    float feather = 1.0f;   // extra edge softness, pixels
    /// Contour width in pixels. Before Stage 0.5 this was one uniform number;
    /// it is now the *base* width, modulated by `ink_var` (curvature/pressure)
    /// and `ink_taper` (ends of the sheet). See gen2_field.cpp §ink.
    float ink = 0.0f;
    float ink_var = 0.0f;   // 0 = uniform, 1 = strongly modulated
    Rgb inkCol{0.055f, 0.062f, 0.085f};
    float inflate = 10.0f;  // pixel scale of the fake volume used by Cel
    float lightMul = 1.0f;
    std::string tag;        // bookkeeping for the report, never rendered
};

// --------------------------------------------------------------- scene -----

struct ArtDirection {
    // compiled from the existing prompt grammar (server/rust/src/prompt.rs)
    float shot = 0, temp = 0, contrast = 1, saturation = 1;
    float detail = 1, grain = 0.005f, fog = 0.015f, exposure = 1;
    std::string shade = "cel";
    int expr = 0;            // 0 neutral, 1 smile, 2 serious, 3 sad
    float lens = 0;          // 0 = flat, up to 0.35 fisheye
    float pan = 0;           // horizontal composition shift, -0.5..0.5
    float key_angle = 0;     // light rig rotation, radians
    std::string module;      // hanami | hanami hq
    Rgb pal[3]{};
    bool hasPal = false;
    Rgb hair{0.34f, 0.22f, 0.42f}, skin{0.98f, 0.84f, 0.76f}, outfit{0.22f, 0.26f, 0.40f};
    bool hasChar = false;
};

struct Request {
    std::vector<std::pair<std::string, float>> tokens;
    ArtDirection art;
    int width = 640, height = 800;
    uint32_t seed = 0;
    int frame = 0, frames = 1;
    bool search = true;
};

struct Scene {
    std::vector<Sheet> sheets;
    ArtDirection art;
    Light key;
    int lights = 0;
    std::string background = "studio";
};

struct Metrics {
    float coverage = 0, contrast = 0, edge = 0, balance = 0, colorfulness = 0;
    float search = 0;
    int steps = 0;
    int sheets = 0;
    int nodes = 0;
    int lights = 0;
};

struct Image {
    std::vector<uint8_t> rgb;
    int w = 0, h = 0;
};

/// Allocate an HxWx3 buffer.
Image canvas(int w, int h);

/// Compose the scene. `req.art` and `req.tokens` are already compiled.
Scene build(const Request &req);

/// Rasterise at the request's resolution. Deterministic.
Image render(Scene &scene, int w, int h, Metrics *out = nullptr);

/// Measure the frame the same way the rubric does (coverage, contrast, edge
/// density, balance, colourfulness, in 0..1).
Metrics measure(const Image &img);

/// One verification-guided refinement: render at reduced scale, score, move the
/// composition, keep the best. Returns the number of candidate frames tried.
int refine(Scene &scene, const Request &req, int budget);

/// Full pipeline: build, refine, render, measure.
Image generate(const Request &req, Metrics *out, int *refine_steps);

/// Parse `tok*1.20,tok2*1.00#shot=0.55;temp=-0.80;...` — the format
/// `prompt.rs::rebuild` emits. Kept compatible on purpose: the user-facing
/// prompt interface does not change when the engine does.
Request parse(const std::string &description, int w, int h, uint32_t seed,
              int frame, int frames);

/// Greedy induction of a mask program from a sampled target field.
///
/// This is the small, honest version of the discovery loop: the target is
/// explained by a union of primitives drawn from the engine's own vocabulary,
/// accepted one at a time by measured intersection-over-union. It can only
/// express what the vocabulary can already express; what it adds is the ability
/// to *find* that expression without a human writing it. See
/// docs/gen2/G-autonomy.md §3 for what this is not.
struct Induction {
    Mask mask;
    float iou = 0;
    int terms = 0;
    int nodes = 0;
};

Induction induce(const std::vector<float> &target, int n, int max_terms = 4);

}  // namespace gen2

#endif  // ORIGIN_GEN2_H
