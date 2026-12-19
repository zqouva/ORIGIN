// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: c++20 pde field implementation (radix-2 fft, bicubic advection, scharr perona-malik, gray-scott, stein-style score pull)
// @purpose: edge-locking multi-scale diffusion renderer in oklab
// @timestamp: 2026-12-08

#include "pde_engine.hpp"
#include <algorithm>
#include <cmath>
#include <numbers>

namespace viscera::pde {

// [`prng`]
static inline uint64_t splitmix(uint64_t& s) {
    uint64_t z = (s += 0x9E3779B97F4A7C15ull);
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ull;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBull;
    return z ^ (z >> 31);
}
static inline float rnd(uint64_t& s) { return (float)((splitmix(s) >> 40) & 0xFFFFFF) / 16777216.0f; }

// [`fft_radix2`]
static void fft1(std::vector<float>& re, std::vector<float>& im, int n, bool inv) {
    for (int i = 1, j = 0; i < n; ++i) {
        int bit = n >> 1;
        for (; j & bit; bit >>= 1) j ^= bit;
        j ^= bit;
        if (i < j) { std::swap(re[i], re[j]); std::swap(im[i], im[j]); }
    }
    for (int len = 2; len <= n; len <<= 1) {
        double ang = 2.0 * std::numbers::pi / len * (inv ? 1.0 : -1.0);
        for (int i = 0; i < n; i += len) {
            for (int j = 0; j < len / 2; ++j) {
                float wr = (float)std::cos(ang * j), wi = (float)std::sin(ang * j);
                int a = i + j, b = i + j + len / 2;
                float ur = re[a], ui = im[a];
                float vr = re[b] * wr - im[b] * wi;
                float vi = re[b] * wi + im[b] * wr;
                re[a] = ur + vr; im[a] = ui + vi;
                re[b] = ur - vr; im[b] = ui - vi;
            }
        }
    }
    if (inv) {
        float s = 1.0f / (float)n;
        for (int i = 0; i < n; ++i) { re[i] *= s; im[i] *= s; }
    }
}

void fft2(std::vector<float>& re, std::vector<float>& im, int n, bool inverse) {
    std::vector<float> rr(n), ii(n);
    for (int y = 0; y < n; ++y) {
        for (int x = 0; x < n; ++x) { rr[x] = re[y * n + x]; ii[x] = im[y * n + x]; }
        fft1(rr, ii, n, inverse);
        for (int x = 0; x < n; ++x) { re[y * n + x] = rr[x]; im[y * n + x] = ii[x]; }
    }
    for (int x = 0; x < n; ++x) {
        for (int y = 0; y < n; ++y) { rr[y] = re[y * n + x]; ii[y] = im[y * n + x]; }
        fft1(rr, ii, n, inverse);
        for (int y = 0; y < n; ++y) { re[y * n + x] = rr[y]; im[y * n + x] = ii[y]; }
    }
}

// [`field_core`]
void Field::resize(int w_, int h_) {
    w = w_; h = h_;
    L.assign(w * h, 0.5f); A_.assign(w * h, 1.0f); B_.assign(w * h, 0.0f);
    ca.assign(w * h, 0.0f); cb.assign(w * h, 0.0f);
}

static void spectral_plane(std::vector<float>& out, int n, uint64_t seed, float alpha) {
    std::vector<float> re(n * n), im(n * n);
    for (int i = 0; i < n * n; ++i) { re[i] = rnd(seed) * 2.0f - 1.0f; im[i] = rnd(seed) * 2.0f - 1.0f; }
    fft2(re, im, n, false);
    for (int y = 0; y < n; ++y) {
        for (int x = 0; x < n; ++x) {
            int i = y * n + x;
            float fy = (y <= n / 2 ? y : y - n) / (float)n;
            float fx = (x <= n / 2 ? x : x - n) / (float)n;
            float fr = std::sqrt(fx * fx + fy * fy) + 1e-3f;
            float amp = 1.0f / std::pow(fr, alpha);
            re[i] *= amp; im[i] *= amp;
        }
    }
    fft2(re, im, n, true);
    double mean = 0.0, var = 0.0;
    for (int i = 0; i < n * n; ++i) mean += re[i];
    mean /= (double)(n * n);
    for (int i = 0; i < n * n; ++i) var += (re[i] - mean) * (re[i] - mean);
    float sd = (float)std::sqrt(var / (double)(n * n)) + 1e-6f;
    out.resize(n * n);
    for (int i = 0; i < n * n; ++i) out[i] = (float)((re[i] - mean) / sd);
}

void Field::spectral_init(uint64_t seed, float alpha) {
    std::vector<float> p0, p1, p2;
    spectral_plane(p0, w, seed, alpha);
    spectral_plane(p1, w, seed ^ 0x9E3779B9ull, alpha);
    spectral_plane(p2, w, seed ^ 0x85EBCA6Bull, alpha);
    for (int i = 0; i < w * h; ++i) {
        L[i] = std::clamp(0.55f + 0.16f * p0[i], 0.02f, 0.98f);
        ca[i] = 0.09f * p1[i];
        cb[i] = 0.09f * p2[i];
    }
}

// [`bicubic`]
static float sample_bicubic(const std::vector<float>& f, int w, int h, float x, float y) {
    auto cl = [](int v, int n) { return std::clamp(v, 0, n - 1); };
    auto at = [&](int ix, int iy) { return f[cl(iy, h) * w + cl(ix, w)]; };
    auto K = [](float t) {
        t = std::fabs(t);
        if (t <= 1.0f) return 1.5f * t * t * t - 2.5f * t * t + 1.0f;
        if (t < 2.0f) return -0.5f * t * t * t + 2.5f * t * t - 4.0f * t + 2.0f;
        return 0.0f;
    };
    int ix = (int)std::floor(x), iy = (int)std::floor(y);
    float fx = x - ix, fy = y - iy, acc = 0.0f;
    for (int m = -1; m <= 2; ++m)
        for (int n = -1; n <= 2; ++n)
            acc += at(ix + n, iy + m) * K(fx - n) * K(fy - m);
    return acc;
}

void Field::advect(uint64_t seed, float dt, float strength) {
    std::vector<float> psi;
    spectral_plane(psi, w, seed ^ 0x27D4EB2Full, 1.2f);
    std::vector<float> nL = L, na = ca, nb = cb;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            int xm = std::max(0, x - 1), xp = std::min(w - 1, x + 1);
            int ym = std::max(0, y - 1), yp = std::min(h - 1, y + 1);
            float dpdy = (psi[yp * w + x] - psi[ym * w + x]) * 0.5f;
            float dpdx = (psi[y * w + xp] - psi[y * w + xm]) * 0.5f;
            float vx = dpdy, vy = -dpdx;
            float sx = x - dt * strength * vx;
            float sy = y - dt * strength * vy;
            int i = y * w + x;
            nL[i] = sample_bicubic(L, w, h, sx, sy);
            na[i] = sample_bicubic(ca, w, h, sx, sy);
            nb[i] = sample_bicubic(cb, w, h, sx, sy);
        }
    }
    L.swap(nL); ca.swap(na); cb.swap(nb);
}

// [`perona_malik_scharr_shock`]
static void pm_channel(std::vector<float>& u, int w, int h, float dt, float k_edge, float dt_shock) {
    std::vector<float> out = u;
    const float invk2 = -1.0f / std::max(k_edge * k_edge, 1e-6f);
    auto g = [&](int x, int y) { return u[std::clamp(y, 0, h - 1) * w + std::clamp(x, 0, w - 1)]; };
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            float gx = (3.0f * (g(x + 1, y - 1) - g(x - 1, y - 1)) + 10.0f * (g(x + 1, y) - g(x - 1, y)) +
                        3.0f * (g(x + 1, y + 1) - g(x - 1, y + 1))) / 16.0f;
            float gy = (3.0f * (g(x - 1, y + 1) - g(x - 1, y - 1)) + 10.0f * (g(x, y + 1) - g(x, y - 1)) +
                        3.0f * (g(x + 1, y + 1) - g(x + 1, y - 1))) / 16.0f;
            float mag2 = gx * gx + gy * gy;
            float c = std::exp(mag2 * invk2);
            float dN = g(x, y - 1) - g(x, y), dS = g(x, y + 1) - g(x, y);
            float dW = g(x - 1, y) - g(x, y), dE = g(x + 1, y) - g(x, y);
            float div = c * (dN + dS + dW + dE);
            float lap = dN + dS + dW + dE;
            // estimator half: one-sided min/max of the neighbourhood
            float lo = std::min({g(x, y), g(x, y - 1), g(x, y + 1), g(x - 1, y), g(x + 1, y)});
            float hi = std::max({g(x, y), g(x, y - 1), g(x, y + 1), g(x - 1, y), g(x + 1, y)});
            // corrector half: shock toward whichever extreme we are nearer, so both
            // sides of the edge steepen instead of only one (halves gradient reversal)
            float centre = g(x, y);
            float pull = (centre - lo < hi - centre) ? (lo - centre) : (centre - hi);
            float shock = std::sqrt(mag2);
            out[y * w + x] = std::clamp(centre + dt * div - dt_shock * shock * (1.0f - c)
                                        + dt_shock * 0.5f * pull * (1.0f - c), 0.0f, 1.0f);
        }
    }
    u.swap(out);
}

void Field::diffuse_shock(float dt, float k_edge, float dt_shock) {
    pm_channel(L, w, h, dt, k_edge, dt_shock);
}

// [`gray_scott`]
void Field::reaction(float dt, float feed, float kill) {
    std::vector<float> nA = A_, nB = B_;
    const float da = 0.16f, db = 0.08f;
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int i = y * w + x;
            float lapA = A_[i - w] + A_[i + w] + A_[i - 1] + A_[i + 1] - 4.0f * A_[i];
            float lapB = B_[i - w] + B_[i + w] + B_[i - 1] + B_[i + 1] - 4.0f * B_[i];
            float abb = A_[i] * B_[i] * B_[i];
            nA[i] = std::clamp(A_[i] + dt * (da * lapA - abb + feed * (1.0f - A_[i])), 0.0f, 1.0f);
            nB[i] = std::clamp(B_[i] + dt * (db * lapB + abb - (kill + feed) * B_[i]), 0.0f, 1.0f);
        }
    }
    A_.swap(nA); B_.swap(nB);
}

// [`blinn_phong_from_morphogen`]
void Field::shade_from_morphogen() {
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int i = y * w + x;
            float bx = (B_[i + 1] - B_[i - 1]) * 2.2f;
            float by = (B_[i + w] - B_[i - w]) * 2.2f;
            float nx = -bx, ny = -by, nz = 1.0f;
            float inv = 1.0f / std::sqrt(nx * nx + ny * ny + nz * nz);
            nx *= inv; ny *= inv; nz *= inv;
            float lx = -0.42f, ly = -0.58f, lz = 0.70f;
            float ndl = std::max(0.0f, nx * lx + ny * ly + nz * lz);
            float hx = lx, hy = ly, hz = lz + 1.0f;
            float hinv = 1.0f / std::sqrt(hx * hx + hy * hy + hz * hz);
            float ndh = std::max(0.0f, nx * hx * hinv + ny * hy * hinv + nz * hz * hinv);
            float spec = std::pow(ndh, 40.0f) * 0.10f;
            L[i] = std::clamp(L[i] * (0.955f + 0.075f * ndl) + spec, 0.0f, 1.0f);
        }
    }
}

// [`score_pull`]
void Field::score_pull(const std::vector<float>& guide, float sigma, float lambda) {
    if (guide.size() < (size_t)(w * h * 3)) return;
    const float inv2s2 = -1.0f / (2.0f * std::max(sigma * sigma, 1e-6f));
    const float invs2 = 1.0f / std::max(sigma * sigma, 1e-6f);
    std::vector<float> nL = L, na = ca, nb = cb;
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int i = y * w + x;
            float dN = L[i - w] - L[i], dS = L[i + w] - L[i];
            float dW = L[i - 1] - L[i], dE = L[i + 1] - L[i];
            float mag2 = 0.25f * ((dE - dW) * (dE - dW) + (dS - dN) * (dS - dN));
            float c = std::exp(-mag2 / std::max(0.0025f, 1e-6f));
            if (c < 0.5f) continue;   // never average across edges

            float sr = 0, sg = 0, sb = 0, sw = 0;
            for (int dy = -1; dy <= 1; ++dy) {
                for (int dx = -1; dx <= 1; ++dx) {
                    int gi = ((y + dy) * w + (x + dx)) * 3;
                    float dr = guide[gi] - L[i];
                    float dg = guide[gi + 1] - ca[i];
                    float db = guide[gi + 2] - cb[i];
                    float wgt = std::exp((dr * dr + dg * dg + db * db) * inv2s2);
                    sr += guide[gi] * wgt; sg += guide[gi + 1] * wgt; sb += guide[gi + 2] * wgt; sw += wgt;
                }
            }
            float sL = (sr / sw - L[i]) * invs2;
            float sa = (sg / sw - ca[i]) * invs2;
            float sb2 = (sb / sw - cb[i]) * invs2;
            float amt = lambda * c;
            nL[i] = std::clamp(L[i] + amt * sL * 0.02f, 0.0f, 1.0f);
            na[i] = std::clamp(ca[i] + amt * sa * 0.02f, -0.35f, 0.35f);
            nb[i] = std::clamp(cb[i] + amt * sb2 * 0.02f, -0.35f, 0.35f);
        }
    }
    L.swap(nL); ca.swap(na); cb.swap(nb);
}

// [`upsample`]
void Field::upsample_from(const Field& src) {
    resize(src.w * 2, src.h * 2);
    for (int y = 0; y < h; ++y)
        for (int x = 0; x < w; ++x) {
            float sx = (x + 0.5f) * 0.5f - 0.5f, sy = (y + 0.5f) * 0.5f - 0.5f;
            int i = y * w + x;
            L[i] = sample_bicubic(src.L, src.w, src.h, sx, sy);
            ca[i] = sample_bicubic(src.ca, src.w, src.h, sx, sy);
            cb[i] = sample_bicubic(src.cb, src.w, src.h, sx, sy);
            A_[i] = src.A_[std::clamp((int)sy, 0, src.h - 1) * src.w + std::clamp((int)sx, 0, src.w - 1)];
            B_[i] = src.B_[std::clamp((int)sy, 0, src.h - 1) * src.w + std::clamp((int)sx, 0, src.w - 1)];
        }
}

// [`oklab_to_rgb`]
void Field::to_rgb(std::vector<uint8_t>& out) const {
    out.resize((size_t)w * h * 3);
    for (int i = 0; i < w * h; ++i) {
        float l_ = L[i] + 0.3963377774f * ca[i] + 0.2158037573f * cb[i];
        float m_ = L[i] - 0.1055613458f * ca[i] - 0.0638541728f * cb[i];
        float s_ = L[i] - 0.0894841775f * ca[i] - 1.2914855480f * cb[i];
        float l = l_ * l_ * l_, m = m_ * m_ * m_, s = s_ * s_ * s_;
        float r = 4.0767416621f * l - 3.3077115913f * m + 0.2309699292f * s;
        float g = -1.2684380046f * l + 2.6097574011f * m - 0.3413193965f * s;
        float b = -0.0041960863f * l - 0.7034186147f * m + 1.7076147010f * s;
        out[i * 3] = (uint8_t)std::clamp((int)(std::clamp(r, 0.0f, 1.0f) * 255.0f), 0, 255);
        out[i * 3 + 1] = (uint8_t)std::clamp((int)(std::clamp(g, 0.0f, 1.0f) * 255.0f), 0, 255);
        out[i * 3 + 2] = (uint8_t)std::clamp((int)(std::clamp(b, 0.0f, 1.0f) * 255.0f), 0, 255);
    }
}


// [`guide_flatten`]
static std::vector<float> build_guide_flat(const Field& g) {
    std::vector<float> out((size_t)g.w * g.h * 3);
    for (int i = 0; i < g.w * g.h; ++i) {
        out[i * 3] = g.L[i];
        out[i * 3 + 1] = g.ca[i];
        out[i * 3 + 2] = g.cb[i];
    }
    return out;
}

// [`pyramid_render`]
struct GuideChannels { std::vector<float> L, a, b; int w, h; };

static GuideChannels make_channels(const std::vector<float>& guide, int gw, int gh) {
    GuideChannels g; g.w = gw; g.h = gh; g.L.resize((size_t)gw*gh); g.a.resize((size_t)gw*gh); g.b.resize((size_t)gw*gh);
    for (int k = 0; k < gw * gh; ++k) {
        g.L[k] = guide[(size_t)k * 3];
        g.a[k] = guide[(size_t)k * 3 + 1];
        g.b[k] = guide[(size_t)k * 3 + 2];
    }
    return g;
}

static void load_guide(Field& f, const GuideChannels& g) {
    for (int y = 0; y < f.h; ++y) {
        for (int x = 0; x < f.w; ++x) {
            float sx = (x + 0.5f) * (float)g.w / (float)f.w - 0.5f;
            float sy = (y + 0.5f) * (float)g.h / (float)f.h - 0.5f;
            int i = y * f.w + x;
            f.L[i]  = std::clamp(sample_bicubic(g.L, g.w, g.h, sx, sy), 0.0f, 1.0f);
            f.ca[i] = std::clamp(sample_bicubic(g.a, g.w, g.h, sx, sy), -0.4f, 0.4f);
            f.cb[i] = std::clamp(sample_bicubic(g.b, g.w, g.h, sx, sy), -0.4f, 0.4f);
        }
    }
}

static void inject_noise(Field& f, uint64_t seed, float amount, float alpha) {
    std::vector<float> n0, n1, n2;
    spectral_plane(n0, f.w, seed, alpha);
    spectral_plane(n1, f.w, seed ^ 0x1234567ull, alpha);
    spectral_plane(n2, f.w, seed ^ 0x89ABCDEull, alpha);
    for (int i = 0; i < f.w * f.h; ++i) {
        f.L[i] = std::clamp(f.L[i] + amount * n0[i], 0.0f, 1.0f);
        f.ca[i] = std::clamp(f.ca[i] + amount * 0.6f * n1[i], -0.4f, 0.4f);
        f.cb[i] = std::clamp(f.cb[i] + amount * 0.6f * n2[i], -0.4f, 0.4f);
    }
}

static void seed_morphogen(Field& f) {
    for (int i = 0; i < f.w * f.h; ++i) {
        f.A_[i] = 1.0f;
        f.B_[i] = (f.L[i] < 0.42f) ? 0.32f : 0.04f;   // reaction grows in shadows
    }
}

std::vector<uint8_t> render(const std::vector<float>& guide, int w, int h, uint64_t seed, const Params& p) {
    const bool has_guide = guide.size() >= (size_t)(w * h * 3);
    GuideChannels gc;
    if (has_guide) gc = make_channels(guide, w, h);
    const int base = 128;

    Field f;
    f.resize(base, base);
    if (has_guide) {
        load_guide(f, gc);
        inject_noise(f, seed, 0.018f, p.alpha);        // 3% texture, not 100% static
    } else {
        f.spectral_init(seed, p.alpha);
    }
    seed_morphogen(f);

    // flatten the guide's posterised bands before crystallising edges
    const int smooth_iters = has_guide ? 26 : p.coarse_iters;
    for (int it = 0; it < smooth_iters; ++it) {
        float t = (float)it / std::max(1, smooth_iters - 1);
        f.diffuse_shock(p.dt * 0.55f, p.k_edge * (2.2f - 1.4f * t), p.dt_shock * 0.20f * t);
        f.reaction(p.dt * 0.8f, p.f, p.k);
        if (has_guide && it == smooth_iters / 2) {
            // re-anchor halfway so drift never accumulates
            Field re; re.resize(base, base);
            load_guide(re, gc);
            for (int i = 0; i < base * base; ++i) {
                f.L[i]  = 0.65f * re.L[i]  + 0.35f * f.L[i];
                f.ca[i] = 0.65f * re.ca[i] + 0.35f * f.ca[i];
                f.cb[i] = 0.65f * re.cb[i] + 0.35f * f.cb[i];
            }
        }
    }

    Field cur = f;
    while (cur.w < w) {
        Field up;
        up.upsample_from(cur);
        if (has_guide) {
            Field re; re.resize(up.w, up.h);
            load_guide(re, gc);
            // at each level: keep 82% of guide so detail tracks the composition
            for (int i = 0; i < up.w * up.h; ++i) {
                up.L[i]  = 0.18f * up.L[i]  + 0.82f * re.L[i];
                up.ca[i] = 0.18f * up.ca[i] + 0.82f * re.ca[i];
                up.cb[i] = 0.18f * up.cb[i] + 0.82f * re.cb[i];
            }
            inject_noise(up, seed + up.w, 0.012f, p.alpha);
            seed_morphogen(up);
        }
        const int it_n = has_guide ? 14 : p.detail_iters;
        for (int it = 0; it < it_n; ++it) {
            up.diffuse_shock(p.dt * 0.35f, p.k_edge * 0.45f, p.dt_shock * 0.35f);
            up.reaction(p.dt * 0.6f, p.f, p.k);
        }
        up.shade_from_morphogen();
        cur = up;
    }

    if (cur.w != w || cur.h != h) {
        Field scaled;
        scaled.resize(w, h);
        for (int y = 0; y < h; ++y)
            for (int x = 0; x < w; ++x) {
                int i = y * w + x;
                float sx = (x + 0.5f) * (float)cur.w / (float)w - 0.5f;
                float sy = (y + 0.5f) * (float)cur.h / (float)h - 0.5f;
                scaled.L[i] = sample_bicubic(cur.L, cur.w, cur.h, sx, sy);
                scaled.ca[i] = sample_bicubic(cur.ca, cur.w, cur.h, sx, sy);
                scaled.cb[i] = sample_bicubic(cur.cb, cur.w, cur.h, sx, sy);
            }
        cur = scaled;
    }

    std::vector<uint8_t> out;
    cur.to_rgb(out);
    return out;
}

} // namespace viscera::pde

// [`c_abi_pde`]
extern "C" {

std::vector<uint8_t>* pde_render(const float* guide, int w, int h, uint64_t seed,
                                 const int* params, uint8_t has_guide) {
    viscera::pde::Params p;
    if (params) {
        p.alpha = 1.15f + 0.55f * (float)((seed >> 5) & 0xFF) / 255.0f;
        p.f = 0.022f + 0.020f * (float)((seed >> 11) & 0xFF) / 255.0f;
        p.k = 0.052f + 0.014f * (float)((seed >> 17) & 0xFF) / 255.0f;
        p.lambda_score = has_guide ? 0.30f + 0.25f * (float)((seed >> 23) & 0xFF) / 255.0f : 0.0f;
    }
    std::vector<float> g;
    if (has_guide && guide) g.assign(guide, guide + (size_t)w * h * 3);
    auto* out = new std::vector<uint8_t>(viscera::pde::render(g, w, h, (uint64_t)seed, p));
    return out;
}

const uint8_t* pde_bytes(std::vector<uint8_t>* v) { return v ? v->data() : nullptr; }
size_t pde_size(const std::vector<uint8_t>* v) { return v ? v->size() : 0; }
void pde_free(std::vector<uint8_t>* v) { delete v; }

} // extern "C"
