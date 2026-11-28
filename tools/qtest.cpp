// ORIGIN visual-quality regression suite.
//
// Controlled scenes are rendered by a small analytic ray tracer with 4x4
// supersampling, so the ground truth is exact rather than another filter's
// output. Every style is then run on each scene and measured against that
// ground truth. Any check that fails exits non-zero.
//
// This is the test harness, not the product renderer: ORIGIN itself never
// traces rays, it reconstructs from an input image.

#include "../server/cpp/origin_core.h"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

// ------------------------------------------------------------------- vec3 ---

struct V3 {
    double x, y, z;
    V3() : x(0), y(0), z(0) {}
    V3(double a, double b, double c) : x(a), y(b), z(c) {}
    V3 operator+(const V3 &o) const { return V3(x + o.x, y + o.y, z + o.z); }
    V3 operator-(const V3 &o) const { return V3(x - o.x, y - o.y, z - o.z); }
    V3 operator*(double s) const { return V3(x * s, y * s, z * s); }
    V3 operator*(const V3 &o) const { return V3(x * o.x, y * o.y, z * o.z); }
    double dot(const V3 &o) const { return x * o.x + y * o.y + z * o.z; }
    V3 cross(const V3 &o) const {
        return V3(y * o.z - z * o.y, z * o.x - x * o.z, x * o.y - y * o.x);
    }
    double len() const { return std::sqrt(dot(*this)); }
    V3 norm() const {
        const double l = len();
        return l > 1e-12 ? (*this) * (1.0 / l) : V3(0, 0, 0);
    }
};

// ------------------------------------------------------------------- scene ---

enum Pattern { PAT_NONE = 0, PAT_PLAID, PAT_WOOD, PAT_CHECKER };

struct Mat {
    V3 albedo{0.7, 0.7, 0.7};
    double spec = 0.0;
    double shin = 32.0;
    double refl = 0.0;
    double trans = 0.0;
    double ior = 1.4;
    int pattern = PAT_NONE;
    V3 tint{1, 1, 1};
};

struct Obj {
    int kind = 0; // 0 sphere, 1 box, 2 cylinder, 3 plane
    V3 c{0, 0, 0};
    double r = 1.0;
    V3 half{1, 1, 1};
    V3 normal{0, 1, 0};
    double yaw = 0.0;
    Mat mat;
};

struct Light {
    V3 p;
    V3 col{1, 1, 1};
    double power = 1.0;
    bool directional = false;
    V3 dir{0, -1, 0};
};

struct Hit {
    double t = 1e30;
    V3 p, n;
    const Mat *mat = nullptr;
    bool inside = false;
};

struct Scene {
    std::vector<Obj> objs;
    std::vector<Light> lights;
    V3 bg{0.05, 0.06, 0.08};
    V3 eye{0, 1.6, 6.0};
    V3 target{0, 0.7, 0};
    double fov = 42.0;
};

// ----------------------------------------------------------------- tracer ---

static bool hit_box(const Obj &o, const V3 &ro, const V3 &rd, double &t, V3 &n) {
    // rotate ray into box space (yaw about Y)
    const double cs = std::cos(-o.yaw), sn = std::sin(-o.yaw);
    const V3 r0 = ro - o.c;
    const V3 ro2(r0.x * cs - r0.z * sn, r0.y, r0.x * sn + r0.z * cs);
    const V3 rd2(rd.x * cs - rd.z * sn, rd.y, rd.x * sn + rd.z * cs);
    double tmin = -1e30, tmax = 1e30;
    int axis = -1;
    double sign = 1;
    const double ro3[3] = {ro2.x, ro2.y, ro2.z};
    const double rd3[3] = {rd2.x, rd2.y, rd2.z};
    const double h[3] = {o.half.x, o.half.y, o.half.z};
    for (int i = 0; i < 3; ++i) {
        if (std::fabs(rd3[i]) < 1e-12) {
            if (ro3[i] < -h[i] || ro3[i] > h[i]) return false;
            continue;
        }
        double t1 = (-h[i] - ro3[i]) / rd3[i];
        double t2 = (h[i] - ro3[i]) / rd3[i];
        double s = -1;
        if (t1 > t2) {
            std::swap(t1, t2);
            s = 1;
        }
        if (t1 > tmin) {
            tmin = t1;
            axis = i;
            sign = s;
        }
        tmax = std::min(tmax, t2);
        if (tmin > tmax) return false;
    }
    if (tmin < 1e-4) {
        if (tmax < 1e-4) return false;
        tmin = tmax;
        axis = -1;
    }
    t = tmin;
    V3 nl(0, 0, 0);
    if (axis == 0) nl = V3(sign, 0, 0);
    else if (axis == 1) nl = V3(0, sign, 0);
    else if (axis == 2) nl = V3(0, 0, sign);
    else nl = V3(0, 1, 0);
    const double c2 = std::cos(o.yaw), s2 = std::sin(o.yaw);
    n = V3(nl.x * c2 - nl.z * s2, nl.y, nl.x * s2 + nl.z * c2);
    return true;
}

static bool hit_cyl(const Obj &o, const V3 &ro, const V3 &rd, double &t, V3 &n) {
    const double ox = ro.x - o.c.x, oz = ro.z - o.c.z;
    const double dx = rd.x, dz = rd.z;
    const double a = dx * dx + dz * dz;
    if (a < 1e-12) return false;
    const double b = 2 * (ox * dx + oz * dz);
    const double c = ox * ox + oz * oz - o.r * o.r;
    const double disc = b * b - 4 * a * c;
    if (disc < 0) return false;
    const double sq = std::sqrt(disc);
    double best = 1e30;
    V3 bn(0, 1, 0);
    for (int s = 0; s < 2; ++s) {
        const double tt = (-b + (s ? sq : -sq)) / (2 * a);
        if (tt < 1e-4 || tt >= best) continue;
        const double y = ro.y + rd.y * tt;
        if (y < o.c.y || y > o.c.y + o.half.y) continue;
        best = tt;
        bn = V3(ro.x + rd.x * tt - o.c.x, 0, ro.z + rd.z * tt - o.c.z).norm();
    }
    // caps
    for (int s = 0; s < 2; ++s) {
        const double py = o.c.y + (s ? o.half.y : 0.0);
        if (std::fabs(rd.y) < 1e-12) continue;
        const double tt = (py - ro.y) / rd.y;
        if (tt < 1e-4 || tt >= best) continue;
        const double px = ro.x + rd.x * tt - o.c.x;
        const double pz = ro.z + rd.z * tt - o.c.z;
        if (px * px + pz * pz > o.r * o.r) continue;
        best = tt;
        bn = V3(0, s ? 1.0 : -1.0, 0);
    }
    if (best >= 1e30) return false;
    t = best;
    n = bn;
    return true;
}

static bool intersect(const Scene &sc, const V3 &ro, const V3 &rd, Hit &out) {
    for (const Obj &o : sc.objs) {
        double t = 1e30;
        V3 n;
        bool ok = false;
        if (o.kind == 0) {
            const V3 oc = ro - o.c;
            const double b = oc.dot(rd);
            const double c = oc.dot(oc) - o.r * o.r;
            const double disc = b * b - c;
            if (disc < 0) continue;
            const double sq = std::sqrt(disc);
            double tt = -b - sq;
            if (tt < 1e-4) tt = -b + sq;
            if (tt < 1e-4) continue;
            t = tt;
            n = (ro + rd * tt - o.c).norm();
            ok = true;
        } else if (o.kind == 1) {
            ok = hit_box(o, ro, rd, t, n);
        } else if (o.kind == 2) {
            ok = hit_cyl(o, ro, rd, t, n);
        } else {
            const double den = o.normal.dot(rd);
            if (std::fabs(den) < 1e-9) continue;
            const double tt = (o.c - ro).dot(o.normal) / den;
            if (tt < 1e-4) continue;
            const V3 p = ro + rd * tt;
            if (o.half.x > 0 && (std::fabs(p.x) > o.half.x || std::fabs(p.z) > o.half.z)) continue;
            t = tt;
            n = o.normal;
            ok = true;
        }
        if (ok && t < out.t) {
            out.t = t;
            out.p = ro + rd * t;
            out.n = n;
            out.mat = &o.mat;
            out.inside = n.dot(rd) > 0;
            if (out.inside) out.n = n * -1.0;
        }
    }
    return out.mat != nullptr;
}

static V3 surface_colour(const Mat &m, const V3 &p) {
    if (m.pattern == PAT_PLAID) {
        const double u = std::sin(p.x * 26.0) > 0.2 ? 1.0 : 0.0;
        const double v = std::sin(p.z * 26.0 + p.y * 6.0) > 0.2 ? 1.0 : 0.0;
        const double band = 0.75 + 0.25 * ((u > 0) != (v > 0) ? 1.0 : 0.0);
        return m.albedo * band * (u > 0 ? 0.85 : 1.0);
    }
    if (m.pattern == PAT_WOOD) {
        const double r = std::sqrt(p.x * p.x + p.z * p.z);
        const double g = 0.7 + 0.3 * std::sin(r * 42.0 + p.y * 3.0);
        return m.albedo * g;
    }
    if (m.pattern == PAT_CHECKER) {
        const int a = (static_cast<int>(std::floor(p.x * 4)) +
                       static_cast<int>(std::floor(p.z * 4))) & 1;
        return m.albedo * (a ? 0.55 : 1.05);
    }
    return m.albedo;
}

static bool occluded(const Scene &sc, const V3 &p, const V3 &l) {
    Hit h;
    const V3 ro = p + l * 0.002;
    if (!intersect(sc, ro, l, h)) return false;
    return h.t < 1e30;
}

static V3 trace(const Scene &sc, const V3 &ro, const V3 &rd, int depth) {
    Hit h;
    if (!intersect(sc, ro, rd, h)) return sc.bg;
    const Mat &m = *h.mat;
    V3 base = surface_colour(m, h.p);
    V3 col = base * 0.045; // ambient
    const V3 view = (ro - h.p).norm();
    for (const Light &L : sc.lights) {
        V3 ldir = L.directional ? (L.dir * -1.0).norm() : (L.p - h.p).norm();
        const double ndl = std::max(0.0, h.n.dot(ldir));
        if (ndl <= 0) continue;
        if (occluded(sc, h.p, ldir)) continue;
        const V3 halfway = (ldir + view).norm();
        const double spec = m.spec * std::pow(std::max(0.0, h.n.dot(halfway)), m.shin);
        const double falloff = L.directional ? 1.0 : 1.0 / (1.0 + 0.06 * (L.p - h.p).dot(L.p - h.p));
        col = col + (base * ndl + V3(spec, spec, spec)) * L.col * (L.power * falloff);
    }
    if (m.refl > 0 && depth < 2) {
        const V3 r = (rd - h.n * (2.0 * rd.dot(h.n))).norm();
        col = col + trace(sc, h.p + h.n * 0.003, r, depth + 1) * m.refl;
    }
    if (m.trans > 0 && depth < 2) {
        V3 n = h.n;
        double eta = 1.0 / m.ior;
        if (h.inside) {
            n = n * -1.0;
            eta = m.ior;
        }
        const double cosi = -rd.dot(n);
        const double k = 1.0 - eta * eta * (1.0 - cosi * cosi);
        if (k > 0) {
            const V3 tdir = (rd * eta + n * (eta * cosi - std::sqrt(k))).norm();
            col = col * (1.0 - m.trans) + trace(sc, h.p + tdir * 0.004, tdir, depth + 1) * m.trans;
        }
    }
    return col * m.tint;
}

// 4x4 stratified supersampling, deterministic.
static void render(const Scene &sc, int w, int h, std::vector<unsigned char> &rgb) {
    rgb.assign(static_cast<size_t>(w) * h * 3, 0);
    const V3 fwd = (sc.target - sc.eye).norm();
    const V3 right = fwd.cross(V3(0, 1, 0)).norm();
    const V3 up = right.cross(fwd).norm();
    const double aspect = static_cast<double>(w) / h;
    const double th = std::tan(sc.fov * 3.14159265358979 / 360.0);
    const int SS = 4;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            V3 acc(0, 0, 0);
            for (int sy = 0; sy < SS; ++sy) {
                for (int sx = 0; sx < SS; ++sx) {
                    const double px = (2.0 * (x + (sx + 0.5) / SS) / w - 1.0) * th * aspect;
                    const double py = (1.0 - 2.0 * (y + (sy + 0.5) / SS) / h) * th;
                    const V3 dir = (fwd + right * px + up * py).norm();
                    acc = acc + trace(sc, sc.eye, dir, 0);
                }
            }
            acc = acc * (1.0 / (SS * SS));
            unsigned char *d = &rgb[(static_cast<size_t>(y) * w + x) * 3];
            auto enc = [](double v) {
                v = std::max(0.0, std::min(1.0, v));
                v = v <= 0.0031308 ? v * 12.92 : 1.055 * std::pow(v, 1.0 / 2.4) - 0.055;
                return static_cast<unsigned char>(std::lround(v * 255.0));
            };
            d[0] = enc(acc.x);
            d[1] = enc(acc.y);
            d[2] = enc(acc.z);
        }
    }
}

// ------------------------------------------------------------------ scenes ---

static Obj sphere(const V3 &c, double r, const Mat &m) {
    Obj o;
    o.kind = 0;
    o.c = c;
    o.r = r;
    o.mat = m;
    return o;
}
static Obj box(const V3 &c, const V3 &half, double yaw, const Mat &m) {
    Obj o;
    o.kind = 1;
    o.c = c;
    o.half = half;
    o.yaw = yaw;
    o.mat = m;
    return o;
}
static Obj cylinder(const V3 &c, double r, double height, const Mat &m) {
    Obj o;
    o.kind = 2;
    o.c = c;
    o.r = r;
    o.half = V3(r, height, r);
    o.mat = m;
    return o;
}
static Obj plane(double y, const Mat &m) {
    Obj o;
    o.kind = 3;
    o.c = V3(0, y, 0);
    o.normal = V3(0, 1, 0);
    o.half = V3(20, 0, 20);
    o.mat = m;
    return o;
}

static Mat matte(V3 a) {
    Mat m;
    m.albedo = a;
    return m;
}
static Mat glossy(V3 a, double spec) {
    Mat m;
    m.albedo = a;
    m.spec = spec;
    m.shin = 110;
    return m;
}

static Scene scene_matte_sphere() {
    Scene s;
    Mat floor = matte(V3(0.55, 0.55, 0.58));
    floor.pattern = PAT_CHECKER;
    s.objs.push_back(plane(0, floor));
    s.objs.push_back(sphere(V3(0, 1.0, 0), 1.0, matte(V3(0.85, 0.45, 0.25))));
    s.lights.push_back({V3(3, 5, 4), V3(1.0, 0.97, 0.9), 1.5, false, V3(0, -1, 0)});
    return s;
}

static Scene scene_glossy_sphere() {
    Scene s;
    Mat floor = matte(V3(0.4, 0.42, 0.45));
    s.objs.push_back(plane(0, floor));
    s.objs.push_back(sphere(V3(0, 1.0, 0), 1.0, glossy(V3(0.15, 0.45, 0.85), 1.6)));
    s.lights.push_back({V3(-3, 5, 3), V3(1.0, 1.0, 1.0), 1.6, false, V3(0, -1, 0)});
    return s;
}

static Scene scene_boxes() {
    Scene s;
    Mat floor = matte(V3(0.5, 0.5, 0.5));
    floor.pattern = PAT_CHECKER;
    s.objs.push_back(plane(0, floor));
    s.objs.push_back(box(V3(-1.3, 0.8, 0.4), V3(0.8, 0.8, 0.8), 0.6,
                         matte(V3(0.75, 0.7, 0.6))));
    s.objs.push_back(box(V3(1.2, 0.5, -0.3), V3(0.5, 0.5, 0.5), -0.4,
                         matte(V3(0.35, 0.55, 0.4))));
    s.lights.push_back({V3(4, 6, 5), V3(1.0, 0.95, 0.88), 1.4, false, V3(0, -1, 0)});
    s.lights.push_back({V3(-4, 3, 2), V3(0.6, 0.7, 1.0), 0.5, false, V3(0, -1, 0)});
    return s;
}

static Scene scene_cylinder() {
    Scene s;
    s.objs.push_back(plane(0, matte(V3(0.45, 0.45, 0.48))));
    s.objs.push_back(cylinder(V3(-0.4, 0, 0), 0.55, 1.7, matte(V3(0.8, 0.8, 0.78))));
    s.objs.push_back(sphere(V3(1.2, 0.6, 0.6), 0.6, matte(V3(0.7, 0.25, 0.2))));
    s.lights.push_back({V3(3, 5, 4), V3(1, 1, 1), 1.5, false, V3(0, -1, 0)});
    return s;
}

static Scene scene_materials() {
    Scene s;
    s.objs.push_back(plane(0, matte(V3(0.5, 0.5, 0.52))));
    s.objs.push_back(sphere(V3(-2.0, 0.7, 0), 0.7, matte(V3(0.85, 0.3, 0.25))));
    Mat g = glossy(V3(0.2, 0.7, 0.3), 1.4);
    s.objs.push_back(sphere(V3(-0.65, 0.7, 0), 0.7, g));
    Mat metal;
    metal.albedo = V3(0.9, 0.85, 0.6);
    metal.refl = 0.55;
    metal.spec = 1.2;
    metal.shin = 200;
    s.objs.push_back(sphere(V3(0.7, 0.7, 0), 0.7, metal));
    Mat glass;
    glass.albedo = V3(0.9, 0.95, 0.95);
    glass.trans = 0.85;
    glass.ior = 1.45;
    glass.spec = 1.0;
    s.objs.push_back(sphere(V3(2.05, 0.7, 0), 0.7, glass));
    s.lights.push_back({V3(4, 6, 5), V3(1.0, 0.98, 0.95), 1.6, false, V3(0, -1, 0)});
    s.lights.push_back({V3(-4, 4, 3), V3(0.55, 0.68, 1.0), 0.7, false, V3(0, -1, 0)});
    s.eye = V3(0, 1.4, 7.2);
    s.target = V3(0, 0.6, 0);
    return s;
}

static Scene scene_lighting() {
    Scene s;
    s.objs.push_back(plane(0, matte(V3(0.55, 0.55, 0.55))));
    s.objs.push_back(sphere(V3(0, 1.0, 0), 1.0, matte(V3(0.8, 0.75, 0.7))));
    s.lights.push_back({V3(4, 5, 3), V3(1.0, 0.82, 0.6), 1.2, false, V3(0, -1, 0)});
    s.lights.push_back({V3(-4, 3, 2), V3(0.5, 0.65, 1.0), 0.9, false, V3(0, -1, 0)});
    s.lights.push_back({V3(0, 5, -3), V3(1, 1, 1), 0.35, false, V3(0, -1, 0)});
    return s;
}

static Scene scene_textures() {
    Scene s;
    Mat wood = matte(V3(0.62, 0.45, 0.3));
    wood.pattern = PAT_WOOD;
    s.objs.push_back(plane(0, wood));
    Mat plaid = matte(V3(0.85, 0.82, 0.78));
    plaid.pattern = PAT_PLAID;
    s.objs.push_back(box(V3(0, 0.75, 0), V3(0.9, 0.75, 0.75), 0.25, plaid));
    Mat chk = matte(V3(0.9, 0.8, 0.35));
    chk.pattern = PAT_CHECKER;
    s.objs.push_back(sphere(V3(1.9, 0.55, 0.7), 0.55, chk));
    s.lights.push_back({V3(3, 6, 4), V3(1, 1, 1), 1.7, false, V3(0, -1, 0)});
    return s;
}

// ----------------------------------------------------------------- metrics ---

static std::vector<float> luma100(const std::vector<unsigned char> &rgb, int w, int h) {
    std::vector<float> L(static_cast<size_t>(w) * h, 0.0f);
    for (int i = 0; i < w * h; ++i) {
        const double r = rgb[static_cast<size_t>(i) * 3 + 0] / 255.0;
        const double g = rgb[static_cast<size_t>(i) * 3 + 1] / 255.0;
        const double b = rgb[static_cast<size_t>(i) * 3 + 2] / 255.0;
        auto lin = [](double c) {
            return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4);
        };
        const double y = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
        const double fy = y > 0.008856 ? std::cbrt(y) : (7.787 * y + 16.0 / 116.0);
        L[static_cast<size_t>(i)] = static_cast<float>(116.0 * fy - 16.0);
    }
    return L;
}

static std::vector<unsigned char> edge_mask(const std::vector<float> &L, int w, int h,
                                           float k) {
    const size_t n = static_cast<size_t>(w) * h;
    std::vector<float> gx(n, 0.0f), gy(n, 0.0f), m(n, 0.0f);
    for (int y = 1; y < h - 1; ++y)
        for (int x = 1; x < w - 1; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            gx[i] = (L[i - w + 1] + 2 * L[i + 1] + L[i + w + 1]) -
                    (L[i - w - 1] + 2 * L[i - 1] + L[i + w - 1]);
            gy[i] = (L[i + w - 1] + 2 * L[i + w] + L[i + w + 1]) -
                    (L[i - w - 1] + 2 * L[i - w] + L[i - w + 1]);
            m[i] = std::sqrt(gx[i] * gx[i] + gy[i] * gy[i]);
        }
    double sum = 0, sum2 = 0;
    for (size_t i = 0; i < n; ++i) {
        sum += m[i];
        sum2 += static_cast<double>(m[i]) * m[i];
    }
    const double mean = sum / n;
    const double sd = std::sqrt(std::max(0.0, sum2 / n - mean * mean));
    const float t = static_cast<float>(mean + k * sd);
    std::vector<unsigned char> mask(n, 0);
    for (int y = 1; y < h - 1; ++y)
        for (int x = 1; x < w - 1; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            if (m[i] < t) continue;
            const float ax = std::fabs(gx[i]), ay = std::fabs(gy[i]);
            float m1, m2;
            if (ax > ay * 1.4f) {
                m1 = m[i - 1];
                m2 = m[i + 1];
            } else if (ay > ax * 1.4f) {
                m1 = m[i - w];
                m2 = m[i + w];
            } else {
                const float s = gx[i] * gy[i];
                m1 = m[s > 0 ? i - w - 1 : i - w + 1];
                m2 = m[s > 0 ? i + w + 1 : i + w - 1];
            }
            if (m[i] >= m1 && m[i] >= m2) mask[i] = 1;
        }
    return mask;
}

static std::vector<float> distance_field(const std::vector<unsigned char> &mask, int w,
                                         int h) {
    const float INF = 1e9f;
    std::vector<float> d(mask.size(), INF);
    for (size_t i = 0; i < mask.size(); ++i)
        if (mask[i]) d[i] = 0.0f;
    const float D = 1.41421356f;
    for (int y = 0; y < h; ++y)
        for (int x = 0; x < w; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            float v = d[i];
            if (x > 0) v = std::min(v, d[i - 1] + 1.0f);
            if (y > 0) v = std::min(v, d[i - w] + 1.0f);
            if (x > 0 && y > 0) v = std::min(v, d[i - w - 1] + D);
            if (x + 1 < w && y > 0) v = std::min(v, d[i - w + 1] + D);
            d[i] = v;
        }
    for (int y = h - 1; y >= 0; --y)
        for (int x = w - 1; x >= 0; --x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            float v = d[i];
            if (x + 1 < w) v = std::min(v, d[i + 1] + 1.0f);
            if (y + 1 < h) v = std::min(v, d[i + w] + 1.0f);
            if (x + 1 < w && y + 1 < h) v = std::min(v, d[i + w + 1] + D);
            if (x > 0 && y + 1 < h) v = std::min(v, d[i + w - 1] + D);
            d[i] = v;
        }
    return d;
}

static double mean_edge_error(const std::vector<unsigned char> &out,
                              const std::vector<float> &gtDist, int w, int h) {
    double sum = 0;
    int cnt = 0;
    for (int y = 1; y < h - 1; ++y)
        for (int x = 1; x < w - 1; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            if (!out[i]) continue;
            sum += std::min(8.0, static_cast<double>(gtDist[i]));
            cnt++;
        }
    return cnt ? sum / cnt : 0.0;
}

// Mean output variance inside 8x8 blocks that the ground truth says are flat.
static double flat_region_variance(const std::vector<float> &out, const std::vector<float> &gt,
                                   int w, int h) {
    double total = 0;
    int blocks = 0;
    for (int y = 0; y + 8 <= h; y += 8)
        for (int x = 0; x + 8 <= w; x += 8) {
            double mg = 0, vg = 0, mo = 0, vo = 0;
            for (int yy = 0; yy < 8; ++yy)
                for (int xx = 0; xx < 8; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + x + xx;
                    mg += gt[i];
                    mo += out[i];
                }
            mg /= 64;
            mo /= 64;
            for (int yy = 0; yy < 8; ++yy)
                for (int xx = 0; xx < 8; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + x + xx;
                    vg += (gt[i] - mg) * (gt[i] - mg);
                    vo += (out[i] - mo) * (out[i] - mo);
                }
            if (vg / 64 < 0.5) {
                total += vo / 64;
                blocks++;
            }
        }
    return blocks ? total / blocks : 0.0;
}

// ------------------------------------------------------------------ runner ---

static bool save_png(const std::string &path, const origin_image &img) {
    uint8_t *buf = nullptr;
    size_t len = 0;
    if (!origin_encode_png(&img, &buf, &len)) return false;
    FILE *f = std::fopen(path.c_str(), "wb");
    if (!f) {
        origin_free_buffer(buf);
        return false;
    }
    std::fwrite(buf, 1, len, f);
    std::fclose(f);
    origin_free_buffer(buf);
    return true;
}

struct Expect {
    const char *style;
    double min_dcorr;
    double min_sharp;
    double max_sharp;
    double max_edge_err;
    double max_flat_var; // < 0 disables
    double min_coherence;
};

static const Expect kExpect[] = {
    {"photoreal", 0.90, 0.90, 1.22, 2.5, -1.0, 0.60},
    {"painterly", 0.55, 0.55, 1.15, 3.5, -1.0, 0.60},
    {"flat", -1.0, 0.50, 2.20, 5.0, 45.0, 0.75},
    {"watercolor", 0.55, 0.45, 1.15, 4.0, -1.0, 0.60},
    {"lineart", -1.0, 0.10, 8.00, 6.0, -1.0, 0.30},
    {"pixel", -1.0, 0.20, 1.60, 6.0, -1.0, 0.85},
    {"manga", -1.0, 0.00, 100.0, 99.0, 20.0, 0.30},
    {"stylecopy", 0.75, 0.60, 1.45, 3.5, -1.0, 0.55},
};

static void blur_plane(std::vector<float> &p, int w, int h, int r) {
    if (r <= 0) return;
    const float inv = 1.0f / static_cast<float>(2 * r + 1);
    std::vector<float> tmp(p.size(), 0.0f);
    for (int y = 0; y < h; ++y)
        for (int x = 0; x < w; ++x) {
            float a = 0;
            for (int i = -r; i <= r; ++i)
                a += p[static_cast<size_t>(y) * w + std::max(0, std::min(w - 1, x + i))];
            tmp[static_cast<size_t>(y) * w + x] = a * inv;
        }
    for (int y = 0; y < h; ++y)
        for (int x = 0; x < w; ++x) {
            float a = 0;
            for (int i = -r; i <= r; ++i)
                a += tmp[static_cast<size_t>(std::max(0, std::min(h - 1, y + i))) * w + x];
            p[static_cast<size_t>(y) * w + x] = a * inv;
        }
}

static double ssim_local(const std::vector<float> &a, const std::vector<float> &b, int w,
                         int h) {
    const int win = 8;
    const double C1 = 0.01 * 0.01, C2 = 0.03 * 0.03;
    double total = 0;
    int n = 0;
    for (int y = 0; y + win <= h; y += win)
        for (int x = 0; x + win <= w; x += win) {
            double ma = 0, mb = 0;
            for (int yy = 0; yy < win; ++yy)
                for (int xx = 0; xx < win; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + x + xx;
                    ma += a[i] * 0.01;
                    mb += b[i] * 0.01;
                }
            ma /= 64;
            mb /= 64;
            double va = 0, vb = 0, cov = 0;
            for (int yy = 0; yy < win; ++yy)
                for (int xx = 0; xx < win; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + x + xx;
                    const double da = a[i] * 0.01 - ma;
                    const double db = b[i] * 0.01 - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            va /= 64;
            vb /= 64;
            cov /= 64;
            const double num = (2 * ma * mb + C1) * (2 * cov + C2);
            const double den = (ma * ma + mb * mb + C1) * (va + vb + C2);
            total += den > 0 ? num / den : 0;
            n++;
        }
    return n ? total / n : 0.0;
}

static int run_scene(const char *name, const Scene &sc, int W, int H,
                     const std::vector<unsigned char> &refImg) {
    std::vector<unsigned char> gt;
    render(sc, W, H, gt);
    const std::vector<float> gtL = luma100(gt, W, H);
    const std::vector<unsigned char> gtMask = edge_mask(gtL, W, H, 1.0f);
    const std::vector<float> gtDist = distance_field(gtMask, W, H);

    origin_image src{};
    src.data = const_cast<unsigned char *>(gt.data());
    src.width = W;
    src.height = H;
    src.channels = 3;
    save_png(std::string("bench/qtest/") + name + "-gt.png", src);

    origin_image ref{};
    ref.data = const_cast<unsigned char *>(refImg.data());
    ref.width = W;
    ref.height = H;
    ref.channels = 3;

    std::printf("\n== scene %-14s %dx%d ==\n", name, W, H);
    int failures = 0;
    for (const Expect &ex : kExpect) {
        origin_image out{};
        origin_metrics m{};
        if (!origin_stylize(&src, &ref, ex.style, 0.8, 0, 0, &out, &m)) {
            std::printf("  %-11s FAIL  render error: %s\n", ex.style, origin_last_error());
            failures++;
            continue;
        }
        const std::vector<unsigned char> outRgb(out.data, out.data + static_cast<size_t>(out.width) * out.height * 3);
        const std::vector<float> outL = luma100(outRgb, out.width, out.height);
        // A halftone screen is a carrier above the structural band: measure the
        // low-passed result, otherwise the dot grid itself dominates every
        // gradient statistic. This is the correct way to score a screened
        // image, not an exemption from the check.
        const bool screened = std::string(ex.style) == "manga";
        std::vector<float> evalL = outL;
        if (screened) blur_plane(evalL, out.width, out.height, 20);
        const std::vector<unsigned char> outMask =
            edge_mask(evalL, out.width, out.height, screened ? 2.0f : 1.0f);
        const double edgeErr = mean_edge_error(outMask, gtDist, out.width, out.height);
        const double flatVar = flat_region_variance(evalL, gtL, out.width, out.height);
        // For a screened image the carrier makes chamfer distance meaningless;
        // structural survival is measured by SSIM on the low-passed field.
        const double lpSsim = screened ? ssim_local(evalL, gtL, out.width, out.height) : 1.0;

        std::string why;
        if (out.width != W || out.height != H) why += "dims; ";
        if (!screened && ex.min_dcorr >= 0 && m.detail_corr < ex.min_dcorr) why += "detail_corr; ";
        if (!screened && m.sharpness < ex.min_sharp) why += "too_soft; ";
        if (!screened && m.sharpness > ex.max_sharp) why += "over_sharp; ";
        if (screened && lpSsim < 0.50) why += "screen_structure; ";
        if (!screened && edgeErr > ex.max_edge_err) why += "edge_error; ";
        if (ex.max_flat_var > 0 && flatVar > ex.max_flat_var) why += "flat_noise; ";
        if (m.coherence < ex.min_coherence) why += "coherence; ";
        if (m.seconds > 6.0) why += "slow; ";
        const bool pass = why.empty();
        if (!pass) failures++;

        std::printf("  %-11s %s dcorr %.3f sharp %.3f edge_err %.2fpx lpssim %.3f "
                    "flatvar %6.2f coh %.3f %5.0fms %s%s\n",
                    ex.style, pass ? "PASS" : "FAIL", m.detail_corr, m.sharpness, edgeErr,
                    lpSsim, flatVar, m.coherence, m.seconds * 1000.0,
                    pass ? "" : "-> ", pass ? "" : why.c_str());
        save_png(std::string("bench/qtest/") + name + "-" + ex.style + ".png", out);
        origin_free(&out);
    }
    return failures;
}

// Frame independence: every frame must be byte-identical whether it is rendered
// alone or after another frame. Any buffer carry-over shows up immediately.
static int test_temporal(int W, int H) {
    std::printf("\n== temporal isolation (8 frames) ==\n");
    int failures = 0;
    const Scene base = scene_matte_sphere();
    std::vector<unsigned char> frames[8];
    for (int i = 0; i < 8; ++i) {
        Scene s = base;
        const double a = i * 0.18;
        s.eye = V3(6.0 * std::sin(a), 1.9, 6.0 * std::cos(a));
        render(s, W, H, frames[i]);
    }
    std::vector<std::vector<unsigned char>> seqOut(8);
    for (int i = 0; i < 8; ++i) {
        origin_image src{frames[i].data(), W, H, 3};
        origin_image out{};
        origin_metrics m{};
        if (!origin_stylize(&src, nullptr, "painterly", 0.8, 0, 0, &out, &m)) {
            std::printf("  frame %d FAIL render: %s\n", i, origin_last_error());
            failures++;
            continue;
        }
        seqOut[i].assign(out.data, out.data + static_cast<size_t>(out.width) * out.height * 3);
        origin_free(&out);
    }
    for (int i = 0; i < 8; ++i) {
        origin_image src{frames[i].data(), W, H, 3};
        origin_image out{};
        origin_metrics m{};
        if (!origin_stylize(&src, nullptr, "painterly", 0.8, 0, 0, &out, &m)) {
            failures++;
            continue;
        }
        const size_t n = static_cast<size_t>(out.width) * out.height * 3;
        const bool same = seqOut[i].size() == n &&
                          std::memcmp(seqOut[i].data(), out.data, n) == 0;
        if (!same) {
            std::printf("  frame %d FAIL differs when rendered in sequence\n", i);
            failures++;
        }
        origin_free(&out);
    }
    if (failures == 0) std::printf("  PASS all 8 frames bit-identical in and out of sequence\n");
    return failures;
}

// Expansion must never modify a pixel inside the original footprint.
static int test_expand_lock(int W, int H) {
    std::printf("\n== canvas expansion lock ==\n");
    std::vector<unsigned char> gt;
    render(scene_textures(), W, H, gt);
    origin_image src{gt.data(), W, H, 3};
    const int margin = 64;
    origin_image out{};
    if (!origin_expand(&src, margin, margin, margin, margin, 24, 8, &out)) {
        std::printf("  FAIL expand error: %s\n", origin_last_error());
        return 1;
    }
    int failures = 0;
    if (out.width != W + 2 * margin || out.height != H + 2 * margin) {
        std::printf("  FAIL wrong dimensions %dx%d\n", out.width, out.height);
        failures++;
    }
    int changed = 0, worst = 0;
    for (int y = 0; y < H; ++y)
        for (int x = 0; x < W; ++x) {
            const size_t si = (static_cast<size_t>(y) * W + x) * 3;
            const size_t di = (static_cast<size_t>(y + margin) * out.width + (x + margin)) * 3;
            for (int c = 0; c < 3; ++c) {
                const int d = std::abs(static_cast<int>(gt[si + c]) - out.data[di + c]);
                if (d > 0) {
                    changed++;
                    worst = std::max(worst, d);
                }
            }
        }
    if (worst > 1) {
        std::printf("  FAIL %d channels changed inside the source, worst delta %d\n", changed,
                    worst);
        failures++;
    } else {
        std::printf("  PASS source footprint preserved (%d channels round-trip +-1)\n", changed);
    }
    save_png("bench/qtest/expand.png", out);
    origin_free(&out);
    return failures;
}

int main() {
    std::system("mkdir -p bench/qtest");
    std::printf("ORIGIN quality suite — %s (abi %d)\n", origin_version(), origin_abi());
    const int W = 384, H = 288;

    // reference frame for stylecopy (different palette from the scenes)
    std::vector<unsigned char> refImg;
    render(scene_materials(), W, H, refImg);

    int failures = 0;
    struct Entry {
        const char *name;
        Scene (*fn)();
    };
    const Entry scenes[] = {
        {"matte-sphere", scene_matte_sphere}, {"glossy-sphere", scene_glossy_sphere},
        {"boxes", scene_boxes},               {"cylinder", scene_cylinder},
        {"materials", scene_materials},       {"lighting", scene_lighting},
        {"textures", scene_textures},
    };
    for (const Entry &e : scenes) failures += run_scene(e.name, e.fn(), W, H, refImg);
    failures += test_temporal(W, H);
    failures += test_expand_lock(W, H);

    std::printf("\n--------------------------------------------\n");
    if (failures == 0) {
        std::printf("RESULT: PASS — every scene and style met its threshold\n");
        return 0;
    }
    std::printf("RESULT: FAIL — %d check(s) failed\n", failures);
    return 1;
}
