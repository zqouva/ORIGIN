// ORIGIN Generation 3 — constructive image and frame rendering.
//
// The description is interpreted into a scene: objects with geometry, position,
// scale and material, a camera, lights and an art direction. Pixels are then
// constructed by raymarching that scene, in this process, with integer and float
// arithmetic only. There is no model, no weights, no network, and no noise-based
// synthesis: the same description, seed and frame always produce the same bytes.
//
// The interpreter is a lexicon, not a language model. It recognises a documented
// vocabulary (below) and composes a scene from it. A description outside the
// vocabulary still renders — it falls back to a measured default composition
// instead of pretending to understand.

#include "origin_core.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cctype>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

namespace {

// ------------------------------------------------------------------ maths --

struct V3 {
    float x = 0, y = 0, z = 0;
};
inline V3 operator+(V3 a, V3 b) { return {a.x + b.x, a.y + b.y, a.z + b.z}; }
inline V3 operator-(V3 a, V3 b) { return {a.x - b.x, a.y - b.y, a.z - b.z}; }
inline V3 operator*(V3 a, float s) { return {a.x * s, a.y * s, a.z * s}; }
inline V3 operator*(V3 a, V3 b) { return {a.x * b.x, a.y * b.y, a.z * b.z}; }
inline float dot(V3 a, V3 b) { return a.x * b.x + a.y * b.y + a.z * b.z; }
inline V3 norm(V3 a) {
    const float l = std::sqrt(dot(a, a));
    return l > 1e-9f ? a * (1.0f / l) : V3{0, 1, 0};
}
inline float clamp01(float v) { return v < 0 ? 0 : (v > 1 ? 1 : v); }
inline float mixf(float a, float b, float t) { return a + (b - a) * t; }
inline V3 mix3(V3 a, V3 b, float t) { return a + (b - a) * t; }
inline float smoothstepf(float e0, float e1, float x) {
    const float t = clamp01((x - e0) / (e1 - e0));
    return t * t * (3 - 2 * t);
}

// Deterministic value noise: no tables, no state, no RNG.
inline float hash3(int x, int y, int z) {
    unsigned h = static_cast<unsigned>(x) * 374761393u + static_cast<unsigned>(y) * 668265263u +
                 static_cast<unsigned>(z) * 2147483647u;
    h = (h ^ (h >> 13)) * 1274126177u;
    h ^= h >> 16;
    return static_cast<float>(h & 0xffffffu) / static_cast<float>(0xffffff);
}
inline float vnoise(V3 p) {
    const int xi = static_cast<int>(std::floor(p.x)), yi = static_cast<int>(std::floor(p.y)),
              zi = static_cast<int>(std::floor(p.z));
    const float fx = p.x - xi, fy = p.y - yi, fz = p.z - zi;
    const float ux = fx * fx * (3 - 2 * fx), uy = fy * fy * (3 - 2 * fy),
                uz = fz * fz * (3 - 2 * fz);
    float c[8];
    for (int i = 0; i < 8; ++i)
        c[i] = hash3(xi + (i & 1), yi + ((i >> 1) & 1), zi + ((i >> 2) & 1));
    const float x00 = mixf(c[0], c[1], ux), x10 = mixf(c[2], c[3], ux);
    const float x01 = mixf(c[4], c[5], ux), x11 = mixf(c[6], c[7], ux);
    return mixf(mixf(x00, x10, uy), mixf(x01, x11, uy), uz);
}

// ---------------------------------------------------------------- scene ----

// The shape vocabulary. There is no cylinder and no lathe form: a stack of
// surfaces of revolution is exactly what made a constructed frame read as
// "assembled from primitives". Solids are boxes, rounded boxes, spheres, tori
// and the ground plane, and they are welded together with a smooth union.
enum Prim { BOX, ROUNDBOX, SPHERE, TORUS, PLANE };

struct Material {
    V3 albedo{0.7f, 0.7f, 0.7f};
    float rough = 0.5f;   // 0 mirror, 1 chalk
    float metal = 0.0f;   // 0 dielectric, 1 metal
    float emit = 0.0f;    // 0 none, 1 lamp
    float imperfection = 0.0f; // surface grain amount
};

struct Object {
    Prim prim = BOX;
    V3 pos{0, 0, 0};
    V3 size{1, 1, 1};
    float round = 0.0f;   // corner radius, ROUNDBOX only
    float blend = 0.0f;   // smooth-union width against every other object
    float rotY = 0.0f;
    float rotX = 0.0f;
    float rotZ = 0.0f;   // turns a torus upright: a handle, a rim, a ring
    Material mat;
    // Scenery or subject. The camera is solved to fit the subject, not the
    // room: before this, a desk's legs counted as "the subject" and dragged the
    // camera back until the mug was a thumbnail in a grey field.
    bool subject = false;
    // Bounding-sphere radius, filled in before rendering. A ray that is already
    // closer to something else than this sphere's lower bound cannot be decided
    // by this object, so its SDF is skipped. Scenery is then nearly free.
    float bound = 0.0f;
};

struct Light {
    V3 pos{2, 4, 3};
    V3 colour{1, 1, 1};
    float power = 1.0f;
    bool key = false;
};

struct Art {
    V3 bgTop{0.05f, 0.06f, 0.09f};
    V3 bgBottom{0.02f, 0.02f, 0.03f};
    V3 floor{0.10f, 0.10f, 0.12f};
    bool floorOn = true;
    bool seamless = false;  // studio sweep
    float vignette = 0.35f;
    float grain = 0.006f;
    float fog = 0.02f;
    // Display-space parameters the prompt compiler sets. They are applied after
    // gamma, where "contrast" and "saturation" mean what a person expects.
    float contrast = 1.0f;
    float saturation = 1.0f;
};

struct Scene {
    std::vector<Object> objects;
    std::vector<Light> lights;
    Art art;
    V3 camPos{0.0f, 1.5f, -5.2f};
    V3 camAt{0.0f, 0.9f, 0.0f};
    float focal = 1.6f;
    float orbit = 0.0f;      // radians of camera orbit, driven by frame
    float subjectSpin = 0.0f;
    float exposure = 1.0f;
    float detail = 1.0f;     // prompt quality vote: sharper microcontrast
    // Look: the axes Tsubaki.3 treats as first-class. Each is a parameter, not
    // a happy accident of sampling.
    int shade = 0;           // 0 photo, 1 cel, 2 manga, 3 painterly, 4 cg, 5 flat, 6 lineart
    int module = 0;          // 0 origin, 1 hanami, 2 hanami hq
    bool paletteOn = false;
    V3 palA{0.0f, 0.0f, 0.0f}, palB{0.5f, 0.5f, 0.5f}, palC{1.0f, 1.0f, 1.0f};
    bool charOn = false;
    V3 charHair{0.16f, 0.13f, 0.18f}, charSkin{0.88f, 0.75f, 0.68f},
        charOutfit{0.20f, 0.22f, 0.32f};
    int expression = 0;      // 0 neutral, 1 smile, 2 serious, 3 sad
    float lens = 0.0f;       // barrel distortion
    float roll = 0.0f;       // dutch angle, radians
    int objectCount = 0;
};

// Rotate around Y, in place, for both points and directions.
inline V3 rotY(V3 p, float a) {
    if (a == 0.0f) return p;
    const float c = std::cos(a), s = std::sin(a);
    return {c * p.x - s * p.z, p.y, s * p.x + c * p.z};
}

inline float sdBox(V3 p, V3 b) {
    const V3 d{std::fabs(p.x) - b.x, std::fabs(p.y) - b.y, std::fabs(p.z) - b.z};
    const V3 m{std::max(d.x, 0.0f), std::max(d.y, 0.0f), std::max(d.z, 0.0f)};
    return std::sqrt(dot(m, m)) + std::min(std::max(d.x, std::max(d.y, d.z)), 0.0f);
}
inline float sdSphere(V3 p, float r) { return std::sqrt(dot(p, p)) - r; }
// A box whose edges are swept by a sphere of radius `r`: soft corners, no
// axis of revolution, and a silhouette that changes with the view.
inline float sdRoundBox(V3 p, V3 b, float r) {
    const float m = std::min(b.x, std::min(b.y, b.z));
    const float rr = std::min(std::max(r, 0.0f), m - 1e-4f);
    return sdBox(p, V3{b.x - rr, b.y - rr, b.z - rr}) - rr;
}
// Polynomial smooth minimum. Where two forms meet, `k` welds them instead of
// leaving the crease that announces which primitive ended.
inline float smin(float a, float b, float k) {
    if (k <= 0.0f) return std::min(a, b);
    const float h = std::max(k - std::fabs(a - b), 0.0f) / k;
    return std::min(a, b) - h * h * k * 0.25f;
}
inline float sdTorus(V3 p, float r, float t) {
    const float q = std::sqrt(p.x * p.x + p.z * p.z) - r;
    return std::sqrt(q * q + p.y * p.y) - t;
}

// Distance to the whole scene; `mat` receives the closest object's material.
float mapScene(const Scene &sc, V3 p, int *mat, int *objId) {
    float best = 1e9f;     // blended distance: what the ray marches on
    float bestHard = 1e9f; // nearest single surface: what the material is read from
    int bestIdx = -1;
    for (size_t i = 0; i < sc.objects.size(); ++i) {
        const Object &o = sc.objects[i];
        V3 q = p - o.pos;
        if (o.bound > 0.0f) {
            const float lower = std::sqrt(dot(q, q)) - o.bound;
            if (lower >= bestHard) continue;
        }
        if (o.rotZ != 0.0f) {
            const float c = std::cos(-o.rotZ), s = std::sin(-o.rotZ);
            q = V3{c * q.x - s * q.y, s * q.x + c * q.y, q.z};
        }
        if (o.rotX != 0.0f) {
            const float c = std::cos(-o.rotX), s = std::sin(-o.rotX);
            q = V3{q.x, c * q.y - s * q.z, s * q.y + c * q.z};
        }
        q = rotY(q, -o.rotY);
        float d = 1e9f;
        switch (o.prim) {
        case BOX: d = sdBox(q, o.size); break;
        case SPHERE: d = sdSphere(q, o.size.x); break;
        case ROUNDBOX: d = sdRoundBox(q, o.size, o.round); break;
        case TORUS: d = sdTorus(q, o.size.x, o.size.y); break;
        case PLANE: d = q.y - o.pos.y; break;
        }
        // Surface imperfection displaces the surface itself, so highlights and
        // silhouettes respond to it instead of it being a sticker on top.
        if (o.mat.imperfection > 0.0f && d < 0.05f) {
            d += o.mat.imperfection * (vnoise(q * 26.0f) - 0.5f) * 0.003f;
        }
        if (d < bestHard) {
            bestHard = d;
            bestIdx = static_cast<int>(i);
        }
        best = o.blend > 0.0f ? smin(best, d, o.blend) : std::min(best, d);
    }
    if (mat && bestIdx >= 0) *mat = bestIdx;
    if (objId) *objId = bestIdx;
    return best;
}

V3 normalAt(const Scene &sc, V3 p) {
    const float e = 0.0015f;
    const float dx = mapScene(sc, {p.x + e, p.y, p.z}, nullptr, nullptr) -
                     mapScene(sc, {p.x - e, p.y, p.z}, nullptr, nullptr);
    const float dy = mapScene(sc, {p.x, p.y + e, p.z}, nullptr, nullptr) -
                     mapScene(sc, {p.x, p.y - e, p.z}, nullptr, nullptr);
    const float dz = mapScene(sc, {p.x, p.y, p.z + e}, nullptr, nullptr) -
                     mapScene(sc, {p.x, p.y, p.z - e}, nullptr, nullptr);
    return norm({dx, dy, dz});
}

// Soft shadow: march toward the light and remember the narrowest clearance.
float softShadow(const Scene &sc, V3 ro, V3 rd, float k) {
    float res = 1.0f;
    float t = 0.02f;
    for (int i = 0; i < 32 && t < 14.0f; ++i) {
        const float h = mapScene(sc, ro + rd * t, nullptr, nullptr);
        if (h < 0.0008f) return 0.0f;
        res = std::min(res, k * h / t);
        t += std::max(h, 0.01f);
    }
    return clamp01(res);
}

float ambientOcclusion(const Scene &sc, V3 p, V3 n) {
    float occ = 0.0f, w = 1.0f;
    for (int i = 1; i <= 4; ++i) {
        const float h = 0.02f + 0.11f * static_cast<float>(i);
        const float d = mapScene(sc, p + n * h, nullptr, nullptr);
        occ += (h - d) * w;
        w *= 0.72f;
    }
    return clamp01(1.0f - 2.2f * occ);
}

// ------------------------------------------------------------ interpreter --

struct Lexicon {
    // Every entry is a rule: if any of `words` appears, apply `fn`.
    const char *words;
    void (*fn)(Scene &);
};

// Whole-phrase match: the rule word must not be part of a longer word, so
// "film grain" does not fire "rain" and "glasses" does not fire "glass".
bool hasWord(const std::string &s, const char *w) {
    const size_t n = std::strlen(w);
    if (n == 0) return false;
    for (size_t i = 0; i + n <= s.size(); ++i) {
        bool ok = true;
        for (size_t j = 0; j < n; ++j) {
            if (s[i + j] != w[j]) { ok = false; break; }
        }
        if (!ok) continue;
        const bool beforeOk = i == 0 || !std::isalnum(static_cast<unsigned char>(s[i - 1]));
        const bool afterOk = i + n >= s.size() || !std::isalnum(static_cast<unsigned char>(s[i + n]));
        if (beforeOk && afterOk) return true;
    }
    return false;
}

bool has(const std::string &s, const char *w) {
    const size_t n = std::strlen(w);
    for (size_t i = 0; i + n <= s.size(); ++i) {
        bool ok = true;
        for (size_t j = 0; j < n; ++j) {
            if (s[i + j] != w[j]) {
                ok = false;
                break;
            }
        }
        if (ok) return true;
    }
    return false;
}

Material mat_of(V3 albedo, float rough, float metal, float emit = 0.0f) {
    Material m;
    m.albedo = albedo;
    m.rough = rough;
    m.metal = metal;
    m.emit = emit;
    return m;
}

void addMatteBox(Scene &sc, V3 pos, V3 size, Material m, float rot = 0.0f,
                 bool subject = false) {
    Object o;
    o.prim = BOX;
    o.pos = pos;
    o.size = size;
    o.mat = m;
    o.rotY = rot;
    o.subject = subject;
    sc.objects.push_back(o);
    sc.objectCount++;
}
void addRoundBox(Scene &sc, V3 pos, V3 size, float round, Material m,
                 bool subject = false, float blend = 0.0f) {
    Object o;
    o.prim = ROUNDBOX;
    o.pos = pos;
    o.size = size;
    o.round = round;
    o.blend = blend;
    o.mat = m;
    o.subject = subject;
    sc.objects.push_back(o);
    sc.objectCount++;
}
// Weld every object added since `from` into one continuous surface. A face is
// built from a cranium, a jaw, a neck and a hair mass; without this the joins
// between them are visible as seams and the figure reads as a kit.
void soften(Scene &sc, size_t from, float k) {
    for (size_t i = from; i < sc.objects.size(); ++i) sc.objects[i].blend = k;
}
void addSphere(Scene &sc, V3 pos, float r, Material m, bool subject = false) {
    Object o;
    o.prim = SPHERE;
    o.pos = pos;
    o.size = {r, r, r};
    o.mat = m;
    o.subject = subject;
    sc.objects.push_back(o);
    sc.objectCount++;
}
// Everything a rule just added is the thing the picture is about. Call it at
// the end of a subject rule; scenery rules never call it.
void markSubjects(Scene &sc, size_t from) {
    for (size_t i = from; i < sc.objects.size(); ++i) sc.objects[i].subject = true;
}
void addLight(Scene &sc, V3 pos, V3 col, float power, bool key) {
    Light l;
    l.pos = pos;
    l.colour = col;
    l.power = power;
    l.key = key;
    sc.lights.push_back(l);
}

// ---- vocabulary rules ------------------------------------------------------
// Each rule adds the objects that word implies, at composition-appropriate
// positions. These are compositions, not photoreal models: a console is a box
// with a lit seam, a mug is a rounded box with a torus handle.

void ruleDesk(Scene &sc, float a = 1.0f) {
    Material wood = mat_of({0.26f, 0.18f, 0.12f}, 0.52f, 0.0f);
    wood.imperfection = 0.22f;
    // Deep enough that its front edge stays out of a tabletop frame: the edge
    // and the studio floor under it were the two bands that read as a mistake.
    addMatteBox(sc, {0, 0.74f, 0}, {3.00f, 0.045f, 1.70f}, wood, 0);
    addMatteBox(sc, {-2.1f, 0.36f, 0}, {0.05f, 0.36f, 0.85f}, mat_of({0.17f, 0.12f, 0.08f}, 0.65f, 0), 0);
    addMatteBox(sc, {2.1f, 0.36f, 0}, {0.05f, 0.36f, 0.85f}, mat_of({0.17f, 0.12f, 0.08f}, 0.65f, 0), 0);
}
void ruleConsole(Scene &sc, float a = 1.0f) {
    const size_t from = sc.objects.size();
    // A vertical tower, front face toward the camera: shell, recessed black
    // face, vertical light seam, and a plinth. Half-extents in metres.
    Material shell = mat_of({0.94f, 0.94f, 0.96f}, 0.30f, 0.0f);
    shell.imperfection = 0.12f;
    const V3 c{-0.42f, 0.975f, 0.0f};
    addMatteBox(sc, c, {0.16f, 0.21f, 0.13f}, shell, 0.0f);
    // Recessed black face, set just proud of the shell's front plane.
    addMatteBox(sc, {c.x, c.y, c.z - 0.128f}, {0.138f, 0.192f, 0.006f},
                mat_of({0.035f, 0.035f, 0.045f}, 0.42f, 0.15f), 0.0f);
    // The seam: the one element that makes the silhouette read as a console.
    addMatteBox(sc, {c.x - 0.144f, c.y, c.z - 0.130f}, {0.009f, 0.175f, 0.010f},
                mat_of({0.22f, 0.66f, 1.0f}, 0.20f, 0.0f, 1.15f), 0.0f);
    addMatteBox(sc, {c.x, c.y, c.z + 0.131f}, {0.10f, 0.14f, 0.004f},
                mat_of({0.06f, 0.06f, 0.07f}, 0.5f, 0.1f), 0.0f);
    addMatteBox(sc, {c.x, 0.775f, c.z}, {0.175f, 0.010f, 0.145f},
                mat_of({0.05f, 0.05f, 0.06f}, 0.65f, 0.05f), 0.0f);
    // The subject is the console, not the mug added beside it for scale. Letting
    // the ruler count as subject doubled the fitted radius and pushed the camera
    // back until the console was a thumbnail on an empty table.
    markSubjects(sc, from);
    addRoundBox(sc, {0.10f, 0.845f, -0.18f}, {0.072f, 0.080f, 0.072f}, 0.048f,
                mat_of({0.86f, 0.84f, 0.80f}, 0.45f, 0.0f));
    Object handle;
    handle.prim = TORUS;
    handle.pos = {0.180f, 0.845f, -0.18f};
    handle.size = {0.045f, 0.014f, 0.045f};
    handle.rotX = 1.5708f;
    handle.mat = mat_of({0.86f, 0.84f, 0.80f}, 0.45f, 0.0f);
    sc.objects.push_back(handle);
    sc.objectCount++;
    // A three-quarter view. Head-on, a console is a rectangle; the angled view is
    // what shows it as an object.
    sc.camPos = {1.55f, 1.25f, -3.20f};
    sc.camAt = {-0.10f, 0.95f, 0.0f};
    sc.focal = 1.85f;
}

void ruleBottle(Scene &sc, float a = 1.0f) {
    addRoundBox(sc, {1.25f, 0.90f, 0.15f}, {0.086f, 0.160f, 0.058f}, 0.054f,
                mat_of({0.10f, 0.16f, 0.28f}, 0.25f, 0), true);
    addRoundBox(sc, {1.25f, 1.10f, 0.15f}, {0.030f, 0.050f, 0.030f}, 0.024f,
                mat_of({0.85f, 0.85f, 0.88f}, 0.2f, 0.9f), true);
}
void ruleMug(Scene &sc, float a = 1.0f) {
    Material ceramic = mat_of({0.86f, 0.83f, 0.78f}, 0.42f, 0);
    // A little surface grain. A perfectly flat white face under a box light is a
    // uniform white shape; the grain is what puts a gradient back on it.
    ceramic.imperfection = 0.16f;
    addRoundBox(sc, {-1.15f, 0.88f, 0.35f}, {0.125f, 0.140f, 0.105f}, 0.085f, ceramic, true);
    Object h;
    h.prim = TORUS;
    // The handle is a ring in the XY plane, so it is seen face on: rotX turns a
    // flat torus upright toward the camera. (rotY leaves it lying on the desk,
    // which is why the old handle read as a disc.)
    h.pos = {-0.985f, 0.88f, 0.35f};
    h.size = {0.072f, 0.020f, 0.072f};
    h.rotX = 1.5708f;
    h.mat = ceramic;
    h.subject = true;
    sc.objects.push_back(h);
    sc.objectCount++;

}
void ruleBedroom(Scene &sc, float a = 1.0f) {
    const size_t from = sc.objects.size();
    sc.art.floorOn = true;
    sc.art.floor = {0.16f, 0.14f, 0.15f};
    addMatteBox(sc, {-1.7f, 0.30f, 0.9f}, {1.0f, 0.30f, 1.1f}, mat_of({0.42f, 0.38f, 0.44f}, 0.85f, 0));
    addMatteBox(sc, {-1.7f, 0.62f, 0.9f}, {1.0f, 0.06f, 1.1f}, mat_of({0.78f, 0.74f, 0.78f}, 0.9f, 0));
    addMatteBox(sc, {-2.6f, 0.30f, 1.9f}, {0.05f, 0.30f, 1.2f}, mat_of({0.30f, 0.27f, 0.32f}, 0.8f, 0));
    addMatteBox(sc, {-1.7f, 0.40f, 1.95f}, {1.05f, 0.40f, 0.05f}, mat_of({0.34f, 0.30f, 0.36f}, 0.8f, 0));
    addSphere(sc, {-2.55f, 1.05f, 0.5f}, 0.10f, mat_of({1.0f, 0.82f, 0.55f}, 0.3f, 0, 2.4f));
    markSubjects(sc, from);
}
void ruleStreet(Scene &sc, float a = 1.0f) {
    const size_t from = sc.objects.size();
    sc.art.floorOn = true;
    sc.art.floor = {0.06f, 0.07f, 0.09f};
    sc.art.bgTop = {0.03f, 0.05f, 0.09f};
    sc.art.bgBottom = {0.10f, 0.06f, 0.12f};
    sc.art.fog = 0.09f;
    addRoundBox(sc, {-1.6f, 1.6f, 2.2f}, {0.050f, 1.60f, 0.050f}, 0.032f,
                mat_of({0.20f, 0.21f, 0.23f}, 0.6f, 0.3f));
    addSphere(sc, {-1.6f, 3.15f, 2.2f}, 0.13f, mat_of({1.0f, 0.88f, 0.62f}, 0.2f, 0, 3.0f));
    addRoundBox(sc, {1.9f, 1.2f, 3.4f}, {0.040f, 1.20f, 0.040f}, 0.026f,
                mat_of({0.18f, 0.19f, 0.21f}, 0.6f, 0.3f));
    addSphere(sc, {1.9f, 2.35f, 3.4f}, 0.10f, mat_of({0.70f, 0.90f, 1.0f}, 0.2f, 0, 2.2f));
    addMatteBox(sc, {0.4f, 0.55f, 4.6f}, {1.4f, 0.55f, 0.9f}, mat_of({0.14f, 0.14f, 0.16f}, 0.7f, 0));
    addLight(sc, {-1.6f, 3.0f, 2.2f}, {1.0f, 0.82f, 0.55f}, 7.5f, true);
    addLight(sc, {1.6f, 2.4f, 2.0f}, {0.55f, 0.72f, 1.0f}, 2.4f, false);
    markSubjects(sc, from);
    // The block behind the subject. Added after marking so the camera still
    // frames the street furniture, and the skyline stays scenery. Without it
    // the "street" was two lamps standing in a blue void.
    const Material facade = mat_of({0.055f, 0.062f, 0.078f}, 0.72f, 0.0f);
    for (int i = 0; i < 6; ++i) {
        const float bx = -12.5f + 5.0f * static_cast<float>(i) + 0.8f * hash3(i, 2, 5);
        const float bh = 4.5f + 6.0f * hash3(i, 9, 4);
        const float bz = 12.0f + 4.0f * hash3(i, 4, 8);
        addMatteBox(sc, {bx, bh * 0.5f, bz}, {2.1f, bh * 0.5f, 1.7f}, facade, 0.0f);
        for (int w = 0; w < 4; ++w) {
            const float wy = 1.5f + 1.6f * static_cast<float>(w);
            if (wy > bh - 0.9f) break;
            if (hash3(i, w, 17) < 0.42f) continue;
            const float wx = bx - 1.0f + 0.85f * static_cast<float>(w % 3);
            const V3 wc = hash3(i, w, 31) > 0.28f ? V3{1.0f, 0.78f, 0.46f}
                                                  : V3{0.55f, 0.78f, 1.0f};
            addMatteBox(sc, {wx, wy, bz - 1.72f}, {0.15f, 0.22f, 0.02f},
                        mat_of(wc, 0.30f, 0.0f, 1.7f), 0.0f);
        }
    }
    // Lane dashes: perspective cues on the wet road, which otherwise read as a
    // flat sheet of nothing.
    const Material paint = mat_of({0.52f, 0.50f, 0.44f}, 0.62f, 0.0f);
    for (int i = 0; i < 6; ++i)
        addMatteBox(sc, {0.55f, 0.006f, -2.0f + 2.4f * static_cast<float>(i)},
                    {0.055f, 0.004f, 0.55f}, paint, 0.0f);
}
void ruleStudio(Scene &sc, float a = 1.0f) {
    sc.art.seamless = true;
    // A studio sweep with a real falloff. Flat 0.9 white across the whole frame
    // is what made product renders read as a grey void once exposure moved.
    sc.art.bgTop = {0.78f, 0.78f, 0.80f};
    sc.art.bgBottom = {0.56f, 0.57f, 0.60f};
    sc.art.floor = {0.70f, 0.70f, 0.72f};
    sc.art.vignette = 0.30f;
    sc.art.contrast *= 1.06f;
    addLight(sc, {-2.6f, 3.4f, -2.2f}, {1.0f, 0.98f, 0.95f}, 6.0f, true);
    addLight(sc, {3.2f, 2.2f, -1.0f}, {0.80f, 0.88f, 1.0f}, 2.6f, false);
    addLight(sc, {0.0f, 1.4f, 3.2f}, {0.95f, 0.95f, 1.0f}, 1.4f, false);
}
void ruleNight(Scene &sc, float a = 1.0f) {
    sc.art.bgTop = {0.02f, 0.03f, 0.06f};
    sc.art.bgBottom = {0.005f, 0.01f, 0.02f};
    sc.art.floor = {0.05f, 0.05f, 0.07f};
    sc.art.vignette = 0.45f;
    sc.art.fog = 0.05f;
    sc.exposure = 1.35f;
}
void ruleRain(Scene &sc, float a = 1.0f) {
    sc.art.floor = {0.04f, 0.05f, 0.07f};
    sc.art.fog = 0.14f;
    for (int i = 0; i < 26; ++i) {
        const float x = -3.4f + 6.8f * hash3(i, 7, 3);
        const float z = -1.0f + 6.5f * hash3(i, 11, 5);
        addMatteBox(sc, {x, 1.2f + 2.2f * hash3(i, 3, 9), z}, {0.004f, 0.22f, 0.004f},
                    mat_of({0.75f, 0.82f, 0.95f}, 0.15f, 0, 0.5f));
    }
}
void ruleLamp(Scene &sc, float a = 1.0f) {
    addRoundBox(sc, {-1.95f, 0.78f, -0.45f}, {0.036f, 0.30f, 0.036f}, 0.030f,
                mat_of({0.20f, 0.20f, 0.22f}, 0.4f, 0.6f));
    addSphere(sc, {-1.95f, 1.12f, -0.45f}, 0.09f, mat_of({1.0f, 0.85f, 0.62f}, 0.3f, 0, 2.2f));
    addLight(sc, {-1.95f, 1.15f, -0.45f}, {1.0f, 0.80f, 0.55f}, 3.2f, true);
}
void rulePedestal(Scene &sc, float a = 1.0f) {
    addRoundBox(sc, {0, 0.42f, 0}, {0.62f, 0.42f, 0.62f}, 0.13f,
                mat_of({0.82f, 0.82f, 0.85f}, 0.55f, 0));
    sc.camPos = {0.0f, 1.25f, -4.2f};
    sc.camAt = {0.0f, 0.95f, 0.0f};
    sc.focal = 1.9f;
}
void rulePortrait(Scene &sc, float a = 1.0f) {
    const size_t from = sc.objects.size();
    // A figure built from spheres, rounded boxes and a tapered box torso, then
    // welded by smooth union so the joins disappear. Identity is in the
    // parameters (hair, skin, outfit), so the same
    // character name renders the same person at every seed.
    const V3 skin = sc.charOn ? sc.charSkin : V3{0.88f, 0.75f, 0.68f};
    const V3 hair = sc.charOn ? sc.charHair : V3{0.20f, 0.15f, 0.22f};
    const V3 cloth = sc.charOn ? sc.charOutfit : V3{0.22f, 0.24f, 0.34f};
    const V3 eyeCol = sc.charOn ? mix3(sc.charHair, {0.15f, 0.12f, 0.10f}, 0.45f)
                                : V3{0.26f, 0.18f, 0.14f};
    const Material mSkin = mat_of(skin, 0.62f, 0.0f);
    const Material mHair = mat_of(hair, 0.38f, 0.0f);
    const Material mCloth = mat_of(cloth, 0.82f, 0.0f);
    const Material mSclera = mat_of({0.97f, 0.96f, 0.96f}, 0.34f, 0.0f);
    const Material mIris = mat_of(eyeCol, 0.22f, 0.0f);
    const Material mPupil = mat_of({0.05f, 0.05f, 0.07f}, 0.20f, 0.0f);
    const Material mGlint = mat_of({1.0f, 1.0f, 1.0f}, 0.15f, 0.0f, 0.55f);
    const Material mMouth = mat_of(mix3(skin, {0.52f, 0.20f, 0.24f}, 0.55f), 0.52f, 0.0f);
    const Material mShoe = mat_of(mix3(cloth, {0.05f, 0.05f, 0.07f}, 0.7f), 0.42f, 0.0f);

    // --- head: cranium, tapered jaw, ears, neck
    const float headY = 1.62f;
    addSphere(sc, {0.0f, headY, 0.0f}, 0.155f, mSkin);
    addSphere(sc, {0.0f, headY - 0.072f, -0.006f}, 0.104f, mSkin); // jaw
    addSphere(sc, {0.0f, headY - 0.118f, -0.016f}, 0.052f, mSkin); // chin
    addSphere(sc, {-0.150f, headY - 0.005f, 0.004f}, 0.030f, mSkin);
    addSphere(sc, {0.150f, headY - 0.005f, 0.004f}, 0.030f, mSkin);
    addRoundBox(sc, {0.0f, headY - 0.205f, 0.012f}, {0.049f, 0.060f, 0.049f}, 0.038f, mSkin);
    // cranium, jaw, chin, ears and neck become one surface
    soften(sc, from, 0.022f);
    const size_t hairFrom = sc.objects.size();

    // --- hair: crown with a fringe, back mass, face-framing locks, length behind
    addSphere(sc, {0.0f, headY + 0.088f, 0.044f}, 0.168f, mHair);   // crown + fringe
    addSphere(sc, {0.0f, headY - 0.010f, 0.052f}, 0.174f, mHair);   // back and sides
    addMatteBox(sc, {0.0f, headY + 0.132f, -0.052f}, {0.140f, 0.024f, 0.070f}, mHair);
    // A straight fringe sits on the hairline. Both a slab at eye level and a
    // row of spheres were tried and both read as a visor; the flat fringe is
    // the only shape that stays quiet at this scale.
    addRoundBox(sc, {-0.150f, headY - 0.048f, -0.026f}, {0.026f, 0.075f, 0.026f}, 0.021f, mHair);
    addRoundBox(sc, {0.150f, headY - 0.048f, -0.026f}, {0.026f, 0.075f, 0.026f}, 0.021f, mHair);
    addRoundBox(sc, {-0.157f, headY - 0.170f, 0.014f}, {0.036f, 0.092f, 0.036f}, 0.030f, mHair);
    addRoundBox(sc, {0.157f, headY - 0.170f, 0.014f}, {0.036f, 0.092f, 0.036f}, 0.030f, mHair);
    addSphere(sc, {0.0f, headY + 0.010f, 0.150f}, 0.100f, mHair);   // ponytail volume
    // locks and mass flow into the skull instead of sitting on it
    soften(sc, hairFrom, 0.016f);

    // --- face: sclera, iris, pupil, glint, lids, brows, nose, mouth
    const float eyeY = headY + 0.018f;
    for (int side = -1; side <= 1; side += 2) {
        const float ex = 0.058f * static_cast<float>(side);
        // The eye is flat paint on the face, not a ball in a socket. Spheres
        // sitting proud of the skull are what read as googly eyes; a shallow
        // box at the face plane with the iris on top reads as an anime eye.
        const float zf = -0.1450f;
        addMatteBox(sc, {ex, eyeY, zf}, {0.032f, 0.019f, 0.0045f}, mSclera);
        addMatteBox(sc, {ex, eyeY - 0.001f, zf - 0.005f}, {0.016f, 0.017f, 0.003f}, mIris);
        addMatteBox(sc, {ex, eyeY - 0.001f, zf - 0.0075f}, {0.008f, 0.010f, 0.002f}, mPupil);
        addMatteBox(sc, {ex - 0.006f * static_cast<float>(side), eyeY + 0.009f, zf - 0.009f},
                    {0.005f, 0.005f, 0.0015f}, mGlint);
        // upper lash: a bold hair-coloured line, which is what reads as anime
        addMatteBox(sc, {ex, eyeY + 0.022f, zf - 0.002f}, {0.036f, 0.006f, 0.005f}, mHair);
        // Brows sit on the forehead, which is a little further back than the
        // eye plane; floating them in front of the face was the other tell.
        const float browY = eyeY + 0.052f + (sc.expression == 3 ? 0.004f * static_cast<float>(side) : 0.0f);
        addMatteBox(sc, {ex, browY, -0.127f}, {0.027f, 0.0035f, 0.004f}, mHair);
    }
    addSphere(sc, {0.0f, headY - 0.052f, -0.140f}, 0.010f, mat_of(mix3(skin, {0.6f, 0.45f, 0.42f}, 0.35f), 0.6f, 0.0f));

    // mouth: width and corner height carry the expression
    const float mouthY = headY - 0.098f;
    const float mouthW = sc.expression == 1 ? 0.032f : sc.expression == 2 ? 0.020f : 0.026f;
    const float lift = sc.expression == 1 ? 0.007f : sc.expression == 3 ? -0.005f : 0.0f;
    addMatteBox(sc, {0.0f, mouthY, -0.127f}, {mouthW, 0.0035f, 0.004f}, mMouth);
    addMatteBox(sc, {-mouthW, mouthY + lift, -0.125f}, {0.004f, 0.0035f, 0.003f}, mMouth);
    addMatteBox(sc, {mouthW, mouthY + lift, -0.125f}, {0.004f, 0.0035f, 0.003f}, mMouth);

    // --- torso: shoulders, tapered chest, waist, collar
    const size_t torsoFrom = sc.objects.size();
    addMatteBox(sc, {0.0f, 1.235f, 0.0f}, {0.120f, 0.165f, 0.076f}, mCloth);
    addMatteBox(sc, {0.0f, 1.060f, 0.0f}, {0.108f, 0.045f, 0.072f}, mCloth);
    addMatteBox(sc, {0.0f, 0.985f, 0.0f}, {0.122f, 0.055f, 0.078f}, mCloth);
    addSphere(sc, {-0.152f, 1.345f, 0.0f}, 0.074f, mCloth);
    addSphere(sc, {0.152f, 1.345f, 0.0f}, 0.074f, mCloth);
    Object collar;
    collar.prim = TORUS;
    collar.pos = {0.0f, 1.395f, 0.010f};
    collar.size = {0.066f, 0.015f, 0.066f};
    collar.rotX = 1.5708f;
    collar.mat = mCloth;
    sc.objects.push_back(collar);
    sc.objectCount++;

    // --- arms: upper, forearm, hand
    for (int side = -1; side <= 1; side += 2) {
        const float sx = 0.196f * static_cast<float>(side);
        addRoundBox(sc, {sx, 1.245f, 0.012f}, {0.043f, 0.100f, 0.043f}, 0.036f, mCloth);
        addRoundBox(sc, {sx + 0.006f * static_cast<float>(side), 1.075f, 0.004f},
                    {0.036f, 0.082f, 0.036f}, 0.030f, mCloth);
        addSphere(sc, {sx + 0.008f * static_cast<float>(side), 0.985f, 0.000f}, 0.036f, mSkin);
    }
    // chest, waist, shoulders and sleeves are one body
    soften(sc, torsoFrom, 0.015f);
    // Head, hair and shoulders are the subject; legs are not, so a portrait
    // frames the face instead of shrinking the figure to fit the shoes.
    markSubjects(sc, from);

    // --- legs and shoes
    const size_t legFrom = sc.objects.size();
    for (int side = -1; side <= 1; side += 2) {
        const float lx = 0.066f * static_cast<float>(side);
        addRoundBox(sc, {lx, 0.800f, 0.0f}, {0.058f, 0.150f, 0.058f}, 0.046f, mCloth);
        addRoundBox(sc, {lx, 0.545f, -0.004f}, {0.044f, 0.150f, 0.044f}, 0.036f, mCloth);
        addMatteBox(sc, {lx, 0.352f, -0.022f}, {0.048f, 0.042f, 0.098f}, mShoe);
    }
    soften(sc, legFrom, 0.018f);

    sc.camPos = {0.0f, 1.50f, -1.15f};
    sc.camAt = {0.0f, 1.44f, 0.0f};
    sc.focal = 1.55f;
    sc.art.seamless = true;
    sc.art.bgTop = {0.74f, 0.70f, 0.74f};
    sc.art.bgBottom = {0.52f, 0.48f, 0.54f};
}

// ---- light rigs: one physical rig per story beat ---------------------------
void ruleGoldenHour(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.bgTop = mix3(sc.art.bgTop, {0.36f, 0.19f, 0.10f}, t);
    sc.art.bgBottom = mix3(sc.art.bgBottom, {0.12f, 0.07f, 0.06f}, t);
    addLight(sc, {-3.2f, 1.1f, 2.9f}, {1.0f, 0.62f, 0.30f}, mixf(0.0f, 7.0f, t), true);
    addLight(sc, {2.6f, 2.2f, -1.6f}, {0.55f, 0.62f, 0.95f}, mixf(0.0f, 1.2f, t), false);
    sc.exposure *= mixf(1.0f, 1.05f, t);
}
void ruleOvercast(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.bgTop = mix3(sc.art.bgTop, {0.62f, 0.64f, 0.66f}, t);
    sc.art.bgBottom = mix3(sc.art.bgBottom, {0.44f, 0.46f, 0.48f}, t);
    sc.art.contrast = mixf(sc.art.contrast, 0.92f, t);
    addLight(sc, {0.0f, 5.5f, -1.0f}, {0.95f, 0.97f, 1.0f}, mixf(0.0f, 4.2f, t), true);
    addLight(sc, {0.0f, 2.0f, -4.0f}, {0.85f, 0.88f, 0.95f}, mixf(0.0f, 1.6f, t), false);
}
void ruleUnderwater(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.bgTop = mix3(sc.art.bgTop, {0.06f, 0.32f, 0.40f}, t);
    sc.art.bgBottom = mix3(sc.art.bgBottom, {0.01f, 0.09f, 0.16f}, t);
    sc.art.fog = std::min(0.30f, sc.art.fog + 0.10f * t);
    addLight(sc, {0.0f, 6.0f, -1.0f}, {0.55f, 0.92f, 1.0f}, mixf(0.0f, 4.6f, t), true);
    addLight(sc, {-2.0f, 4.5f, 1.5f}, {0.35f, 0.85f, 0.95f}, mixf(0.0f, 2.0f, t), false);
}
void ruleNeonRig(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.bgTop = mix3(sc.art.bgTop, {0.05f, 0.03f, 0.10f}, t);
    addLight(sc, {-2.6f, 2.0f, 1.8f}, {1.0f, 0.25f, 0.72f}, mixf(0.0f, 5.0f, t), true);
    addLight(sc, {2.4f, 1.7f, 0.8f}, {0.20f, 0.90f, 1.0f}, mixf(0.0f, 3.6f, t), false);
}
void ruleFisheye(Scene &sc, float a = 1.0f) { sc.lens = 0.10f + 0.25f * clamp01(a); }
void ruleDutch(Scene &sc, float a = 1.0f) { sc.roll = 0.16f * clamp01(a); }
void ruleTopDown(Scene &sc, float a = 1.0f) {
    const V3 rel = sc.camPos - sc.camAt;
    const float d = std::sqrt(dot(rel, rel));
    sc.camPos = sc.camAt + V3{0.0f, std::max(d, 1.0f), 0.001f};
}

void ruleLowAngle(Scene &sc, float a = 1.0f) {
    sc.camPos.y = std::max(0.22f, sc.camPos.y - 0.75f);
    sc.camAt.y = sc.camPos.y + 0.55f;
}
// These zoom the camera relative to the subject, so they refine whatever
// composition the other rules built instead of replacing it.
void ruleWide(Scene &sc, float a = 1.0f) {
    const V3 rel = sc.camPos - sc.camAt;
    sc.camPos = sc.camAt + rel * 1.55f;
    sc.focal *= 0.92f;
}
void ruleClose(Scene &sc, float a = 1.0f) {
    const V3 rel = sc.camPos - sc.camAt;
    sc.camPos = sc.camAt + rel * 0.76f;
    sc.focal *= 1.06f;
}

void ruleWarm(Scene &sc, float a = 1.0f) {
    sc.art.bgTop = {0.16f, 0.10f, 0.07f};
    sc.art.bgBottom = {0.06f, 0.04f, 0.03f};
    sc.art.floor = {0.15f, 0.10f, 0.08f};
}
void ruleCool(Scene &sc, float a = 1.0f) {
    sc.art.bgTop = {0.05f, 0.07f, 0.12f};
    sc.art.bgBottom = {0.02f, 0.03f, 0.05f};
    sc.art.floor = {0.07f, 0.08f, 0.10f};
}
void ruleInk(Scene &sc, float a = 1.0f) {
    sc.art.bgTop = {0.93f, 0.92f, 0.89f};
    sc.art.bgBottom = {0.86f, 0.85f, 0.82f};
    sc.art.floor = {0.90f, 0.89f, 0.86f};
    sc.art.seamless = true;
    sc.art.vignette = 0.22f;
    sc.exposure = 1.02f;
}


// ---- surface finish -------------------------------------------------------
// These change what things are made of, so they read the weight directly: the
// effect is a lerp toward the finish, and the weight is its share.
void ruleGlossy(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    for (Object &o : sc.objects)
        o.mat.rough = mixf(o.mat.rough, std::max(0.05f, o.mat.rough * 0.40f), t);
}
void ruleMatte(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    for (Object &o : sc.objects) {
        o.mat.rough = mixf(o.mat.rough, std::min(0.95f, o.mat.rough * 1.45f + 0.12f), t);
        o.mat.metal = mixf(o.mat.metal, 0.0f, t);
    }
}
void ruleMetallic(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    for (Object &o : sc.objects) {
        o.mat.metal = mixf(o.mat.metal, 0.88f, t);
        o.mat.rough = mixf(o.mat.rough, 0.26f, t);
    }
}
void ruleGlass(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    for (Object &o : sc.objects) {
        o.mat.rough = mixf(o.mat.rough, 0.04f, t);
        o.mat.metal = mixf(o.mat.metal, 0.0f, t);
        o.mat.albedo = mix3(o.mat.albedo, {0.86f, 0.90f, 0.94f}, 0.55f * t);
    }
}
void ruleCeramic(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    for (Object &o : sc.objects) {
        o.mat.rough = mixf(o.mat.rough, 0.60f, t);
        o.mat.metal = mixf(o.mat.metal, 0.0f, t);
    }
}

// ---- light direction ------------------------------------------------------
void ruleSoftLight(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.vignette = mixf(sc.art.vignette, 0.15f, t);
    sc.exposure *= mixf(1.0f, 1.10f, t);
    // A broad fill from the camera side: soft light is fill light.
    addLight(sc, sc.camPos + V3{0.6f, 0.9f, 0.4f}, {0.94f, 0.96f, 1.0f}, mixf(0.0f, 2.1f, t), false);
}
void ruleBacklit(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    const V3 behind = sc.camAt + (sc.camAt - sc.camPos) * 0.55f;
    addLight(sc, behind + V3{0.0f, 0.6f, 0.0f}, {1.0f, 0.92f, 0.80f}, mixf(0.0f, 5.2f, t), false);
    sc.art.vignette = mixf(sc.art.vignette, 0.45f, t * 0.7f);
}
void ruleDramatic(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.vignette = mixf(sc.art.vignette, 0.50f, t);
    sc.art.contrast = mixf(sc.art.contrast, 1.22f, t);
    for (Light &l : sc.lights) l.power *= l.key ? mixf(1.0f, 1.20f, t) : mixf(1.0f, 0.55f, t);
}
void ruleBokeh(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.fog = std::min(0.22f, sc.art.fog + 0.06f * t);
    sc.art.vignette = mixf(sc.art.vignette, 0.40f, t * 0.8f);
}
void ruleCinematic(Scene &sc, float a = 1.0f) {
    const float t = clamp01(a);
    sc.art.vignette = mixf(sc.art.vignette, 0.50f, t);
    sc.art.contrast = mixf(sc.art.contrast, 1.15f, t);
    sc.art.bgTop = mix3(sc.art.bgTop, {0.07f, 0.08f, 0.12f}, 0.35f * t);
    const V3 rel = sc.camPos - sc.camAt;
    sc.camPos = sc.camAt + rel * mixf(1.0f, 1.12f, t);
}
void ruleFilmGrain(Scene &sc, float a = 1.0f) {
    sc.art.grain = mixf(sc.art.grain, 0.024f, clamp01(a));
}

struct Rule {
    const char *words;
    void (*fn)(Scene &, float);
};

const Rule kRules[] = {
    {"desk", ruleDesk},
    {"table", ruleDesk},
    {"ps5", ruleConsole},
    {"console", ruleConsole},
    {"playstation", ruleConsole},
    {"bottle", ruleBottle},
    {"mug", ruleMug},
    {"cup", ruleMug},
    {"bedroom", ruleBedroom},
    {"bed", ruleBedroom},
    {"street", ruleStreet},
    {"city", ruleStreet},
    {"rain", ruleRain},
    {"studio", ruleStudio},
    {"product", ruleStudio},
    {"night", ruleNight},
    {"lamp", ruleLamp},
    {"pedestal", rulePedestal},
    {"portrait", rulePortrait},
    {"character", rulePortrait},
    {"face", rulePortrait},
    {"low angle", ruleLowAngle},
    {"wide", ruleWide},
    {"close", ruleClose},
    {"warm", ruleWarm},
    {"cool", ruleCool},
    {"ink", ruleInk},
    {"glossy", ruleGlossy},
    {"matte", ruleMatte},
    {"metallic", ruleMetallic},
    {"glass", ruleGlass},
    {"ceramic", ruleCeramic},
    {"soft light", ruleSoftLight},
    {"backlit", ruleBacklit},
    {"dramatic", ruleDramatic},
    {"bokeh", ruleBokeh},
    {"cinematic", ruleCinematic},
    {"film grain", ruleFilmGrain},
    {"studio light", ruleStudio},
    {"golden hour", ruleGoldenHour},
    {"overcast", ruleOvercast},
    {"underwater", ruleUnderwater},
    {"neon rig", ruleNeonRig},
    {"fisheye", ruleFisheye},
    {"dutch angle", ruleDutch},
    {"top down", ruleTopDown},
};

// ---- prompt directives ----------------------------------------------------
// The prompt compiler (server/rust/src/prompt.rs) hands over a description in
// two parts: `token*weight,token*weight` and `#key=value;...` parameters. The
// weights are the PixAI-style tag weights; the parameters are the weighted
// votes already resolved (shot, temperature, contrast, ...).

struct Directive {
    std::vector<std::pair<std::string, float>> tokens;
    float shot = 0.0f;
    float temp = 0.0f;
    float contrast = 1.0f;
    float saturation = 1.0f;
    float detail = 1.0f;
    float grain = 0.006f;
    float fog = 0.02f;
    float exposure = 1.0f;
    int shade = 0;
    int module = 0;
    float lens = 0.0f;
    float roll = 0.0f;
    int expression = 0;
    bool paletteOn = false;
    V3 palA{0.0f, 0.0f, 0.0f}, palB{0.5f, 0.5f, 0.5f}, palC{1.0f, 1.0f, 1.0f};
    bool charOn = false;
    V3 charHair{0.16f, 0.13f, 0.18f}, charSkin{0.88f, 0.75f, 0.68f},
        charOutfit{0.20f, 0.22f, 0.32f};
};

V3 hexToV3(const std::string &hex, V3 fallback) {
    if (hex.size() != 7 || hex[0] != '#') return fallback;
    auto nib = [](char c) -> int {
        if (c >= '0' && c <= '9') return c - '0';
        if (c >= 'a' && c <= 'f') return c - 'a' + 10;
        if (c >= 'A' && c <= 'F') return c - 'A' + 10;
        return -1;
    };
    int v[6];
    for (int i = 0; i < 6; ++i) {
        v[i] = nib(hex[i + 1]);
        if (v[i] < 0) return fallback;
    }
    return {(v[0] * 16 + v[1]) / 255.0f, (v[2] * 16 + v[3]) / 255.0f,
            (v[4] * 16 + v[5]) / 255.0f};
}

std::string trimmed(const std::string &s) {
    size_t a = 0, b = s.size();
    while (a < b && std::isspace(static_cast<unsigned char>(s[a]))) ++a;
    while (b > a && std::isspace(static_cast<unsigned char>(s[b - 1]))) --b;
    return s.substr(a, b - a);
}

Directive parseDirective(const std::string &raw) {
    Directive d;
    std::string body = raw;
    const size_t hash = raw.find('#');
    if (hash != std::string::npos) {
        body = raw.substr(0, hash);
        const std::string ps = raw.substr(hash + 1);
        size_t i = 0;
        while (i < ps.size()) {
            const size_t semi = ps.find(';', i);
            const std::string kv = trimmed(ps.substr(i, semi == std::string::npos ? std::string::npos : semi - i));
            const size_t eq = kv.find('=');
            if (eq != std::string::npos) {
                const std::string k = trimmed(kv.substr(0, eq));
                const float v = std::strtof(kv.c_str() + eq + 1, nullptr);
                if (k == "shot") d.shot = v;
                else if (k == "temp") d.temp = v;
                else if (k == "contrast") d.contrast = v;
                else if (k == "sat") d.saturation = v;
                else if (k == "detail") d.detail = v;
                else if (k == "grain") d.grain = v;
                else if (k == "fog") d.fog = v;
                else if (k == "exposure") d.exposure = v;
                else if (k == "lens") d.lens = v;
                else if (k == "roll") d.roll = v;
                else if (k == "expr") d.expression = static_cast<int>(v);
                else if (k == "shade") {
                    const std::string mode = trimmed(kv.substr(eq + 1));
                    d.shade = mode == "cel" ? 1 : mode == "manga" ? 2 : mode == "painterly" ? 3
                            : mode == "cg" ? 4 : mode == "flat" ? 5 : mode == "lineart" ? 6 : 0;
                } else if (k == "module") {
                    // A module is a named assembly of parameters, not a model:
                    // "hanami" is this engine's anime grade 1, "hanami hq" is
                    // grade 2 (the high-quality finish).
                    const std::string mode = trimmed(kv.substr(eq + 1));
                    d.module = (mode == "hanami hq" || mode == "hanami-hq") ? 2
                             : (mode == "hanami" ? 1 : 0);
                } else if (k == "pal" || k == "charhair" || k == "charskin" || k == "charoutfit") {
                    const std::string hex = trimmed(kv.substr(eq + 1));
                    if (k == "pal") {
                        d.paletteOn = true;
                        std::vector<std::string> parts;
                        size_t from = 0;
                        for (;;) {
                            const size_t bar = hex.find('|', from);
                            parts.push_back(hex.substr(from, bar == std::string::npos ? std::string::npos : bar - from));
                            if (bar == std::string::npos) break;
                            from = bar + 1;
                        }
                        if (parts.size() >= 3) {
                            d.palA = hexToV3(parts[0], d.palA);
                            d.palB = hexToV3(parts[1], d.palB);
                            d.palC = hexToV3(parts[2], d.palC);
                        }
                    } else if (k == "charhair") { d.charOn = true; d.charHair = hexToV3(hex, d.charHair); }
                    else if (k == "charskin") { d.charOn = true; d.charSkin = hexToV3(hex, d.charSkin); }
                    else { d.charOn = true; d.charOutfit = hexToV3(hex, d.charOutfit); }
                }
            }
            if (semi == std::string::npos) break;
            i = semi + 1;
        }
    }
    size_t i = 0;
    while (i <= body.size()) {
        const size_t comma = body.find(',', i);
        std::string item = body.substr(i, comma == std::string::npos ? std::string::npos : comma - i);
        float w = 1.0f;
        const size_t star = item.rfind('*');
        if (star != std::string::npos) {
            w = std::strtof(item.c_str() + star + 1, nullptr);
            item = item.substr(0, star);
        }
        std::string tok = trimmed(item);
        for (char &c : tok) c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        if (!tok.empty()) d.tokens.emplace_back(tok, w > 0.0f ? w : 1.0f);
        if (comma == std::string::npos) break;
        i = comma + 1;
    }
    return d;
}

// The scene fields a rule may touch, so a weighted rule can be applied as a
// fraction of its full effect instead of all-or-nothing.
struct Snapshot {
    Art art;
    float exposure;
    V3 camPos, camAt;
    float focal;
};

Snapshot snapOf(const Scene &sc) { return Snapshot{sc.art, sc.exposure, sc.camPos, sc.camAt, sc.focal}; }

void blendTo(Scene &sc, const Snapshot &b, float a) {
    const float t = std::min(std::max(a, 0.0f), 1.8f);
    sc.art.bgTop = mix3(b.art.bgTop, sc.art.bgTop, t);
    sc.art.bgBottom = mix3(b.art.bgBottom, sc.art.bgBottom, t);
    sc.art.floor = mix3(b.art.floor, sc.art.floor, t);
    sc.art.vignette = mixf(b.art.vignette, sc.art.vignette, t);
    sc.art.grain = mixf(b.art.grain, sc.art.grain, t);
    sc.art.fog = mixf(b.art.fog, sc.art.fog, t);
    sc.art.contrast = mixf(b.art.contrast, sc.art.contrast, t);
    sc.art.saturation = mixf(b.art.saturation, sc.art.saturation, t);
    sc.art.floorOn = t >= 0.5f ? sc.art.floorOn : b.art.floorOn;
    sc.art.seamless = t >= 0.5f ? sc.art.seamless : b.art.seamless;
    sc.exposure = mixf(b.exposure, sc.exposure, t);
    sc.camPos = mix3(b.camPos, sc.camPos, t);
    sc.camAt = mix3(b.camAt, sc.camAt, t);
    sc.focal = mixf(b.focal, sc.focal, t);
}

Scene interpret(const std::string &raw) {
    Scene sc;
    std::string lowered;
    lowered.reserve(raw.size());
    for (char c : raw) lowered.push_back(static_cast<char>(std::tolower(static_cast<unsigned char>(c))));

    const Directive d = parseDirective(lowered);

    for (const auto &tk : d.tokens) {
        for (const Rule &r : kRules) {
            if (!hasWord(tk.first, r.words)) continue;
            const Snapshot before = snapOf(sc);
            r.fn(sc, tk.second);
            blendTo(sc, before, tk.second);
        }
    }

    // Something to look at when the prompt matched nothing.
    if (sc.objects.empty()) {
        const Snapshot before = snapOf(sc);
        rulePedestal(sc, 1.0f);
        blendTo(sc, before, 1.0f);
        addSphere(sc, {0.0f, 1.05f, 0.0f}, 0.26f, mat_of({0.55f, 0.58f, 0.66f}, 0.28f, 0.7f), true);
    }

    // Auto-frame. Every composition rule places objects in metres, and those
    // numbers were written for a particular lens; without this the subject
    // drifts to an edge. The camera is solved to fit the subject set, which is
    // also the honest version of "framing": geometry, not taste.
    {
        // The rules flag what the picture is about. Scenery (a desk, a floor, a
        // room) is not the subject even when it is small, and a subject is one
        // even when it is a 13 cm mug. Older prompts with no flagged rule fall
        // back to the small objects, which is still a better guess than every
        // object in the scene.
        std::vector<const Object *> subject;
        for (const Object &o : sc.objects)
            if (o.subject) subject.push_back(&o);
        if (subject.empty()) {
            for (const Object &o : sc.objects) {
                const float mx = std::max(o.size.x, std::max(o.size.y, o.size.z));
                if (mx > 0.0f && mx < 0.9f) subject.push_back(&o);
            }
        }
        if (subject.empty()) {
            for (const Object &o : sc.objects) subject.push_back(&o);
        }
        if (!subject.empty()) {
            V3 centre{0.0f, 0.0f, 0.0f};
            for (const Object *o : subject) centre = centre + o->pos;
            centre = centre * (1.0f / static_cast<float>(subject.size()));

            float radius = 0.16f;
            for (const Object *o : subject) {
                const float mx = std::max(o->size.x, std::max(o->size.y, o->size.z));
                const V3 dpos = o->pos - centre;
                radius = std::max(radius, std::sqrt(dot(dpos, dpos)) + mx * 0.85f);
            }

            const float fov = 2.0f * std::atan(1.0f / std::max(sc.focal, 0.2f));
            // The shot vote moves the camera in, but a heavy "wide shot" must
            // not push the subject into a distant speck either.
            const float k = std::min(std::max(std::exp(-d.shot * 0.45f), 0.60f), 1.30f);
            // 2.0 of the fitted radius: subject large in frame, with the room
            // still readable. 1.12 was a macro lens; 2.2 was a thumbnail.
            float dist = radius / std::tan(fov * 0.5f) * 2.0f * k;
            dist = std::min(std::max(dist, 0.35f), 16.0f);

            V3 dir = sc.camPos - sc.camAt;
            if (std::fabs(dir.x) + std::fabs(dir.y) + std::fabs(dir.z) < 1e-4f) dir = {0.0f, 0.35f, -1.0f};
            dir = norm(dir);
            if (dir.y < 0.18f) {
                dir.y = 0.25f;
                dir = norm(dir);
            }
            // Keep the frame off the floor: lift the subject a little above the
            // camera's sight line, the way a tabletop photograph is taken.
            sc.camAt = centre + V3{0.0f, 0.04f, 0.0f};
            sc.camPos = sc.camAt + dir * dist;
        }
    }

    if (sc.lights.empty()) {
        addLight(sc, {-2.1f, 2.15f, -2.35f}, {1.0f, 0.96f, 0.90f}, 3.4f, true);
        addLight(sc, {3.0f, 1.9f, -1.4f}, {0.66f, 0.76f, 1.0f}, 1.5f, false);
        addLight(sc, {0.4f, 2.4f, 2.8f}, {0.85f, 0.90f, 1.0f}, 2.2f, false);
    }

    // Temperature vote: cool lifts blue and lowers red, warm the reverse. The
    // lights move first because they set the mood, then the sky follows them.
    if (d.temp != 0.0f) {
        for (Light &l : sc.lights) {
            l.colour.x = clamp01(l.colour.x * (1.0f - 0.22f * d.temp));
            l.colour.z = clamp01(l.colour.z * (1.0f + 0.26f * d.temp));
        }
        sc.art.bgTop = {
            clamp01(sc.art.bgTop.x * (1.0f - 0.18f * d.temp)),
            clamp01(sc.art.bgTop.y * (1.0f - 0.05f * std::fabs(d.temp))),
            clamp01(sc.art.bgTop.z * (1.0f + 0.22f * d.temp)),
        };
        sc.art.bgBottom = {
            clamp01(sc.art.bgBottom.x * (1.0f - 0.18f * d.temp)),
            clamp01(sc.art.bgBottom.y),
            clamp01(sc.art.bgBottom.z * (1.0f + 0.22f * d.temp)),
        };
    }

    sc.art.contrast *= d.contrast;
    sc.art.saturation *= d.saturation;
    sc.art.grain = d.grain;
    sc.art.fog = std::min(0.30f, sc.art.fog + d.fog);
    sc.exposure *= d.exposure;
    sc.detail = d.detail;
    sc.shade = d.shade;
    sc.module = d.module;
    sc.paletteOn = d.paletteOn;
    sc.palA = d.palA;
    sc.palB = d.palB;
    sc.palC = d.palC;
    sc.charOn = d.charOn;
    sc.charHair = d.charHair;
    sc.charSkin = d.charSkin;
    sc.charOutfit = d.charOutfit;
    sc.expression = d.expression;
    sc.lens = d.lens;
    sc.roll = d.roll;

    // HANAMI — the ORIGIN anime module. Grade 1 follows the Tsubaki.2 look:
    // hard cel bands, a warm key, saturated paint and a drawn contour. Grade 2
    // carries the Tsubaki.3 finish: deeper values, finer detail and three
    // samples per axis, which is where the cleaner edges come from.
    if (d.module > 0) {
        sc.shade = 1;  // cel shading is the module's base, not a side effect
        sc.art.contrast *= d.module == 1 ? 1.16f : 1.28f;
        sc.art.saturation *= d.module == 1 ? 1.10f : 1.18f;
        sc.detail = std::max(sc.detail, d.module == 1 ? 1.35f : 1.70f);
        sc.art.fog *= 0.65f;
        sc.art.grain *= 0.55f;
        sc.art.vignette *= 0.85f;
        sc.exposure *= 1.04f;
    }
    return sc;
}

// --------------------------------------------------------------- render ----

struct Hit {
    bool hit = false;
    float t = 0.02f;
    int obj = -1;
    V3 p;
};

V3 shade(const Scene &sc, V3 ro, V3 rd, int depth);

Hit march(const Scene &sc, V3 ro, V3 rd) {
    Hit h;
    for (int i = 0; i < 160; ++i) {
        const V3 p = ro + rd * h.t;
        int obj = -1;
        const float d = mapScene(sc, p, nullptr, &obj);
        if (d < 0.0006f) {
            h.hit = true;
            h.obj = obj;
            h.p = p;
            return h;
        }
        h.t += d;
        if (h.t > 80.0f) break;
    }
    return h;
}

// The empty part of the frame: sky gradient, and the floor where the ray
// continues below the horizon. The floor is not an object, so it never needs a
// bounding volume; it is the limit surface of the composition.
V3 backdrop(const Scene &sc, V3 ro, V3 rd) {
    const float horizon = clamp01(rd.y * 0.5f + 0.5f);
    V3 bg = mix3(sc.art.bgBottom, sc.art.bgTop, smoothstepf(0.22f, 0.92f, horizon));
    if (sc.art.seamless) {
        bg = mix3(sc.art.bgBottom, sc.art.bgTop, smoothstepf(0.0f, 1.0f, horizon));
    }
    if (!sc.art.floorOn || rd.y > -0.0004f) return bg;
    const float tf = -ro.y / rd.y;
    if (tf <= 0.0f || tf > 130.0f) return bg;
    const V3 p = ro + rd * tf;
    // The floor ends at 7–30 m instead of 11–44 m. A longer fade spread the
    // same average value across most of the frame, which is precisely the
    // "grey empty room" the picture was reading as.
    const float fade = 1.0f - smoothstepf(7.0f, 30.0f, tf);
    const float n1 = vnoise({p.x * 2.1f, 0.0f, p.z * 2.1f});
    const float n2 = vnoise({p.x * 19.0f, 0.0f, p.z * 19.0f});
    V3 floorCol = sc.art.floor * (0.90f + 0.16f * n1 + 0.05f * n2);
    // A grazing sheen: the floor picks up the backdrop the way a lacquered
    // surface does, which is what stops it looking like flat brown paper.
    floorCol = floorCol + sc.art.bgTop * (0.20f * smoothstepf(0.02f, 0.60f, -rd.y));
    if (sc.art.seamless) {
        // A studio sweep has no horizon: the floor climbs into the backdrop.
        // Without this the "seamless" set still ended on a hard line, which is
        // the single most artificial thing in a product frame.
        const float blend = smoothstepf(1.2f, 9.0f, tf);
        return mix3(floorCol, bg, blend * 0.94f);
    }
    return mix3(bg, floorCol, fade);
}

V3 shade(const Scene &sc, V3 ro, V3 rd, int depth) {
    const Hit h = march(sc, ro, rd);
    if (!h.hit) return backdrop(sc, ro, rd);

    const V3 p = h.p;
    const V3 n = normalAt(sc, p);
    const Object &o = sc.objects[static_cast<size_t>(std::max(0, h.obj))];
    const Material &m = o.mat;

    V3 albedo = m.albedo;
    if (m.imperfection > 0.0f) {
        const float n1 = vnoise(p * 90.0f);
        const float n2 = vnoise(p * 320.0f);
        albedo = albedo * (0.975f + 0.05f * (n1 * 0.45f + n2 * 0.55f));
    }

    const V3 view = rd * -1.0f;
    const float ndv = clamp01(dot(n, view));

    // Cel and flat colour do not consume the light rig: their shading is drawn
    // for the camera. Returning here skips every shadow march and AO tap, which
    // is the whole cost of a close-up, and it is why the anime module is fast.
    if (sc.shade == 5) return albedo * 0.92f + albedo * m.emit * 2.0f;
    if (sc.shade == 1) {
        const V3 keyDir = norm({-0.42f, 0.46f, -0.78f});
        const V3 fillDir = norm({0.70f, 0.15f, -0.45f});
        const float l = std::max(dot(n, keyDir), 0.0f) * 0.75f
                      + std::max(dot(n, fillDir), 0.0f) * 0.25f;
        // Warm key / cool shadow, the way animation paint splits light. The
        // tint is what stops flat albedo from looking like plastic toys.
        float band;
        V3 tint;
        if (l < 0.18f) {
            band = 0.54f; tint = {0.78f, 0.85f, 1.10f};
        } else if (l < 0.52f) {
            band = 0.80f; tint = {0.88f, 0.93f, 1.05f};
        } else if (l < 0.90f) {
            band = 1.00f; tint = {1.0f, 1.0f, 1.0f};
        } else {
            band = 1.12f; tint = {1.07f, 1.02f, 0.95f};
        }
        V3 outc = albedo * tint * band + albedo * m.emit * 2.0f;
        // Anime paint keeps its chroma in shadow; a photoreal multiply does not.
        const float cl = dot(outc, {0.2126f, 0.7152f, 0.0722f});
        outc = V3{cl, cl, cl} + (outc - V3{cl, cl, cl}) * 1.32f;
        if (m.rough < 0.42f && ndv > 0.55f)
            outc = outc + V3{0.16f, 0.16f, 0.19f} * ((ndv - 0.55f) * (1.4f - m.rough));
        // Contour: the drawn line lives at the silhouette, where the surface
        // turns away from the camera.
        const float ink = 0.60f + 0.40f * smoothstepf(0.02f, 0.22f, ndv);
        return outc * ink;
    }

    const float ao = ambientOcclusion(sc, p, n);

    V3 diffuse{0, 0, 0};
    V3 specular{0, 0, 0};
    for (const Light &l : sc.lights) {
        const V3 toL = l.pos - p;
        const float dist = std::sqrt(dot(toL, toL));
        const V3 ld = toL * (1.0f / std::max(dist, 1e-4f));
        const float ndl = std::max(dot(n, ld), 0.0f);
        if (ndl <= 0.0f) continue;
        // Only the key light casts. The fills are broad and their shadows land
        // under the key's anyway; tracing them tripled the cost of every hit
        // pixel for a difference the frame does not show.
        const float sh = l.key ? softShadow(sc, p + n * 0.005f, ld, 11.0f) : 1.0f;
        const float atten = l.power / (1.0f + 0.10f * dist * dist);
        const V3 hv = norm(ld + view);
        const float specPow = mixf(190.0f, 8.0f, clamp01(m.rough));
        const float s = std::pow(std::max(dot(n, hv), 0.0f), specPow) * (1.0f - m.rough * 0.72f);
        const V3 tint = mix3(V3{1, 1, 1}, albedo, m.metal);
        diffuse = diffuse + l.colour * albedo * (ndl * atten * sh);
        specular = specular + l.colour * tint * (s * atten * sh * (0.7f + 2.0f * m.metal));
    }

    const V3 sky = mix3({0.10f, 0.11f, 0.15f}, sc.art.bgTop, 0.55f);
    V3 col = diffuse + albedo * sky * (0.85f * ao) + specular * (0.45f + 0.55f * ao) +
             albedo * m.emit * 2.2f;

    // One reflection bounce, Fresnel-weighted. This is what makes a product
    // read as a physical object rather than a shaded drawing.
    const float fres = 0.04f + 0.96f * std::pow(1.0f - ndv, 5.0f);
    if (depth < 1 && (m.metal > 0.2f || m.rough < 0.30f || m.emit > 1.0f)) {
        const V3 r = norm(rd - n * (2.0f * dot(rd, n)));
        const V3 refl = shade(sc, p + n * 0.012f, r, depth + 1);
        const float k = clamp01(fres * (1.0f - m.rough * 0.6f) + m.metal * 0.55f);
        col = mix3(col, refl, k * 0.85f);
    }

    if (sc.art.fog > 0.0f) {
        const float f = 1.0f - std::exp(-sc.art.fog * h.t * 1.7f);
        col = mix3(col, mix3(sc.art.bgBottom, sc.art.bgTop, 0.5f), clamp01(f));
    }

    // Style is a shading model here, chosen by the prompt or the Look panel, and
    // resolved before the display transform. These are the same surfaces every
    // time; only the way light is quantised changes.
    switch (sc.shade) {
    case 6: { // lineart: white paper, ink on silhouette and shadow terminator
        const float rim = 1.0f - smoothstepf(0.10f, 0.42f, ndv);
        const float aoInk = (1.0f - ao) * 0.35f;
        const float shadowInk = clamp01(1.0f - dot(diffuse, {0.4f, 0.5f, 0.1f}) * 2.2f) * 0.30f;
        const float ink = clamp01(rim * 0.85f + aoInk + shadowInk);
        const float paper = 0.985f - ink * 0.90f;
        return {paper, paper, paper};
    }
    case 2: { // manga: grey bands, screentone is added in the display pass
        const float l = dot(col, {0.30f, 0.55f, 0.15f});
        const float band = l < 0.26f ? 0.09f : l < 0.52f ? 0.40f : l < 0.78f ? 0.72f : 0.96f;
        return {band, band, band};
    }
    case 3: { // painterly: posterised value steps, colour relationships kept
        auto q = [](float x) { return std::floor(clamp01(x) * 6.0f) / 6.0f + 0.03f; };
        return {q(col.x), q(col.y), q(col.z)};
    }
    case 4: // cg: stronger specular and a rim, the look of a lit model
        return col * 1.06f + specular * 0.85f + albedo * std::pow(1.0f - ndv, 3.0f) * 0.18f;
    default:
        return col;
    }
}

void shootRow(const Scene &sc, int y, int W, int H, int samples, std::vector<float> &row,
              float aspect) {
    const V3 fwd = norm(sc.camAt - sc.camPos);
    const V3 right = norm({fwd.z, 0.0f, -fwd.x});
    const V3 up = norm({right.z * fwd.y - right.y * fwd.z, right.x * fwd.z - right.z * fwd.x,
                        right.y * fwd.x - right.x * fwd.y});
    for (int x = 0; x < W; ++x) {
        V3 acc{0, 0, 0};
        for (int sy = 0; sy < samples; ++sy) {
            for (int sx = 0; sx < samples; ++sx) {
                float px = (static_cast<float>(x) + (sx + 0.5f) / samples) / W - 0.5f;
                float py = 0.5f - (static_cast<float>(y) + (sy + 0.5f) / samples) / H;
                if (sc.roll != 0.0f) {
                    const float c = std::cos(sc.roll), sroll = std::sin(sc.roll);
                    const float rx = c * px - sroll * py;
                    const float ry = sroll * px + c * py;
                    px = rx;
                    py = ry;
                }
                if (sc.lens != 0.0f) {
                    const float r2 = px * px + py * py;
                    const float k = 1.0f + sc.lens * r2 * 3.2f;
                    px *= k;
                    py *= k;
                }
                const V3 rd = norm(fwd + right * (px * aspect / sc.focal) + up * (py / sc.focal));
                acc = acc + shade(sc, sc.camPos, rd, 0);
            }
        }
        const float inv = 1.0f / static_cast<float>(samples * samples);
        row[static_cast<size_t>(x) * 3 + 0] = acc.x * inv;
        row[static_cast<size_t>(x) * 3 + 1] = acc.y * inv;
        row[static_cast<size_t>(x) * 3 + 2] = acc.z * inv;
    }
}

} // namespace

// ------------------------------------------------------------------ API ----

extern "C" int origin_generate(const char *description, int width, int height, unsigned seed,
                               int frame, int frame_count, origin_image *out,
                               origin_scene_metrics *metrics) {
    if (!out) {
        origin_set_error("null output");
        return 0;
    }
    std::memset(out, 0, sizeof(*out));
    if (metrics) std::memset(metrics, 0, sizeof(*metrics));

    const auto t0 = std::chrono::steady_clock::now();
    const int W = std::max(64, std::min(width > 0 ? width : 512, 1600));
    const int H = std::max(64, std::min(height > 0 ? height : 512, 1600));
    const float aspect = static_cast<float>(W) / static_cast<float>(H);

    Scene sc = interpret(description ? description : "");
    const int frames = std::max(1, frame_count);
    const int f = std::max(0, frame);
    if (frames > 1) {
        const float ph = static_cast<float>(f) / static_cast<float>(frames);
        sc.orbit = 0.30f * std::sin(ph * 6.2831853f);
        sc.subjectSpin = 0.45f * ph;
        const float c = std::cos(sc.orbit), s = std::sin(sc.orbit);
        const V3 rel = sc.camPos - sc.camAt;
        sc.camPos = sc.camAt + V3{c * rel.x - s * rel.z, rel.y, s * rel.x + c * rel.z};
        for (Object &o : sc.objects) o.rotY += sc.subjectSpin;
    }
    // Seed only moves the camera by a hair; it never reshuffles the composition.
    sc.camPos.x += (hash3(static_cast<int>(seed & 0xffff), 1, 7) - 0.5f) * 0.12f;

    // Three samples per axis is the module's HQ finish, but its cost grows with
    // area: keep it for images up to 250k pixels and fall back to two above
    // that, which is still an antialiased render.
    const int samples = (sc.module == 2 && W * H <= 250000) ? 3
                       : (W * H > 620000 ? 1 : 2);
    // Bound every object once: a rotated box never reaches past its diagonal, so
    // that plus its largest half-extent is a safe rejection radius.
    for (Object &o : sc.objects) {
        o.bound = (o.prim == PLANE) ? 1e9f
                  : std::sqrt(dot(o.size, o.size))
                        + std::max(o.size.x, std::max(o.size.y, o.size.z)) + o.round + 0.02f;
    }
    std::vector<unsigned char> rgb(static_cast<size_t>(W) * H * 3);
    const int threads = std::max(1u, std::thread::hardware_concurrency());
    std::vector<std::thread> pool;
    std::vector<std::vector<float>> rows(static_cast<size_t>(threads));
    for (int t = 0; t < threads; ++t)
        rows[static_cast<size_t>(t)].resize(static_cast<size_t>(W) * 3);

    int next = 0;
    auto worker = [&](int id) {
        for (;;) {
            const int y = next++;
            if (y >= H) break;
            shootRow(sc, y, W, H, samples, rows[static_cast<size_t>(id)], aspect);
            for (int x = 0; x < W; ++x) {
                float px[3];
                for (int c = 0; c < 3; ++c) {
                    float v = rows[static_cast<size_t>(id)][static_cast<size_t>(x) * 3 + c];
                    // Exposure, filmic shoulder, then sRGB gamma. Without the
                    // gamma pass linear light looks like flat grey mud.
                    v = 1.0f - std::exp(-v * sc.exposure);
                    v = std::pow(clamp01(v), 1.0f / 2.2f);
                    // A gentle S-curve. Pure gamma output keeps every value in
                    // the middle of the range, which is why the frame read as
                    // flat grey; this deepens the low end and lifts the high
                    // end without clipping either.
                    v = mixf(v, v * v * (3.0f - 2.0f * v), 0.30f);
                    px[c] = v;
                }
                // Contrast and saturation act on display light, which is where
                // the prompt's "contrast" and "saturation" numbers were decided.
                const float luma = 0.2126f * px[0] + 0.7152f * px[1] + 0.0722f * px[2];
                const float dx = (x + 0.5f) / W - 0.5f, dy = (y + 0.5f) / H - 0.5f;
                const float vig = 1.0f - sc.art.vignette * (dx * dx + dy * dy) * 1.9f;
                for (int c = 0; c < 3; ++c) px[c] = (px[c] - 0.5f) * sc.art.contrast + 0.5f;
                {
                    const float l2 = 0.2126f * px[0] + 0.7152f * px[1] + 0.0722f * px[2];
                    for (int c = 0; c < 3; ++c) px[c] = l2 + (px[c] - l2) * sc.art.saturation;
                    // Palette: map value through three chosen colours. The image
                    // keeps its structure and gains one tonal identity.
                    if (sc.paletteOn) {
                        const float v = clamp01(l2);
                        const V3 g = v < 0.5f ? mix3(sc.palA, sc.palB, v * 2.0f)
                                              : mix3(sc.palB, sc.palC, (v - 0.5f) * 2.0f);
                        const float gc[3] = {g.x, g.y, g.z};
                        for (int c = 0; c < 3; ++c) px[c] = mixf(px[c], gc[c], 0.58f);
                    }
                    // Manga screentone: a real halftone grid. Dot area follows the
                    // tone, so the pattern is regular print, not noise.
                    if (sc.shade == 2) {
                        const float v = clamp01(0.2126f * px[0] + 0.7152f * px[1] + 0.0722f * px[2]);
                        const int cx = (x % 5) - 2;
                        const int cy = (y % 5) - 2;
                        const float dd = std::sqrt(static_cast<float>(cx * cx + cy * cy)) / 3.0f;
                        const float radius = 1.05f - v;
                        const float ink = dd < radius ? 0.10f : 0.97f;
                        for (int c = 0; c < 3; ++c) px[c] = mixf(px[c], ink, 0.85f);
                    } else if (sc.shade == 3) {
                        const float tooth = (vnoise({static_cast<float>(x) * 0.45f,
                                                     static_cast<float>(y) * 0.45f, 7.0f}) - 0.5f) * 0.06f;
                        for (int c = 0; c < 3; ++c) px[c] += tooth;
                    }
                }
                for (int c = 0; c < 3; ++c) {
                    float v = px[c];
                    v += (hash3(x, y, static_cast<int>(seed)) - 0.5f) * sc.art.grain * 2.0f;
                    v = clamp01(v * vig);
                    // Ordered dither keeps gradients from banding in 8-bit.
                    v = clamp01(v + (hash3(x * 3, y * 5, 11) - 0.5f) / 255.0f);
                    rgb[(static_cast<size_t>(y) * W + x) * 3 + c] =
                        static_cast<unsigned char>(std::lround(v * 255.0f));
                }
            }
        }
    };
    for (int t = 1; t < threads; ++t) pool.emplace_back(worker, t);
    worker(0);
    for (auto &th : pool) th.join();

    // Detail finish: one unsharp pass over the finished buffer. Microcontrast
    // is the difference between a flat render and a finished illustration, and
    // the prompt's quality vote already asked for it (detail > 1).
    if (sc.detail > 1.05f) {
        const float amount = 0.42f * (sc.detail - 1.0f);
        const std::vector<unsigned char> src = rgb;
        const size_t row = static_cast<size_t>(W) * 3;
        for (int y = 1; y < H - 1; ++y) {
            for (int x = 1; x < W - 1; ++x) {
                for (int c = 0; c < 3; ++c) {
                    const size_t i = (static_cast<size_t>(y) * W + x) * 3 + c;
                    const float n = static_cast<float>(src[i - 3]) + src[i + 3] +
                                    src[i - row] + src[i + row];
                    const float centre = src[i];
                    const float v = centre + amount * (centre - n * 0.25f);
                    rgb[i] = static_cast<unsigned char>(std::lround(clamp01(v / 255.0f) * 255.0f));
                }
            }
        }
    }

    out->data = static_cast<unsigned char *>(std::malloc(rgb.size()));
    if (!out->data) {
        origin_set_error("output allocation failed");
        return 0;
    }
    std::memcpy(out->data, rgb.data(), rgb.size());
    out->width = W;
    out->height = H;
    out->channels = 3;

    if (metrics) {
        const auto t1 = std::chrono::steady_clock::now();
        metrics->seconds = std::chrono::duration<double>(t1 - t0).count();
        metrics->width = W;
        metrics->height = H;
        metrics->objects = sc.objectCount;
        metrics->lights = static_cast<int>(sc.lights.size());
        metrics->frame = f;
        metrics->frames = frames;
        std::snprintf(metrics->method, sizeof(metrics->method), "sdf-raymarch");
    }
    return 1;
}
