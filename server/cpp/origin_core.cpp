// ORIGIN compute core — deterministic, non-neural image construction.
// Generation 3.1. The representation is an edge-aware base plus a preserved
// detail band at input resolution — not a field of region averages.
//
//   colour       sRGB <-> linear light, CIE XYZ, CIELAB (D65)
//   decomposition guided filter (He, Sun, Tang 2010), O(1) per pixel
//   orientation  structure tensor of the luminance gradient
//   strokes      line-integral convolution along the tensor tangent
//   edges        Sobel + non-maximum suppression + hysteresis
//   quantisation deterministic k-means palette, 3x3 label mode filter
//   ink          coverage buffer, max-composited once, analytic AA
//   screen       rotated clustered-dot halftone (45 degrees)
//   synthesis    patch quilting with lock mask and minimum-error seam cut
//
// There is no network, no model file, no trained parameter anywhere in this
// translation unit. Output is a pure function of the input bytes and the
// style parameters.

#include "origin_core.h"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <thread>
#include <vector>

#define STB_IMAGE_IMPLEMENTATION
#define STBI_NO_HDR
#define STBI_NO_PIC
#define STBI_NO_PNM
#include "stb_image.h"

#define STB_IMAGE_WRITE_IMPLEMENTATION
#include "stb_image_write.h"

namespace {

thread_local std::string g_error;

void set_error(const std::string &msg) { g_error = msg; }

inline float clampf(float v, float lo, float hi) {
    return v < lo ? lo : (v > hi ? hi : v);
}
inline float saturate(float v) { return clampf(v, 0.0f, 1.0f); }
inline float mixf(float a, float b, float t) { return a + (b - a) * t; }

// ------------------------------------------------------------- parallelism ---
//
// Every per-pixel operation in this file is a pure function of its
// neighbourhood, so index ranges partition without races. Reductions are
// accumulated into preallocated per-pixel buffers and summed afterwards in a
// fixed order, which keeps results identical at any thread count.

int worker_count() {
    static const int n = [] {
        unsigned c = std::thread::hardware_concurrency();
        if (c == 0) c = 2;
        return static_cast<int>(std::min(8u, std::max(1u, c)));
    }();
    return n;
}

template <class F>
void parallel_range(int n, F fn) {
    if (n <= 0) return;
    const int T = std::min(worker_count(), std::max(1, n));
    if (T <= 1 || n < 8192) {
        fn(0, n);
        return;
    }
    std::vector<std::thread> pool;
    pool.reserve(static_cast<size_t>(T - 1));
    for (int t = 0; t < T - 1; ++t) {
        const int a = static_cast<int>(static_cast<long long>(n) * t / T);
        const int b = static_cast<int>(static_cast<long long>(n) * (t + 1) / T);
        pool.emplace_back([&fn, a, b] { fn(a, b); });
    }
    const int a = static_cast<int>(static_cast<long long>(n) * (T - 1) / T);
    fn(a, n);
    for (auto &th : pool) th.join();
}

// ---------------------------------------------------------------- colour ---

inline float srgb_to_linear(float c) {
    return c <= 0.04045f ? c / 12.92f : std::pow((c + 0.055f) / 1.055f, 2.4f);
}
inline float linear_to_srgb(float c) {
    c = saturate(c);
    return c <= 0.0031308f ? c * 12.92f : 1.055f * std::pow(c, 1.0f / 2.4f) - 0.055f;
}

// D65 reference white
constexpr float kXn = 0.95047f, kYn = 1.00000f, kZn = 1.08883f;

inline float lab_f(float t) {
    return t > 0.008856f ? std::cbrt(t) : (7.787f * t + 16.0f / 116.0f);
}
inline float lab_finv(float t) {
    const float t3 = t * t * t;
    return t3 > 0.008856f ? t3 : (t - 16.0f / 116.0f) / 7.787f;
}

void rgb_lin_to_lab(float r, float g, float b, float &L, float &A, float &B) {
    float x = r * 0.4124f + g * 0.3576f + b * 0.1805f;
    float y = r * 0.2126f + g * 0.7152f + b * 0.0722f;
    float z = r * 0.0193f + g * 0.1192f + b * 0.9505f;
    float fx = lab_f(x / kXn), fy = lab_f(y / kYn), fz = lab_f(z / kZn);
    L = 116.0f * fy - 16.0f;
    A = 500.0f * (fx - fy);
    B = 200.0f * (fy - fz);
}

void lab_to_rgb_lin(float L, float A, float B, float &r, float &g, float &b) {
    float fy = (L + 16.0f) / 116.0f;
    float fx = fy + A / 500.0f;
    float fz = fy - B / 200.0f;
    float x = kXn * lab_finv(fx);
    float y = kYn * lab_finv(fy);
    float z = kZn * lab_finv(fz);
    r = x * 3.2406f + y * -1.5372f + z * -0.4986f;
    g = x * -0.9689f + y * 1.8758f + z * 0.0415f;
    b = x * 0.0557f + y * -0.2040f + z * 1.0570f;
}

// ------------------------------------------------------------- containers ---

struct Img {
    int w = 0, h = 0;
    std::vector<float> v; // interleaved linear RGB

    void alloc(int W, int H) {
        w = W;
        h = H;
        v.assign(static_cast<size_t>(W) * H * 3, 0.0f);
    }
    inline int n() const { return w * h; }
    inline float *px(int i) { return &v[static_cast<size_t>(i) * 3]; }
    inline const float *px(int i) const { return &v[static_cast<size_t>(i) * 3]; }
};

struct LabImg {
    int w = 0, h = 0;
    std::vector<float> L, A, B;

    void alloc(int W, int H) {
        w = W;
        h = H;
        const size_t n = static_cast<size_t>(W) * H;
        L.assign(n, 0.0f);
        A.assign(n, 0.0f);
        B.assign(n, 0.0f);
    }
    inline size_t n() const { return static_cast<size_t>(w) * h; }
};

LabImg to_lab(const Img &img) {
    LabImg out;
    out.alloc(img.w, img.h);
    parallel_range(img.n(), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const float *p = img.px(i);
            rgb_lin_to_lab(p[0], p[1], p[2], out.L[static_cast<size_t>(i)],
                           out.A[static_cast<size_t>(i)], out.B[static_cast<size_t>(i)]);
        }
    });
    return out;
}

Img from_lab(const LabImg &lab) {
    Img out;
    out.alloc(lab.w, lab.h);
    parallel_range(out.n(), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            float r, g, b;
            lab_to_rgb_lin(lab.L[static_cast<size_t>(i)], lab.A[static_cast<size_t>(i)],
                           lab.B[static_cast<size_t>(i)], r, g, b);
            float *p = out.px(i);
            p[0] = saturate(r);
            p[1] = saturate(g);
            p[2] = saturate(b);
        }
    });
    return out;
}

// ----------------------------------------------------------- resampling ----
//
// Downscaling integrates the exact source footprint of each destination pixel
// (area average). Point-sampling a decimation is the classic aliasing bug: it
// reads 4 of every k^2 source pixels and folds everything above the new
// Nyquist limit back into the image.

Img resample_area(const Img &src, int nw, int nh) {
    Img out;
    if (nw <= 0 || nh <= 0 || src.w <= 0 || src.h <= 0) return out;
    if (nw == src.w && nh == src.h) return src;

    std::vector<float> tmp(static_cast<size_t>(nw) * src.h * 3, 0.0f);
    const double sx = static_cast<double>(src.w) / nw;
    parallel_range(src.h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            for (int x = 0; x < nw; ++x) {
                const double x0 = x * sx, x1 = x0 + sx;
                int i0 = static_cast<int>(std::floor(x0));
                int i1 = static_cast<int>(std::ceil(x1)) - 1;
                i0 = std::max(0, std::min(i0, src.w - 1));
                i1 = std::max(i0, std::min(i1, src.w - 1));
                float acc[3] = {0, 0, 0};
                double wsum = 0;
                for (int i = i0; i <= i1; ++i) {
                    const double a = std::max(x0, static_cast<double>(i));
                    const double b = std::min(x1, static_cast<double>(i) + 1.0);
                    const double wgt = b - a;
                    if (wgt <= 0) continue;
                    const float *p = src.px(y * src.w + i);
                    acc[0] += p[0] * static_cast<float>(wgt);
                    acc[1] += p[1] * static_cast<float>(wgt);
                    acc[2] += p[2] * static_cast<float>(wgt);
                    wsum += wgt;
                }
                if (wsum <= 1e-9) wsum = 1.0;
                float *d = &tmp[(static_cast<size_t>(y) * nw + x) * 3];
                d[0] = static_cast<float>(acc[0] / wsum);
                d[1] = static_cast<float>(acc[1] / wsum);
                d[2] = static_cast<float>(acc[2] / wsum);
            }
        }
    });

    out.alloc(nw, nh);
    const double sy = static_cast<double>(src.h) / nh;
    parallel_range(nh, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            const double yy0 = y * sy, yy1 = yy0 + sy;
            int j0 = static_cast<int>(std::floor(yy0));
            int j1 = static_cast<int>(std::ceil(yy1)) - 1;
            j0 = std::max(0, std::min(j0, src.h - 1));
            j1 = std::max(j0, std::min(j1, src.h - 1));
            for (int x = 0; x < nw; ++x) {
                float acc[3] = {0, 0, 0};
                double wsum = 0;
                for (int j = j0; j <= j1; ++j) {
                    const double a = std::max(yy0, static_cast<double>(j));
                    const double b = std::min(yy1, static_cast<double>(j) + 1.0);
                    const double wgt = b - a;
                    if (wgt <= 0) continue;
                    const float *p = &tmp[(static_cast<size_t>(j) * nw + x) * 3];
                    acc[0] += p[0] * static_cast<float>(wgt);
                    acc[1] += p[1] * static_cast<float>(wgt);
                    acc[2] += p[2] * static_cast<float>(wgt);
                    wsum += wgt;
                }
                if (wsum <= 1e-9) wsum = 1.0;
                float *d = out.px(y * nw + x);
                d[0] = static_cast<float>(acc[0] / wsum);
                d[1] = static_cast<float>(acc[1] / wsum);
                d[2] = static_cast<float>(acc[2] / wsum);
            }
        }
    });
    return out;
}

void resize_bilinear_plane(const std::vector<float> &in, int iw, int ih,
                           std::vector<float> &out, int ow, int oh) {
    out.assign(static_cast<size_t>(ow) * oh, 0.0f);
    if (iw <= 0 || ih <= 0 || ow <= 0 || oh <= 0) return;
    const float sx = static_cast<float>(iw) / ow;
    const float sy = static_cast<float>(ih) / oh;
    parallel_range(oh, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            float fy = (y + 0.5f) * sy - 0.5f;
            int j0 = static_cast<int>(std::floor(fy));
            const float ty = fy - j0;
            int j1 = std::min(j0 + 1, ih - 1);
            j0 = std::max(0, std::min(j0, ih - 1));
            for (int x = 0; x < ow; ++x) {
                float fx = (x + 0.5f) * sx - 0.5f;
                int i0 = static_cast<int>(std::floor(fx));
                const float tx = fx - i0;
                int i1 = std::min(i0 + 1, iw - 1);
                i0 = std::max(0, std::min(i0, iw - 1));
                const float a = in[static_cast<size_t>(j0) * iw + i0] +
                                (in[static_cast<size_t>(j0) * iw + i1] -
                                 in[static_cast<size_t>(j0) * iw + i0]) * tx;
                const float b = in[static_cast<size_t>(j1) * iw + i0] +
                                (in[static_cast<size_t>(j1) * iw + i1] -
                                 in[static_cast<size_t>(j1) * iw + i0]) * tx;
                out[static_cast<size_t>(y) * ow + x] = a + (b - a) * ty;
            }
        }
    });
}

inline float sample_bilinear_plane(const std::vector<float> &p, int w, int h,
                                   float x, float y) {
    x = clampf(x, 0.0f, static_cast<float>(w - 1));
    y = clampf(y, 0.0f, static_cast<float>(h - 1));
    const int x0 = static_cast<int>(std::floor(x));
    const int y0 = static_cast<int>(std::floor(y));
    const int x1 = std::min(x0 + 1, w - 1);
    const int y1 = std::min(y0 + 1, h - 1);
    const float tx = x - x0, ty = y - y0;
    const float a = p[static_cast<size_t>(y0) * w + x0];
    const float b = p[static_cast<size_t>(y0) * w + x1];
    const float c = p[static_cast<size_t>(y1) * w + x0];
    const float d = p[static_cast<size_t>(y1) * w + x1];
    return mixf(mixf(a, b, tx), mixf(c, d, tx), ty);
}

// ------------------------------------------------------------- box filter ---
//
// Separable running-sum mean. Used as the window operator of the guided
// filter. O(1) per pixel per axis.

void box_blur_plane(std::vector<float> &p, int w, int h, int r) {
    if (r <= 0 || w <= 0 || h <= 0) return;
    const size_t n = static_cast<size_t>(w) * h;
    if (p.size() != n) return;
    const float inv = 1.0f / static_cast<float>(2 * r + 1);
    std::vector<float> tmp(n, 0.0f);

    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            const float *row = &p[static_cast<size_t>(y) * w];
            float acc = 0.0f;
            for (int i = -r; i <= r; ++i)
                acc += row[std::max(0, std::min(i, w - 1))];
            for (int x = 0; x < w; ++x) {
                tmp[static_cast<size_t>(y) * w + x] = acc * inv;
                const int add = std::min(w - 1, x + r + 1);
                const int sub = std::max(0, x - r);
                acc += row[add] - row[sub];
            }
        }
    });

    parallel_range(w, [&](int x0, int x1) {
        for (int x = x0; x < x1; ++x) {
            float acc = 0.0f;
            for (int i = -r; i <= r; ++i)
                acc += tmp[static_cast<size_t>(std::max(0, std::min(i, h - 1))) * w + x];
            for (int y = 0; y < h; ++y) {
                p[static_cast<size_t>(y) * w + x] = acc * inv;
                const int add = std::min(h - 1, y + r + 1);
                const int sub = std::max(0, y - r);
                acc += tmp[static_cast<size_t>(add) * w + x] -
                       tmp[static_cast<size_t>(sub) * w + x];
            }
        }
    });
}

// ----------------------------------------------------------- guided filter --
//
// Locally q_i = a_k I_i + b_k over a window w_k, with
//
//   a_k = cov_k(I,p) / (var_k(I) + eps)
//   b_k = mean_k(p) - a_k mean_k(I)
//
// and q = mean(a) I + mean(b). Where the guide is flat, a -> 0 so the output
// is the local mean (flat surface); where the guide has structure, q follows
// it (edge preserved). This replaces region averaging as the base estimator:
// it is O(1) per pixel and cannot invent a boundary, because the only boundary
// it can express is the guide's.

void guided_coeffs(const std::vector<float> &I, const std::vector<float> &meanI,
                   const std::vector<float> &varI, const std::vector<float> &p,
                   int w, int h, int r, double eps, std::vector<float> &a,
                   std::vector<float> &b) {
    const size_t n = p.size();
    std::vector<float> meanP = p;
    box_blur_plane(meanP, w, h, r);
    std::vector<float> cov(n, 0.0f);
    parallel_range(static_cast<int>(n), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) cov[static_cast<size_t>(i)] =
            I[static_cast<size_t>(i)] * p[static_cast<size_t>(i)];
    });
    box_blur_plane(cov, w, h, r);
    // covariance, not raw product: cov = E[I*p] - E[I]E[p]
    parallel_range(static_cast<int>(n), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            cov[k] -= meanI[k] * meanP[k];
        }
    });
    a.assign(n, 0.0f);
    b.assign(n, 0.0f);
    const float e = static_cast<float>(eps);
    parallel_range(static_cast<int>(n), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            const float ak = cov[k] / (varI[k] + e);
            a[k] = ak;
            b[k] = meanP[k] - ak * meanI[k];
        }
    });
}

void guided_apply(const std::vector<float> &I, const std::vector<float> &meanI,
                  const std::vector<float> &varI, const std::vector<float> &p,
                  int w, int h, int r, double eps, std::vector<float> &out) {
    std::vector<float> a, b;
    guided_coeffs(I, meanI, varI, p, w, h, r, eps, a, b);
    box_blur_plane(a, w, h, r);
    box_blur_plane(b, w, h, r);
    out.assign(p.size(), 0.0f);
    parallel_range(static_cast<int>(p.size()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            out[k] = a[k] * I[k] + b[k];
        }
    });
}

void guide_variance(const std::vector<float> &I, int w, int h, int r,
                    std::vector<float> &meanI, std::vector<float> &varI) {
    meanI = I;
    box_blur_plane(meanI, w, h, r);
    varI.assign(I.size(), 0.0f);
    parallel_range(static_cast<int>(I.size()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            varI[k] = I[k] * I[k];
        }
    });
    box_blur_plane(varI, w, h, r);
    parallel_range(static_cast<int>(I.size()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            varI[k] = std::max(0.0f, varI[k] - meanI[k] * meanI[k]);
        }
    });
}

// base / detail decomposition, single guide (luminance) shared by all channels
void guided_split(const LabImg &in, int r, double epsL, double epsC, LabImg &base,
                  LabImg &detail) {
    const int w = in.w, h = in.h;
    base.alloc(w, h);
    detail.alloc(w, h);
    std::vector<float> meanI, varI;
    guide_variance(in.L, w, h, r, meanI, varI);

    guided_apply(in.L, meanI, varI, in.L, w, h, r, epsL, base.L);
    guided_apply(in.L, meanI, varI, in.A, w, h, r, epsC, base.A);
    guided_apply(in.L, meanI, varI, in.B, w, h, r, epsC, base.B);

    parallel_range(static_cast<int>(in.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            detail.L[k] = in.L[k] - base.L[k];
            detail.A[k] = in.A[k] - base.A[k];
            detail.B[k] = in.B[k] - base.B[k];
        }
    });
}

// Guided upsampling: solve a,b at low resolution, upsample the coefficients,
// apply them to the high-resolution guide. The output therefore carries the
// native detail of the guide inside the stylised base — without the ringing a
// bilinear stretch produces.
void guided_upsample(const std::vector<float> &lowP, int lw, int lh,
                     const std::vector<float> &lowI,
                     const std::vector<float> &highI, int hw, int hh, int r,
                     double eps, std::vector<float> &out) {
    const size_t ln = static_cast<size_t>(lw) * lh;
    if (ln == 0 || hw <= 0 || hh <= 0) {
        out.assign(static_cast<size_t>(std::max(0, hw)) * std::max(0, hh), 0.0f);
        return;
    }
    std::vector<float> meanI, varI;
    guide_variance(lowI, lw, lh, r, meanI, varI);
    std::vector<float> a, b;
    guided_coeffs(lowI, meanI, varI, lowP, lw, lh, r, eps, a, b);
    std::vector<float> aUp, bUp;
    resize_bilinear_plane(a, lw, lh, aUp, hw, hh);
    resize_bilinear_plane(b, lw, lh, bUp, hw, hh);
    out.assign(static_cast<size_t>(hw) * hh, 0.0f);
    parallel_range(static_cast<int>(out.size()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            out[k] = aUp[k] * highI[k] + bUp[k];
        }
    });
}

} // namespace
namespace {

// ------------------------------------------------------------------ edges ---

struct Edges {
    int w = 0, h = 0;
    std::vector<float> mag;
    std::vector<float> gx, gy;
    std::vector<unsigned char> thin;
};

// Sobel magnitude, then non-maximum suppression along the gradient direction.
Edges sobel_nms(const std::vector<float> &L, int w, int h) {
    Edges e;
    e.w = w;
    e.h = h;
    const size_t n = static_cast<size_t>(w) * h;
    e.mag.assign(n, 0.0f);
    e.gx.assign(n, 0.0f);
    e.gy.assign(n, 0.0f);
    e.thin.assign(n, 0);
    if (w < 3 || h < 3) return e;

    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            if (y < 1 || y >= h - 1) continue;
            for (int x = 1; x < w - 1; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                const float a = L[i - w - 1], b = L[i - w], c = L[i - w + 1];
                const float d = L[i - 1], f = L[i + 1];
                const float g = L[i + w - 1], hh = L[i + w], k = L[i + w + 1];
                const float sx = (c + 2 * f + k) - (a + 2 * d + g);
                const float sy = (g + 2 * hh + k) - (a + 2 * b + c);
                e.gx[i] = sx;
                e.gy[i] = sy;
                e.mag[i] = std::sqrt(sx * sx + sy * sy);
            }
        }
    });

    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            if (y < 1 || y >= h - 1) continue;
            for (int x = 1; x < w - 1; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                const float m = e.mag[i];
                if (m <= 0.0f) continue;
                const float ax = std::fabs(e.gx[i]);
                const float ay = std::fabs(e.gy[i]);
                float m1, m2;
                if (ax > ay * 1.4f) {
                    m1 = e.mag[i - 1];
                    m2 = e.mag[i + 1];
                } else if (ay > ax * 1.4f) {
                    m1 = e.mag[i - w];
                    m2 = e.mag[i + w];
                } else {
                    const float s = e.gx[i] * e.gy[i];
                    m1 = e.mag[s > 0 ? i - w - 1 : i - w + 1];
                    m2 = e.mag[s > 0 ? i + w + 1 : i + w - 1];
                }
                if (m >= m1 && m >= m2) e.thin[i] = 1;
            }
        }
    });
    return e;
}

float edge_threshold(const Edges &e, float k) {
    double sum = 0.0, sum2 = 0.0;
    const size_t n = e.mag.size();
    if (!n) return 0.0f;
    for (size_t i = 0; i < n; ++i) {
        sum += e.mag[i];
        sum2 += static_cast<double>(e.mag[i]) * e.mag[i];
    }
    const double mean = sum / n;
    const double var = std::max(0.0, sum2 / n - mean * mean);
    return static_cast<float>(mean + k * std::sqrt(var));
}

// Canny with hysteresis: a weak edge survives only if it is 8-connected to a
// strong one. This is what keeps the long blanket contour while dropping the
// speckle that a single threshold leaves in foliage.
Edges canny(const std::vector<float> &L, int w, int h, float k, float low_ratio) {
    Edges e = sobel_nms(L, w, h);
    const size_t n = e.mag.size();
    if (!n) return e;
    const float hi = edge_threshold(e, k);
    const float lo = hi * low_ratio;
    std::vector<unsigned char> keep(n, 0);
    std::vector<int> stack;
    for (size_t i = 0; i < n; ++i) {
        if (e.thin[i] && e.mag[i] >= hi) {
            keep[i] = 1;
            stack.push_back(static_cast<int>(i));
        }
    }
    while (!stack.empty()) {
        const int i = stack.back();
        stack.pop_back();
        const int x = i % w, y = i / w;
        for (int dy = -1; dy <= 1; ++dy) {
            for (int dx = -1; dx <= 1; ++dx) {
                const int xx = x + dx, yy = y + dy;
                if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
                const size_t j = static_cast<size_t>(yy) * w + xx;
                if (keep[j]) continue;
                if (e.thin[j] && e.mag[j] >= lo) {
                    keep[j] = 1;
                    stack.push_back(static_cast<int>(j));
                }
            }
        }
    }
    e.thin.swap(keep);
    return e;
}

// Connected-component length filter: illustration omits specks that a
// per-pixel gradient detector reports on every leaf. Components shorter than
// min_len pixels are dropped, which is the classic Canny spur-removal step.
void prune_short_edges(Edges &e, int min_len) {
    if (min_len <= 1) return;
    const int w = e.w, h = e.h;
    std::vector<unsigned char> seen(e.thin.size(), 0);
    std::vector<int> stack, comp;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            if (!e.thin[i] || seen[i]) continue;
            comp.clear();
            stack.clear();
            stack.push_back(static_cast<int>(i));
            seen[i] = 1;
            while (!stack.empty()) {
                const int j = stack.back();
                stack.pop_back();
                comp.push_back(j);
                const int jx = j % w, jy = j / w;
                for (int dy = -1; dy <= 1; ++dy) {
                    for (int dx = -1; dx <= 1; ++dx) {
                        const int xx = jx + dx, yy = jy + dy;
                        if (xx < 0 || yy < 0 || xx >= w || yy >= h) continue;
                        const size_t k = static_cast<size_t>(yy) * w + xx;
                        if (e.thin[k] && !seen[k]) {
                            seen[k] = 1;
                            stack.push_back(static_cast<int>(k));
                        }
                    }
                }
            }
            if (static_cast<int>(comp.size()) < min_len)
                for (int j : comp) e.thin[static_cast<size_t>(j)] = 0;
        }
    }
}

// Edges at drawing scale: smooth first, require real contrast, drop short
// components. Texture-level gradients stay in the photograph.
Edges structural_edges(const std::vector<float> &L, int w, int h, int smooth_r,
                       float k, float low_ratio, int min_len) {
    std::vector<float> s = L;
    box_blur_plane(s, w, h, smooth_r);
    Edges e = canny(s, w, h, k, low_ratio);
    prune_short_edges(e, min_len);
    return e;
}

// ---------------------------------------------------------------- textures ---

inline float hash01(uint32_t x) {
    x ^= x >> 16;
    x *= 0x7feb352dU;
    x ^= x >> 15;
    x *= 0x846ca68bU;
    x ^= x >> 16;
    return static_cast<float>(x & 0xFFFFFF) / 16777216.0f;
}

float value_noise(float x, float y, uint32_t seed) {
    const int xi = static_cast<int>(std::floor(x)), yi = static_cast<int>(std::floor(y));
    const float fx = x - xi, fy = y - yi;
    const float u = fx * fx * (3 - 2 * fx), v = fy * fy * (3 - 2 * fy);
    auto h = [&](int a, int b) {
        return hash01(static_cast<uint32_t>(a * 73856093) ^
                      static_cast<uint32_t>(b * 19349663) ^ seed);
    };
    const float a = h(xi, yi), b = h(xi + 1, yi);
    const float c = h(xi, yi + 1), d = h(xi + 1, yi + 1);
    return mixf(mixf(a, b, u), mixf(c, d, u), v);
}

// -------------------------------------------------------------- palettes ----

struct Palette {
    int k = 0;
    std::vector<float> L, A, B;
    std::vector<int> weight;
};

Palette kmeans_palette(const LabImg &lab, int k, int iterations) {
    Palette pal;
    const int n = static_cast<int>(lab.n());
    if (n <= 0 || k <= 0) return pal;
    k = std::min(k, n);

    std::vector<int> sample;
    const int stride = std::max(1, n / 24000);
    sample.reserve(static_cast<size_t>(n / stride + 1));
    for (int i = 0; i < n; i += stride) sample.push_back(i);
    std::sort(sample.begin(), sample.end(),
              [&](int a, int b) { return lab.L[static_cast<size_t>(a)] < lab.L[static_cast<size_t>(b)]; });

    pal.L.resize(static_cast<size_t>(k));
    pal.A.resize(static_cast<size_t>(k));
    pal.B.resize(static_cast<size_t>(k));
    for (int i = 0; i < k; ++i) {
        const size_t idx = sample[(sample.size() * (2 * static_cast<size_t>(i) + 1)) /
                                  (2 * static_cast<size_t>(k))];
        pal.L[static_cast<size_t>(i)] = lab.L[idx];
        pal.A[static_cast<size_t>(i)] = lab.A[idx];
        pal.B[static_cast<size_t>(i)] = lab.B[idx];
    }

    std::vector<double> sL(static_cast<size_t>(k)), sA(static_cast<size_t>(k)),
        sB(static_cast<size_t>(k));
    std::vector<int> cnt(static_cast<size_t>(k), 0);
    for (int it = 0; it < iterations; ++it) {
        std::fill(sL.begin(), sL.end(), 0.0);
        std::fill(sA.begin(), sA.end(), 0.0);
        std::fill(sB.begin(), sB.end(), 0.0);
        std::fill(cnt.begin(), cnt.end(), 0);
        for (size_t si = 0; si < sample.size(); ++si) {
            const size_t i = static_cast<size_t>(sample[si]);
            int bestk = 0;
            float bestd = 1e30f;
            for (int c = 0; c < k; ++c) {
                const size_t ci = static_cast<size_t>(c);
                const float dL = lab.L[i] - pal.L[ci];
                const float dA = lab.A[i] - pal.A[ci];
                const float dB = lab.B[i] - pal.B[ci];
                const float d = dL * dL + dA * dA + dB * dB;
                if (d < bestd) {
                    bestd = d;
                    bestk = c;
                }
            }
            sL[static_cast<size_t>(bestk)] += lab.L[i];
            sA[static_cast<size_t>(bestk)] += lab.A[i];
            sB[static_cast<size_t>(bestk)] += lab.B[i];
            cnt[static_cast<size_t>(bestk)]++;
        }
        for (int c = 0; c < k; ++c) {
            const int m = cnt[static_cast<size_t>(c)];
            if (m == 0) continue;
            const double inv = 1.0 / m;
            pal.L[static_cast<size_t>(c)] = static_cast<float>(sL[static_cast<size_t>(c)] * inv);
            pal.A[static_cast<size_t>(c)] = static_cast<float>(sA[static_cast<size_t>(c)] * inv);
            pal.B[static_cast<size_t>(c)] = static_cast<float>(sB[static_cast<size_t>(c)] * inv);
        }
    }
    pal.k = k;
    pal.weight = cnt;
    return pal;
}

int nearest_palette(const Palette &pal, float L, float A, float B) {
    int best = 0;
    float bd = 1e30f;
    for (int c = 0; c < pal.k; ++c) {
        const size_t ci = static_cast<size_t>(c);
        const float dL = L - pal.L[ci];
        const float dA = A - pal.A[ci];
        const float dB = B - pal.B[ci];
        const float d = dL * dL + dA * dA + dB * dB;
        if (d < bd) {
            bd = d;
            best = c;
        }
    }
    return best;
}

std::vector<int> quantize_labels(const LabImg &lab, const Palette &pal) {
    std::vector<int> lbl(lab.n(), 0);
    parallel_range(static_cast<int>(lab.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            lbl[k] = nearest_palette(pal, lab.L[k], lab.A[k], lab.B[k]);
        }
    });
    return lbl;
}

// 3x3 majority vote on labels. Removes isolated quantisation speckle while
// keeping the region boundaries the palette assignment found.
void mode_filter_labels(std::vector<int> &lbl, int w, int h, int passes) {
    if (lbl.empty()) return;
    std::vector<int> tmp(lbl.size(), 0);
    for (int p = 0; p < passes; ++p) {
        parallel_range(h, [&](int y0, int y1) {
            std::vector<int> count(64, 0);
            for (int y = y0; y < y1; ++y) {
                for (int x = 0; x < w; ++x) {
                    std::fill(count.begin(), count.end(), 0);
                    int best = lbl[static_cast<size_t>(y) * w + x];
                    int bestc = 0;
                    for (int dy = -1; dy <= 1; ++dy) {
                        const int yy = y + dy;
                        if (yy < 0 || yy >= h) continue;
                        for (int dx = -1; dx <= 1; ++dx) {
                            const int xx = x + dx;
                            if (xx < 0 || xx >= w) continue;
                            const int l = lbl[static_cast<size_t>(yy) * w + xx];
                            if (l < 0 || l >= 64) continue;
                            if (++count[static_cast<size_t>(l)] > bestc) {
                                bestc = count[static_cast<size_t>(l)];
                                best = l;
                            }
                        }
                    }
                    tmp[static_cast<size_t>(y) * w + x] = best;
                }
            }
        });
        lbl.swap(tmp);
    }
}

void apply_palette(LabImg &lab, const Palette &pal, const std::vector<int> &lbl) {
    parallel_range(static_cast<int>(lab.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            const int c = lbl[k];
            if (c < 0 || c >= pal.k) continue;
            const size_t ci = static_cast<size_t>(c);
            lab.L[k] = pal.L[ci];
            lab.A[k] = pal.A[ci];
            lab.B[k] = pal.B[ci];
        }
    });
}

} // namespace
namespace {

// ------------------------------------------------------------------- flow ---
//
// Structure tensor of the luminance:
//   J = [[Gxx, Gxy], [Gxy, Gyy]] with Gaussian-windowed gradient products.
// Its major eigenvector points across the edge; the tangent is perpendicular.
// Anisotropy A = (l1 - l2)/(l1 + l2) says how reliable that direction is.

struct Flow {
    int w = 0, h = 0;
    std::vector<float> tx, ty, aniso;
};

Flow structure_flow(const std::vector<float> &L, int w, int h, int r) {
    Flow f;
    f.w = w;
    f.h = h;
    const size_t n = static_cast<size_t>(w) * h;
    std::vector<float> gx(n, 0.0f), gy(n, 0.0f);
    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            if (y < 1 || y >= h - 1) continue;
            for (int x = 1; x < w - 1; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                gx[i] = 0.5f * (L[i + 1] - L[i - 1]);
                gy[i] = 0.5f * (L[i + w] - L[i - w]);
            }
        }
    });
    std::vector<float> jxx(n), jyy(n), jxy(n);
    parallel_range(static_cast<int>(n), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            jxx[k] = gx[k] * gx[k];
            jyy[k] = gy[k] * gy[k];
            jxy[k] = gx[k] * gy[k];
        }
    });
    box_blur_plane(jxx, w, h, r);
    box_blur_plane(jyy, w, h, r);
    box_blur_plane(jxy, w, h, r);
    f.tx.assign(n, 0.0f);
    f.ty.assign(n, 0.0f);
    f.aniso.assign(n, 0.0f);
    parallel_range(static_cast<int>(n), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            const float a = jxx[k], c = jyy[k], b = jxy[k];
            const float theta = 0.5f * std::atan2(2.0f * b, a - c);
            f.tx[k] = -std::sin(theta);
            f.ty[k] = std::cos(theta);
            const float tr = a + c;
            const float disc = std::sqrt(std::max(0.0f, (a - c) * (a - c) + 4.0f * b * b));
            f.aniso[k] = tr > 1e-6f ? disc / tr : 0.0f;
        }
    });
    return f;
}

// Discrete line-integral convolution along the tangent field. The integration
// length follows the anisotropy, so foliage (isotropic) is not streaked while
// the blanket stripes keep a coherent direction.
void flow_smear(std::vector<float> &p, const Flow &f, int steps, float reach) {
    if (steps <= 0) return;
    const int w = f.w, h = f.h;
    std::vector<float> out(p.size(), 0.0f);
    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            for (int x = 0; x < w; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                const float tx = f.tx[i], ty = f.ty[i];
                const float len = reach * (0.30f + 0.70f * f.aniso[i]);
                float acc = p[i];
                float wsum = 1.0f;
                for (int k = 1; k <= steps; ++k) {
                    const float t = static_cast<float>(k) / steps;
                    const float wgt = std::exp(-2.2f * t * t);
                    acc += wgt * sample_bilinear_plane(p, w, h, x + tx * len * t,
                                                       y + ty * len * t);
                    acc += wgt * sample_bilinear_plane(p, w, h, x - tx * len * t,
                                                       y - ty * len * t);
                    wsum += 2.0f * wgt;
                }
                out[i] = acc / wsum;
            }
        }
    });
    p.swap(out);
}

// -------------------------------------------------------------------- ink ---
//
// Coverage is accumulated with max(), then composited once. Multiplying
// luminance per stamped pixel (the old behaviour) darkened overlaps many times
// over and produced clumped smears along every line.

void ink_pass(LabImg &lab, const Edges &e, float width, float darkness, float inkL,
              float chroma_keep) {
    const int w = lab.w, h = lab.h;
    if (w <= 0 || h <= 0) return;
    std::vector<float> cov(static_cast<size_t>(w) * h, 0.0f);
    const int R = static_cast<int>(std::ceil(width)) + 1;
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            const size_t i = static_cast<size_t>(y) * w + x;
            if (!e.thin[i]) continue;
            for (int dy = -R; dy <= R; ++dy) {
                const int yy = y + dy;
                if (yy < 0 || yy >= h) continue;
                for (int dx = -R; dx <= R; ++dx) {
                    const int xx = x + dx;
                    if (xx < 0 || xx >= w) continue;
                    const float d = std::sqrt(static_cast<float>(dx * dx + dy * dy));
                    const float c = clampf(width - d + 0.5f, 0.0f, 1.0f);
                    if (c <= 0.0f) continue;
                    float &dst = cov[static_cast<size_t>(yy) * w + xx];
                    if (c > dst) dst = c;
                }
            }
        }
    }
    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            for (int x = 0; x < w; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                const float c = cov[i] * darkness;
                if (c <= 0.0f) continue;
                lab.L[i] = mixf(lab.L[i], inkL, c);
                const float k = 1.0f - c * (1.0f - chroma_keep);
                lab.A[i] *= k;
                lab.B[i] *= k;
            }
        }
    });
}

// ---------------------------------------------------------------- halftone ---
//
// Amplitude-modulated clustered-dot screen at 45 degrees: dot area carries
// tone, and the edge of each dot is analytically anti-aliased. Not a Bayer
// threshold matrix, which is what produced the 2 px checkerboard.

// `detail` is a normalised 0..1 structure map. Where it is high the screen is
// suppressed and the continuous tone shows through, so plaid, hatching and
// outlines are not eaten by the dot grid. Tone belongs in the flats.
void halftone(LabImg &lab, float cell, float amount, const std::vector<float> &tone) {
    const int w = lab.w, h = lab.h;
    if (w <= 0 || h <= 0) return;
    const float cs = std::cos(0.7853981634f);
    const float sn = std::sin(0.7853981634f);
    const float inv = 1.0f / std::max(1.0f, cell);
    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            for (int x = 0; x < w; ++x) {
                const size_t i = static_cast<size_t>(y) * w + x;
                // Tone comes from the smooth base, never from the detail band:
                // screening texture is what turns a screen into noise.
                const float Lt = tone.empty() ? lab.L[i] : tone[i];
                float dark = (100.0f - Lt) / 100.0f;
                // No screen in the highlights: printed tone lives in the mids.
                if (dark <= 0.02f || Lt > 82.0f) continue;
                dark = std::min(1.0f, dark * amount);
                const float u = (x * cs + y * sn) * inv;
                const float v = (-x * sn + y * cs) * inv;
                const float du = u - std::floor(u) - 0.5f;
                const float dv = v - std::floor(v) - 0.5f;
                const float d = std::sqrt(du * du + dv * dv);
                // Dot area must equal tone. A dot of radius 0.5 cell covers
                // pi/4 = 0.785 of the cell, so radius is scaled by 1/0.785.
                const float r = 0.5f * std::sqrt(clampf(dark / 0.785f, 0.0f, 1.0f));
                const float cov = clampf((r - d) * cell + 0.5f, 0.0f, 1.0f);
                lab.L[i] = mixf(lab.L[i], mixf(96.0f, 7.0f, cov), 0.94f);
                const float k = 1.0f - 0.65f * cov;
                lab.A[i] *= k;
                lab.B[i] *= k;
            }
        }
    });
}

// ---------------------------------------------------------------- statistics -

struct Stats {
    double meanL, meanA, meanB, stdL, stdA, stdB;
};

Stats lab_stats(const LabImg &lab) {
    Stats s{0, 0, 0, 0, 0, 0};
    const size_t n = lab.n();
    if (!n) return s;
    for (size_t i = 0; i < n; ++i) {
        s.meanL += lab.L[i];
        s.meanA += lab.A[i];
        s.meanB += lab.B[i];
    }
    const double inv = 1.0 / n;
    s.meanL *= inv;
    s.meanA *= inv;
    s.meanB *= inv;
    double vL = 0, vA = 0, vB = 0;
    for (size_t i = 0; i < n; ++i) {
        const double dL = lab.L[i] - s.meanL, dA = lab.A[i] - s.meanA, dB = lab.B[i] - s.meanB;
        vL += dL * dL;
        vA += dA * dA;
        vB += dB * dB;
    }
    s.stdL = std::sqrt(vL * inv);
    s.stdA = std::sqrt(vA * inv);
    s.stdB = std::sqrt(vB * inv);
    return s;
}

// ---------------------------------------------------------------- metrics ----

double psnr(const Img &a, const Img &b) {
    const int n = std::min(a.n(), b.n());
    if (n <= 0) return 0.0;
    double se = 0.0;
    for (int i = 0; i < n; ++i) {
        const float *pa = a.px(i);
        const float *pb = b.px(i);
        for (int c = 0; c < 3; ++c) {
            const double d = linear_to_srgb(pa[c]) - linear_to_srgb(pb[c]);
            se += d * d;
        }
    }
    if (se <= 1e-12) return 99.0;
    return 10.0 * std::log10(1.0 / (se / (n * 3.0)));
}

// SSIM on luminance in [0,1] (L/100), 8x8 non-overlapping windows.
double ssim_l(const std::vector<float> &a, const std::vector<float> &b, int w, int h) {
    const int win = 8;
    const double C1 = 0.01 * 0.01, C2 = 0.03 * 0.03;
    double total = 0.0;
    int count = 0;
    for (int y = 0; y + win <= h; y += win) {
        for (int x = 0; x + win <= w; x += win) {
            double ma = 0, mb = 0;
            for (int yy = 0; yy < win; ++yy)
                for (int xx = 0; xx < win; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + (x + xx);
                    ma += a[i] * 0.01;
                    mb += b[i] * 0.01;
                }
            const double n = win * win;
            ma /= n;
            mb /= n;
            double va = 0, vb = 0, cov = 0;
            for (int yy = 0; yy < win; ++yy)
                for (int xx = 0; xx < win; ++xx) {
                    const size_t i = static_cast<size_t>(y + yy) * w + (x + xx);
                    const double da = a[i] * 0.01 - ma;
                    const double db = b[i] * 0.01 - mb;
                    va += da * da;
                    vb += db * db;
                    cov += da * db;
                }
            va /= n;
            vb /= n;
            cov /= n;
            const double num = (2 * ma * mb + C1) * (2 * cov + C2);
            const double den = (ma * ma + mb * mb + C1) * (va + vb + C2);
            total += den > 0 ? num / den : 0.0;
            count++;
        }
    }
    return count ? total / count : 0.0;
}

double edge_iou(const Edges &a, const Edges &b, float ta, float tb) {
    size_t inter = 0, uni = 0;
    const size_t n = std::min(a.mag.size(), b.mag.size());
    for (size_t i = 0; i < n; ++i) {
        const bool ea = a.thin[i] && a.mag[i] >= ta;
        const bool eb = b.thin[i] && b.mag[i] >= tb;
        if (ea && eb) inter++;
        if (ea || eb) uni++;
    }
    return uni ? static_cast<double>(inter) / uni : 0.0;
}

double palette_delta_e(const Palette &a, const Palette &b) {
    if (!a.k || !b.k) return 0.0;
    double sum = 0.0;
    int n = 0;
    for (int i = 0; i < a.k; ++i) {
        double best = 1e30;
        for (int j = 0; j < b.k; ++j) {
            const double dL = a.L[static_cast<size_t>(i)] - b.L[static_cast<size_t>(j)];
            const double dA = a.A[static_cast<size_t>(i)] - b.A[static_cast<size_t>(j)];
            const double dB = a.B[static_cast<size_t>(i)] - b.B[static_cast<size_t>(j)];
            best = std::min(best, std::sqrt(dL * dL + dA * dA + dB * dB));
        }
        sum += best;
        n++;
    }
    return n ? sum / n : 0.0;
}

} // namespace
// ============================================================ public ABI ===

extern "C" const char *origin_version(void) {
    return "ORIGIN core 3.1.0 (deterministic)";
}
extern "C" int origin_abi(void) { return ORIGIN_ABI; }
extern "C" const char *origin_last_error(void) { return g_error.c_str(); }

extern "C" void origin_set_error(const char *msg) { set_error(msg ? std::string(msg) : std::string()); }

extern "C" int origin_styles(const char **names, int max) {
    static const char *kStyles[] = {"photoreal", "painterly", "flat",  "watercolor",
                                    "lineart",   "pixel",     "manga", "stylecopy"};
    const int total = 8;
    if (!names) return total;
    for (int i = 0; i < std::min(total, max); ++i) names[i] = kStyles[i];
    return std::min(total, max);
}

extern "C" int origin_decode(const uint8_t *bytes, size_t len, origin_image *out) {
    if (!bytes || !out) {
        set_error("null argument");
        return 0;
    }
    std::memset(out, 0, sizeof(*out));
    int w = 0, h = 0, ch = 0;
    stbi_uc *pixels = stbi_load_from_memory(bytes, static_cast<int>(len), &w, &h, &ch, 3);
    if (!pixels) {
        set_error(std::string("decode failed: ") +
                  (stbi_failure_reason() ? stbi_failure_reason() : "?"));
        return 0;
    }
    out->data = static_cast<unsigned char *>(std::malloc(static_cast<size_t>(w) * h * 3));
    if (!out->data) {
        stbi_image_free(pixels);
        set_error("allocation failed");
        return 0;
    }
    std::memcpy(out->data, pixels, static_cast<size_t>(w) * h * 3);
    out->width = w;
    out->height = h;
    out->channels = 3;
    stbi_image_free(pixels);
    return 1;
}

extern "C" int origin_encode_png(const origin_image *img, uint8_t **out, size_t *out_len) {
    if (!img || !img->data || !out || !out_len) {
        set_error("null argument");
        return 0;
    }
    int len = 0;
    unsigned char *png = stbi_write_png_to_mem(img->data, img->width * img->channels,
                                               img->width, img->height, img->channels, &len);
    if (!png || len <= 0) {
        set_error("png encode failed");
        return 0;
    }
    *out = png;
    *out_len = static_cast<size_t>(len);
    return 1;
}

extern "C" void origin_free(origin_image *img) {
    if (!img) return;
    if (img->data) std::free(img->data);
    img->data = nullptr;
    img->width = img->height = img->channels = 0;
}

extern "C" void origin_free_buffer(uint8_t *p) { std::free(p); }

// ============================================================== pipeline ===

namespace {

Img from_rgb8(const origin_image *img) {
    Img out;
    out.alloc(img->width, img->height);
    parallel_range(out.n(), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            float *d = out.px(i);
            const unsigned char *s = img->data + static_cast<size_t>(i) * 3;
            d[0] = srgb_to_linear(s[0] / 255.0f);
            d[1] = srgb_to_linear(s[1] / 255.0f);
            d[2] = srgb_to_linear(s[2] / 255.0f);
        }
    });
    return out;
}

origin_image to_rgb8(const Img &img) {
    origin_image out;
    out.width = img.w;
    out.height = img.h;
    out.channels = 3;
    out.data = static_cast<unsigned char *>(std::malloc(static_cast<size_t>(img.n()) * 3));
    if (!out.data) {
        out.width = out.height = 0;
        return out;
    }
    parallel_range(img.n(), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const float *s = img.px(i);
            unsigned char *d = out.data + static_cast<size_t>(i) * 3;
            for (int c = 0; c < 3; ++c)
                d[c] = static_cast<unsigned char>(std::lround(linear_to_srgb(s[c]) * 255.0f));
        }
    });
    return out;
}

enum class Recon { Guided, Bilinear, Nearest };

struct PostOpts {
    float grain = 0.0f;
    uint32_t grainSeed = 0x51ed2701u;
    bool ink = false;
    float inkWidth = 1.2f;
    float inkDark = 0.9f;
    float inkL = 8.0f;
    float inkChroma = 0.2f;
    float inkK = 1.05f;
    int inkSmooth = 2;
    float inkMinFrac = 0.04f; // minimum component length as a fraction of the long edge
    bool screen = false;
    float cell = 4.4f;
    float screenAmount = 0.9f;
    bool wetEdge = false;
    float wet = 5.0f;
    Recon recon = Recon::Guided;
    double epsL = 6.0;
    double epsC = 10.0;
};

LabImg recombine(const LabImg &base, const LabImg &detail, float kL, float kC) {
    LabImg out;
    out.alloc(base.w, base.h);
    parallel_range(static_cast<int>(base.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            out.L[k] = clampf(base.L[k] + kL * detail.L[k], 0.0f, 100.0f);
            out.A[k] = clampf(base.A[k] + kC * detail.A[k], -128.0f, 127.0f);
            out.B[k] = clampf(base.B[k] + kC * detail.B[k], -128.0f, 127.0f);
        }
    });
    return out;
}

LabImg blank_paper(int w, int h) {
    LabImg out;
    out.alloc(w, h);
    parallel_range(static_cast<int>(out.n()),
                   [&](int i0, int i1) {
                       for (int i = i0; i < i1; ++i) out.L[static_cast<size_t>(i)] = 97.0f;
                   });
    return out;
}

LabImg reconstruct_native(const LabImg &low, const LabImg &guide, Recon mode,
                          double epsL, double epsC) {
    if (low.w == guide.w && low.h == guide.h) return low;
    LabImg out;
    out.alloc(guide.w, guide.h);
    if (mode == Recon::Nearest) {
        parallel_range(guide.h, [&](int y0, int y1) {
            for (int y = y0; y < y1; ++y) {
                const int sy = std::min(low.h - 1, y * low.h / guide.h);
                for (int x = 0; x < guide.w; ++x) {
                    const int sx = std::min(low.w - 1, x * low.w / guide.w);
                    const size_t si = static_cast<size_t>(sy) * low.w + sx;
                    const size_t di = static_cast<size_t>(y) * guide.w + x;
                    out.L[di] = low.L[si];
                    out.A[di] = low.A[si];
                    out.B[di] = low.B[si];
                }
            }
        });
    } else if (mode == Recon::Bilinear) {
        resize_bilinear_plane(low.L, low.w, low.h, out.L, guide.w, guide.h);
        resize_bilinear_plane(low.A, low.w, low.h, out.A, guide.w, guide.h);
        resize_bilinear_plane(low.B, low.w, low.h, out.B, guide.w, guide.h);
    } else {
        guided_upsample(low.L, low.w, low.h, low.L, guide.L, guide.w, guide.h, 8, epsL, out.L);
        guided_upsample(low.A, low.w, low.h, low.L, guide.L, guide.w, guide.h, 8, epsC, out.A);
        guided_upsample(low.B, low.w, low.h, low.L, guide.L, guide.w, guide.h, 8, epsC, out.B);
    }
    return out;
}

// --------------------------------------------------------------- styles ----

LabImg style_photoreal(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    (void)paletteUsed;
    LabImg base, detail;
    guided_split(src, 3, 5.0, 9.0, base, detail);
    LabImg out = recombine(base, detail, 1.10f, 1.06f);
    post.recon = Recon::Guided;
    post.epsL = 4.0;
    post.epsC = 8.0;
    post.grain = 0.006f * s;
    return out;
}

LabImg style_painterly(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    (void)paletteUsed;
    LabImg base, detail;
    guided_split(src, 5, 18.0, 26.0, base, detail);
    Flow f = structure_flow(src.L, src.w, src.h, 2);
    flow_smear(base.L, f, 8, 4.0f + 7.0f * s);
    flow_smear(base.A, f, 6, 3.0f + 5.0f * s);
    flow_smear(base.B, f, 6, 3.0f + 5.0f * s);
    LabImg out = recombine(base, detail, 0.62f + 0.33f * s, 0.62f);
    // Paint reads as directional marks: smear along the tangent field, then put
    // part of the residual back so the strokes sit on real structure.
    flow_smear(out.L, f, 5, 2.6f);
    flow_smear(out.A, f, 3, 2.0f);
    flow_smear(out.B, f, 3, 2.0f);
    // Put a little of the residual back, but not enough to rebuild the edge
    // overshoot the smear just removed (that would be an unsharp mask).
    parallel_range(static_cast<int>(out.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            out.L[k] = clampf(out.L[k] + 0.14f * detail.L[k], 0.0f, 100.0f);
            out.A[k] += 0.18f * detail.A[k];
            out.B[k] += 0.18f * detail.B[k];
        }
    });
    // No palette step here: quantising a smooth gradient is banding, and
    // banding is not paint. The strokes come from the flow field instead.
    post.recon = Recon::Guided;
    post.epsL = 8.0;
    post.epsC = 14.0;
    post.grain = 0.003f + 0.003f * s;
    post.grainSeed = 0x51ed2701u;
    return out;
}

LabImg style_flat(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    LabImg base, detail;
    guided_split(src, 6, 42.0, 40.0, base, detail);
    const int k = 12 + static_cast<int>(std::lround(8.0f * (1.0f - s)));
    Palette pal = kmeans_palette(base, k, 8);
    std::vector<int> lbl = quantize_labels(base, pal);
    mode_filter_labels(lbl, src.w, src.h, 2);
    apply_palette(base, pal, lbl);
    paletteUsed = pal.k;
    LabImg out = recombine(base, detail, 0.045f, 0.10f);
    post.ink = true;
    post.inkWidth = 0.95f + 0.20f * s;
    post.inkDark = 0.80f;
    post.inkL = 9.0f;
    post.inkChroma = 0.30f;
    post.inkK = 1.45f;
    post.inkSmooth = 2;
    post.inkMinFrac = 0.055f;
    post.recon = Recon::Bilinear;
    return out;
}

LabImg style_manga(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    (void)paletteUsed;
    // Continuous tone, not a palette: the screen itself reproduces tone, so
    // quantising first would flatten the background to a single dot density.
    LabImg base, detail;
    guided_split(src, 6, 60.0, 70.0, base, detail);
    LabImg out = recombine(base, detail, 0.03f, 0.06f);
    // Tone separation before screening: highlights become bare paper, mids take
    // the dot screen, shadows go to ink. Without this the whole frame screens
    // at one density and reads as grey noise.
    parallel_range(static_cast<int>(out.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            const float t = clampf(out.L[k] / 100.0f, 0.0f, 1.0f);
            const float u = clampf((t - 0.15f) / 0.70f, 0.0f, 1.0f);
            out.L[k] = 100.0f * (u * u * (3.0f - 2.0f * u));
        }
    });
    parallel_range(static_cast<int>(out.n()), [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            out.A[static_cast<size_t>(i)] *= 0.16f;
            out.B[static_cast<size_t>(i)] *= 0.16f;
        }
    });
    post.ink = true;
    post.inkWidth = 1.05f + 0.25f * s;
    post.inkDark = 0.92f;
    post.inkL = 6.0f;
    post.inkChroma = 0.06f;
    post.inkK = 1.60f;
    post.inkSmooth = 3;
    post.inkMinFrac = 0.07f;
    post.screen = true;
    post.cell = 7.5f + 2.0f * (1.0f - s);
    post.screenAmount = 0.72f;
    post.recon = Recon::Bilinear;
    return out;
}

} // namespace
namespace {

// Jacobi eigendecomposition of a symmetric 3x3 matrix (cyclic sweeps).
void jacobi3(double a[3][3], double eval[3]) {
    for (int sweep = 0; sweep < 24; ++sweep) {
        double off = 0.0;
        for (int p = 0; p < 3; ++p)
            for (int q = p + 1; q < 3; ++q) off += a[p][q] * a[p][q];
        if (off < 1e-18) break;
        for (int p = 0; p < 3; ++p) {
            for (int q = p + 1; q < 3; ++q) {
                if (std::fabs(a[p][q]) < 1e-18) continue;
                const double theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                const double t = (theta >= 0 ? 1.0 : -1.0) /
                                 (std::fabs(theta) + std::sqrt(theta * theta + 1.0));
                const double c = 1.0 / std::sqrt(t * t + 1.0);
                const double s = t * c;
                for (int k = 0; k < 3; ++k) {
                    const double akp = a[k][p], akq = a[k][q];
                    a[k][p] = c * akp - s * akq;
                    a[k][q] = s * akp + c * akq;
                }
                for (int k = 0; k < 3; ++k) {
                    const double apk = a[p][k], aqk = a[q][k];
                    a[p][k] = c * apk - s * aqk;
                    a[q][k] = s * apk + c * aqk;
                }
            }
        }
    }
    for (int i = 0; i < 3; ++i) eval[i] = a[i][i];
    std::sort(eval, eval + 3, [](double x, double y) { return x > y; });
}

void lab_covariance_eigen(const LabImg &lab, double eval[3]) {
    double mL = 0, mA = 0, mB = 0;
    const size_t n = lab.n();
    if (!n) {
        eval[0] = eval[1] = eval[2] = 0.0;
        return;
    }
    for (size_t i = 0; i < n; ++i) {
        mL += lab.L[i];
        mA += lab.A[i];
        mB += lab.B[i];
    }
    const double inv = 1.0 / n;
    mL *= inv;
    mA *= inv;
    mB *= inv;
    double c[3][3] = {{0, 0, 0}, {0, 0, 0}, {0, 0, 0}};
    for (size_t i = 0; i < n; ++i) {
        const double dL = lab.L[i] - mL, dA = lab.A[i] - mA, dB = lab.B[i] - mB;
        c[0][0] += dL * dL;
        c[0][1] += dL * dA;
        c[0][2] += dL * dB;
        c[1][1] += dA * dA;
        c[1][2] += dA * dB;
        c[2][2] += dB * dB;
    }
    for (int i = 0; i < 3; ++i)
        for (int j = 0; j < 3; ++j) c[i][j] *= inv;
    c[1][0] = c[0][1];
    c[2][0] = c[0][2];
    c[2][1] = c[1][2];
    jacobi3(c, eval);
}

LabImg style_watercolor(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    (void)paletteUsed;
    LabImg base, detail;
    guided_split(src, 8, 55.0, 45.0, base, detail);
    box_blur_plane(base.L, src.w, src.h, 1);
    parallel_range(src.h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            for (int x = 0; x < src.w; ++x) {
                const size_t i = static_cast<size_t>(y) * src.w + x;
                const float g = value_noise(x * 0.02f, y * 0.02f, 0x7f4a7c15u);
                base.A[i] *= (0.88f + 0.24f * g);
                base.B[i] *= (0.88f + 0.24f * g);
            }
        }
    });
    LabImg out = recombine(base, detail, 0.24f, 0.32f);
    post.wetEdge = true;
    // A wash edge is a soft accumulation, not a contour: keep the darkening
    // low and let the blur radius do the work.
    post.wet = 1.8f + 1.8f * s;
    post.grain = 0.005f + 0.004f * s;
    post.grainSeed = 0x2ad1c0deu;
    post.recon = Recon::Guided;
    post.epsL = 12.0;
    post.epsC = 18.0;
    return out;
}

LabImg style_lineart(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    (void)paletteUsed;
    LabImg out = blank_paper(src.w, src.h);
    post.ink = true;
    post.inkWidth = 0.75f + 0.20f * s;
    post.inkDark = 0.97f;
    post.inkL = 6.0f;
    post.inkChroma = 0.0f;
    post.inkK = 1.20f;
    post.inkSmooth = 2;
    post.inkMinFrac = 0.035f;
    post.grain = 0.010f;
    post.grainSeed = 0x1234abcdu;
    post.recon = Recon::Bilinear;
    return out;
}

LabImg style_pixel(const LabImg &src, float s, PostOpts &post, int &paletteUsed) {
    const int w = src.w, h = src.h;
    const int block = std::max(
        2, static_cast<int>(std::lround(static_cast<float>(std::max(w, h)) / 190.0f *
                                        (1.35f - 0.65f * s))));
    Img full = from_lab(src);
    Img small = resample_area(full, std::max(1, w / block), std::max(1, h / block));
    LabImg slab = to_lab(small);
    Palette pal = kmeans_palette(slab, 20, 8);
    std::vector<int> lbl = quantize_labels(slab, pal);
    apply_palette(slab, pal, lbl);
    paletteUsed = pal.k;
    LabImg out;
    out.alloc(w, h);
    parallel_range(h, [&](int y0, int y1) {
        for (int y = y0; y < y1; ++y) {
            const int sy = std::min(slab.h - 1, y * slab.h / h);
            for (int x = 0; x < w; ++x) {
                const int sx = std::min(slab.w - 1, x * slab.w / w);
                const size_t si = static_cast<size_t>(sy) * slab.w + sx;
                const size_t di = static_cast<size_t>(y) * w + x;
                out.L[di] = slab.L[si];
                out.A[di] = slab.A[si];
                out.B[di] = slab.B[si];
            }
        }
    });
    post.recon = Recon::Nearest;
    return out;
}

// Style copy: structure from the source, chroma statistics from the reference.
// Chroma is transferred in polar form, because hue is circular: matching the
// a and b channels independently (the old implementation) rotates hue and
// injected reference colours into the wrong luminance bands.
// FNV-1a over the statistics themselves (field by field, never the struct's
// padding), so a truncated or hand-edited style file fails loudly.
static int style_stats_hash(const origin_style_stats *s) {
    unsigned int h = 2166136261u;
    auto mix = [&](const void *p, size_t n) {
        const unsigned char *b = static_cast<const unsigned char *>(p);
        for (size_t i = 0; i < n; ++i) {
            h ^= b[i];
            h *= 16777619u;
        }
    };
    mix(s->chroma_cdf, sizeof(s->chroma_cdf));
    mix(&s->mean_l, sizeof(s->mean_l));
    mix(&s->std_l, sizeof(s->std_l));
    mix(&s->mean_hue, sizeof(s->mean_hue));
    mix(&s->colourfulness, sizeof(s->colourfulness));
    mix(&s->detail_std, sizeof(s->detail_std));
    mix(&s->swatch_count, sizeof(s->swatch_count));
    mix(s->swatches, sizeof(s->swatches));
    return static_cast<int>(h & 0x7fffffffu);
}

// Std deviation of a plane's high-frequency residual (plane minus local mean).
static float plane_detail_std(const std::vector<float> &plane, int w, int h) {
    if (plane.empty()) return 0.0f;
    std::vector<float> b = plane;
    box_blur_plane(b, w, h, 3);
    const double inv = 1.0 / static_cast<double>(plane.size());
    double m = 0.0;
    for (size_t i = 0; i < plane.size(); ++i) m += static_cast<double>(plane[i] - b[i]);
    m *= inv;
    double v = 0.0;
    for (size_t i = 0; i < plane.size(); ++i) {
        const double d = static_cast<double>(plane[i] - b[i]) - m;
        v += d * d;
    }
    return static_cast<float>(std::sqrt(std::max(0.0, v * inv)));
}

static Palette palette_from_swatches(const origin_style_stats &st) {
    Palette p;
    const int k = st.swatch_count > 0 ? std::min(st.swatch_count, 16) : 0;
    if (k <= 0) return p;
    origin_image rgb{};
    rgb.width = k;
    rgb.height = 1;
    rgb.channels = 3;
    rgb.data = const_cast<unsigned char *>(st.swatches);
    const Img lin = from_rgb8(&rgb);
    if (lin.n() <= 0) return p;
    const LabImg lab = to_lab(lin);
    p.k = k;
    p.L.assign(lab.L.begin(), lab.L.end());
    p.A.assign(lab.A.begin(), lab.A.end());
    p.B.assign(lab.B.begin(), lab.B.end());
    p.weight.assign(static_cast<size_t>(k), 1);
    return p;
}

LabImg style_stylecopy(const LabImg &src, const LabImg *refLab,
                       const origin_style_stats *baked, float s, PostOpts &post,
                       int &paletteUsed) {
    (void)paletteUsed;
    LabImg base, detail;
    guided_split(src, 5, 14.0, 18.0, base, detail);
    const int n = static_cast<int>(src.n());
    std::vector<float> C(static_cast<size_t>(n)), H(static_cast<size_t>(n));
    std::vector<float> Cr(static_cast<size_t>(n)), Hr(static_cast<size_t>(n));
    parallel_range(n, [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            C[k] = std::sqrt(base.A[k] * base.A[k] + base.B[k] * base.B[k]);
            H[k] = std::atan2(base.B[k], base.A[k]);
            if (refLab) {
                Cr[k] = std::sqrt(refLab->A[k] * refLab->A[k] + refLab->B[k] * refLab->B[k]);
                Hr[k] = std::atan2(refLab->B[k], refLab->A[k]);
            }
        }
    });

    constexpr int kBins = 256;
    const float lo = 0.0f, hi = 128.0f;
    const float scale = (kBins - 1) / (hi - lo);
    auto build_cdf = [&](const std::vector<float> &v, std::vector<float> &out) {
        out.assign(kBins, 0.0f);
        for (float x : v) {
            int b = static_cast<int>((clampf(x, lo, hi) - lo) * scale);
            b = std::max(0, std::min(kBins - 1, b));
            out[static_cast<size_t>(b)] += 1.0f;
        }
        for (int i = 1; i < kBins; ++i)
            out[static_cast<size_t>(i)] += out[static_cast<size_t>(i - 1)];
        const float total = out[static_cast<size_t>(kBins - 1)];
        if (total > 0)
            for (auto &v2 : out) v2 /= total;
    };
    std::vector<float> cs, cr, inv;
    build_cdf(C, cs);
    if (baked) {
        // The baked CDF is the reference's distribution, sampled once when the
        // style was created. Identical arithmetic from here on.
        cr.assign(baked->chroma_cdf, baked->chroma_cdf + kBins);
    } else {
        build_cdf(Cr, cr);
    }
    inv.assign(kBins, lo);
    {
        int j = 0;
        for (int b = 0; b < kBins; ++b) {
            while (j < kBins - 1 && cr[static_cast<size_t>(j)] < cs[static_cast<size_t>(b)]) ++j;
            inv[static_cast<size_t>(b)] = lo + (hi - lo) * (static_cast<float>(j) / (kBins - 1));
        }
    }

    double sx = 0, sy = 0, rx = 0, ry = 0;
    for (int i = 0; i < n; ++i) {
        const size_t k = static_cast<size_t>(i);
        sx += C[k] * std::cos(H[k]);
        sy += C[k] * std::sin(H[k]);
        if (!baked) {
            rx += Cr[k] * std::cos(Hr[k]);
            ry += Cr[k] * std::sin(Hr[k]);
        }
    }
    const double refHue =
        baked ? static_cast<double>(baked->mean_hue) : std::atan2(ry, rx);
    const double rot = refHue - std::atan2(sy, sx);
    const float chromaMix = 0.85f * s;
    const float hueMix = 0.50f * s;

    const Stats ss = lab_stats(base);
    const Stats rs = refLab ? lab_stats(*refLab) : Stats{0, 0, 0, 0, 0, 0};
    const double refMeanL = baked ? static_cast<double>(baked->mean_l) : rs.meanL;
    const double refStdL = baked ? static_cast<double>(baked->std_l) : rs.stdL;
    const double k = 0.55 * s;
    const double stdScale =
        ss.stdL > 1e-4 ? (1.0 + k * (refStdL / ss.stdL - 1.0)) : 1.0;
    const double meanShift = ss.meanL + k * (refMeanL - ss.meanL);

    // Detail energy. With a reference image the reference's own high-frequency
    // luminance is added pixel-for-pixel, which is texture pasting rather than
    // a statistic. A baked style has no pixels, so the source's own detail is
    // rescaled to the reference's energy instead.
    float detailScale = 1.0f;
    if (baked) {
        const float sd = plane_detail_std(base.L, base.w, base.h);
        detailScale = sd > 1e-3f
                          ? clampf(1.0f + 0.10f * s * (baked->detail_std / sd - 1.0f),
                                   0.2f, 3.0f)
                          : 1.0f;
    }
    std::vector<float> refBase;
    if (refLab) {
        refBase = refLab->L;
        box_blur_plane(refBase, refLab->w, refLab->h, 3);
    }

    parallel_range(n, [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t q = static_cast<size_t>(i);
            int b = static_cast<int>((clampf(C[q], lo, hi) - lo) * scale);
            b = std::max(0, std::min(kBins - 1, b));
            const float cm = mixf(C[q], inv[static_cast<size_t>(b)], chromaMix);
            const float hm = H[q] + static_cast<float>(rot * hueMix);
            base.A[q] = cm * std::cos(hm);
            base.B[q] = cm * std::sin(hm);
            base.L[q] = clampf(static_cast<float>((base.L[q] - ss.meanL) * stdScale + meanShift),
                               0.0f, 100.0f);
            if (baked) {
                detail.L[q] *= detailScale;
            } else {
                detail.L[q] += 0.10f * s * (refLab->L[q] - refBase[q]);
            }
        }
    });

    LabImg out = recombine(base, detail, 1.0f, 1.0f);
    post.recon = Recon::Guided;
    post.epsL = 5.0;
    post.epsC = 10.0;
    return out;
}

LabImg render_style(const LabImg &src, const LabImg *refLab,
                    const origin_style_stats *baked, const std::string &st, float s,
                    PostOpts &post, int &paletteUsed) {
    if (st == "photoreal") return style_photoreal(src, s, post, paletteUsed);
    if (st == "painterly") return style_painterly(src, s, post, paletteUsed);
    if (st == "flat") return style_flat(src, s, post, paletteUsed);
    if (st == "manga") return style_manga(src, s, post, paletteUsed);
    if (st == "watercolor") return style_watercolor(src, s, post, paletteUsed);
    if (st == "lineart") return style_lineart(src, s, post, paletteUsed);
    if (st == "pixel") return style_pixel(src, s, post, paletteUsed);
    if (st == "stylecopy" && (refLab || baked))
        return style_stylecopy(src, refLab, baked, s, post, paletteUsed);
    set_error("unknown style: " + st);
    return LabImg();
}

} // namespace

// ============================================================== render =====

static int stylize_impl(const origin_image *src, const origin_image *ref,
                        const origin_style_stats *baked, const char *method,
                        const char *style, double strength, int max_edge,
                        int screentone_on, origin_image *out,
                        origin_metrics *metrics) {
    if (!src || !src->data || !out) {
        set_error("null argument");
        return 0;
    }
    std::memset(out, 0, sizeof(*out));
    if (metrics) std::memset(metrics, 0, sizeof(*metrics));

    const auto t0 = std::chrono::steady_clock::now();
    const std::string st = style ? style : "photoreal";
    const float s = static_cast<float>(std::max(0.0, std::min(1.0, strength)));

    Img source = from_rgb8(src);
    if (source.n() <= 0) {
        set_error("empty source");
        return 0;
    }
    const int srcW = source.w, srcH = source.h;

    // max_edge bounds compute, never output: the result is always reconstructed
    // to the source's pixel count.
    int cw = srcW, ch = srcH;
    if (max_edge > 0 && std::max(srcW, srcH) > max_edge) {
        const double k = static_cast<double>(max_edge) / std::max(srcW, srcH);
        cw = std::max(1, static_cast<int>(std::lround(srcW * k)));
        ch = std::max(1, static_cast<int>(std::lround(srcH * k)));
    }
    Img compute = (cw == srcW && ch == srcH) ? source : resample_area(source, cw, ch);
    LabImg work = to_lab(compute);

    LabImg refLab;
    bool hasRef = false;
    if (ref && ref->data) {
        Img r = from_rgb8(ref);
        if (r.n() > 0) {
            Img rr = (r.w == cw && r.h == ch) ? r : resample_area(r, cw, ch);
            refLab = to_lab(rr);
            hasRef = true;
        }
    }
    if (baked && baked->bake_version != style_stats_hash(baked)) {
        set_error("style checksum mismatch: the statistics were edited or truncated");
        return 0;
    }
    if (st == "stylecopy" && !hasRef && !baked) {
        set_error("stylecopy requires a reference image or a baked style");
        return 0;
    }

    PostOpts post;
    int paletteUsed = 0;
    LabImg styled =
        render_style(work, hasRef ? &refLab : nullptr, baked, st, s, post, paletteUsed);
    if (styled.n() == 0) return 0; // render_style set the error
    if (screentone_on) post.screen = true;

    const LabImg srcNative = (cw == srcW && ch == srcH) ? work : to_lab(source);
    LabImg native = reconstruct_native(styled, srcNative, post.recon, post.epsL, post.epsC);
    if (native.n() == 0) {
        set_error("reconstruction failed");
        return 0;
    }

    const int W = native.w, H = native.h;
    const int N = W * H;

    // Appearance styles interpolate toward the untouched source with strength.
    // Structural styles (line, pixel) carry strength in their own parameters,
    // because blending paper with a photograph is not a weaker line drawing.
    const bool blend = (st != "lineart" && st != "pixel");
    if (blend && s < 1.0f) {
        parallel_range(N, [&](int i0, int i1) {
            for (int i = i0; i < i1; ++i) {
                const size_t k = static_cast<size_t>(i);
                native.L[k] = mixf(srcNative.L[k], native.L[k], s);
                native.A[k] = mixf(srcNative.A[k], native.A[k], s);
                native.B[k] = mixf(srcNative.B[k], native.B[k], s);
            }
        });
    }

    // ---- post passes, all at native resolution ----
    if (post.wetEdge) {
        const Edges we = sobel_nms(srcNative.L, W, H);
        const float t = std::max(1e-3f, edge_threshold(we, 0.5f));
        std::vector<float> m(static_cast<size_t>(N), 0.0f);
        parallel_range(N, [&](int i0, int i1) {
            for (int i = i0; i < i1; ++i)
                m[static_cast<size_t>(i)] = clampf(we.mag[static_cast<size_t>(i)] / (2.0f * t), 0.0f, 1.0f);
        });
        box_blur_plane(m, W, H, 6);
        parallel_range(N, [&](int i0, int i1) {
            for (int i = i0; i < i1; ++i) {
                const size_t k = static_cast<size_t>(i);
                native.L[k] = clampf(native.L[k] - post.wet * m[k], 0.0f, 100.0f);
            }
        });
    }

    if (post.screen) {
        // Screen ruling follows the image: a fixed cell is coarse on a small
        // image and invisible on a large one.
        const float cell = clampf(static_cast<float>(std::max(W, H)) / 150.0f, 4.5f, 9.0f);
        // Tone plane: the local mean, so the screen follows illumination and
        // form instead of re-screening fur and foliage as noise.
        std::vector<float> tone = native.L;
        box_blur_plane(tone, W, H, std::max(6, static_cast<int>(std::lround(cell * 2.0f))));
        halftone(native, cell, post.screenAmount, tone);
    }

    if (post.ink) {
        const int minLen = std::max(12, static_cast<int>(std::lround(
                                             std::max(W, H) * post.inkMinFrac)));
        const Edges ink = structural_edges(srcNative.L, W, H, post.inkSmooth,
                                           post.inkK, 0.50f, minLen);
        ink_pass(native, ink, post.inkWidth, post.inkDark, post.inkL, post.inkChroma);
    }

    if (post.grain > 0.0f) {
        parallel_range(H, [&](int y0, int y1) {
            for (int y = y0; y < y1; ++y) {
                for (int x = 0; x < W; ++x) {
                    const float n1 = value_noise(x * 0.35f, y * 0.35f, post.grainSeed);
                    const float n2 = value_noise(x * 0.09f, y * 0.09f,
                                                 post.grainSeed ^ 0x9e3779b9u);
                    const float nz = (n1 - 0.5f) * 0.6f + (n2 - 0.5f) * 0.4f;
                    const size_t k = static_cast<size_t>(y) * W + x;
                    native.L[k] = clampf(native.L[k] + post.grain * 140.0f * nz, 0.0f, 100.0f);
                }
            }
        });
    }

    const Img outImg = from_lab(native);

    // ------------------------------------------------------------- metrics --
    if (metrics) {
        metrics->psnr = psnr(outImg, source);
        metrics->ssim = ssim_l(srcNative.L, native.L, W, H);

        const Edges es = sobel_nms(srcNative.L, W, H);
        const Edges eo = sobel_nms(native.L, W, H);
        metrics->edge_iou = edge_iou(es, eo, edge_threshold(es, 1.0f),
                                     edge_threshold(eo, 1.0f));

        double ms = 0.0, mo = 0.0;
        for (size_t i = 0; i < eo.mag.size(); ++i) {
            ms += es.mag[i];
            mo += eo.mag[i];
        }
        metrics->sharpness = ms > 1e-9 ? mo / ms : 0.0;

        std::vector<float> hs = srcNative.L, ho = native.L;
        box_blur_plane(hs, W, H, 2);
        box_blur_plane(ho, W, H, 2);
        double sa = 0, sb = 0, saa = 0, sbb = 0, sab = 0;
        for (int i = 0; i < N; ++i) {
            const double a = srcNative.L[static_cast<size_t>(i)] - hs[static_cast<size_t>(i)];
            const double b = native.L[static_cast<size_t>(i)] - ho[static_cast<size_t>(i)];
            sa += a;
            sb += b;
            saa += a * a;
            sbb += b * b;
            sab += a * b;
        }
        const double inv = N ? 1.0 / N : 0.0;
        const double va = saa * inv - (sa * inv) * (sa * inv);
        const double vb = sbb * inv - (sb * inv) * (sb * inv);
        const double cov = sab * inv - (sa * inv) * (sb * inv);
        metrics->detail_corr = (va > 1e-12 && vb > 1e-12) ? cov / std::sqrt(va * vb) : 0.0;

        double eval[3] = {0, 0, 0};
        lab_covariance_eigen(native, eval);
        metrics->eigen[0] = eval[0];
        metrics->eigen[1] = eval[1];
        metrics->eigen[2] = eval[2];

        const float eoT = edge_threshold(eo, 1.0f);
        double edgeCount = 0;
        for (size_t i = 0; i < eo.thin.size(); ++i)
            if (eo.thin[i] && eo.mag[i] >= eoT) edgeCount++;
        metrics->edge_density = eo.thin.empty() ? 0.0 : edgeCount / eo.thin.size();

        // Label coherence: fraction of pixels agreeing with their 3x3 majority
        // palette label. High means clean flat surfaces, low means speckle.
        const Palette cp = kmeans_palette(native, 16, 6);
        const std::vector<int> lbl = quantize_labels(native, cp);
        size_t agree = 0, total = 0;
        for (int y = 0; y < H; ++y) {
            for (int x = 0; x < W; ++x) {
                int count[64] = {0};
                int best = -1, bestc = 0;
                for (int dy = -1; dy <= 1; ++dy) {
                    const int yy = y + dy;
                    if (yy < 0 || yy >= H) continue;
                    for (int dx = -1; dx <= 1; ++dx) {
                        const int xx = x + dx;
                        if (xx < 0 || xx >= W) continue;
                        const int l = lbl[static_cast<size_t>(yy) * W + xx];
                        if (l < 0 || l >= 64) continue;
                        if (++count[l] > bestc) {
                            bestc = count[l];
                            best = l;
                        }
                    }
                }
                if (lbl[static_cast<size_t>(y) * W + x] == best) agree++;
                total++;
            }
        }
        metrics->coherence = total ? static_cast<double>(agree) / total : 0.0;

        const Palette ps = kmeans_palette(native, 8, 6);
        if (hasRef) {
            const Palette pr = kmeans_palette(refLab, 8, 6);
            metrics->delta_e = palette_delta_e(pr, ps);
        } else if (baked && baked->swatch_count > 0) {
            const Palette pr = palette_from_swatches(*baked);
            metrics->delta_e = pr.k > 0 ? palette_delta_e(pr, ps) : 0.0;
        } else {
            const Palette p0 = kmeans_palette(srcNative, 8, 6);
            metrics->delta_e = palette_delta_e(p0, ps);
        }

        metrics->width = W;
        metrics->height = H;
        metrics->source_width = srcW;
        metrics->source_height = srcH;
        metrics->palette = paletteUsed;
        metrics->threads = worker_count();
        std::snprintf(metrics->method, sizeof(metrics->method), "%s", method);
    }

    const auto t1 = std::chrono::steady_clock::now();
    if (metrics) metrics->seconds = std::chrono::duration<double>(t1 - t0).count();

    *out = to_rgb8(outImg);
    if (!out->data) {
        set_error("output allocation failed");
        return 0;
    }
    return 1;
}

extern "C" int origin_stylize(const origin_image *src, const origin_image *ref,
                              const char *style, double strength, int max_edge,
                              int screentone_on, origin_image *out,
                              origin_metrics *metrics) {
    return stylize_impl(src, ref, nullptr, style, style, strength, max_edge,
                        screentone_on, out, metrics);
}

// ------------------------------------------------------------- baked style --
//
// Baking reads a reference image once and keeps only the statistics stylecopy
// transfers: the chroma CDF, the luminance mean and spread, the chroma-weighted
// mean hue, the detail energy and a small palette. Applying the result needs no
// reference image and no model, so a style is a thousand numbers that anyone
// can download and use.

extern "C" int origin_style_bake(const uint8_t *bytes, size_t len,
                                 origin_style_stats *out) {
    if (!bytes || !out) {
        set_error("null argument");
        return 0;
    }
    std::memset(out, 0, sizeof(*out));

    origin_image decoded{};
    if (!origin_decode(bytes, len, &decoded)) return 0; // decode set the error
    const Img rgb = from_rgb8(&decoded);
    origin_free(&decoded);
    if (rgb.n() <= 0) {
        set_error("empty reference image");
        return 0;
    }
    const LabImg lab = to_lab(rgb);
    const int n = rgb.n();

    std::vector<float> C(static_cast<size_t>(n)), H(static_cast<size_t>(n));
    parallel_range(n, [&](int i0, int i1) {
        for (int i = i0; i < i1; ++i) {
            const size_t k = static_cast<size_t>(i);
            C[k] = std::sqrt(lab.A[k] * lab.A[k] + lab.B[k] * lab.B[k]);
            H[k] = std::atan2(lab.B[k], lab.A[k]);
        }
    });

    constexpr int kBins = 256;
    std::vector<float> cdf(kBins, 0.0f);
    for (int i = 0; i < n; ++i) {
        int b = static_cast<int>(clampf(C[static_cast<size_t>(i)], 0.0f, 128.0f) *
                                 (kBins - 1) / 128.0f);
        b = std::max(0, std::min(kBins - 1, b));
        cdf[static_cast<size_t>(b)] += 1.0f;
    }
    for (int i = 1; i < kBins; ++i) cdf[static_cast<size_t>(i)] += cdf[static_cast<size_t>(i - 1)];
    const float total = cdf[static_cast<size_t>(kBins - 1)];
    if (total > 0)
        for (float &v : cdf) v /= total;
    for (int i = 0; i < kBins; ++i) out->chroma_cdf[i] = cdf[static_cast<size_t>(i)];

    const Stats ls = lab_stats(lab);
    out->mean_l = static_cast<float>(ls.meanL);
    out->std_l = static_cast<float>(ls.stdL);

    double rx = 0, ry = 0, chromaSum = 0;
    for (int i = 0; i < n; ++i) {
        rx += C[static_cast<size_t>(i)] * std::cos(H[static_cast<size_t>(i)]);
        ry += C[static_cast<size_t>(i)] * std::sin(H[static_cast<size_t>(i)]);
        chromaSum += C[static_cast<size_t>(i)];
    }
    out->mean_hue = static_cast<float>(std::atan2(ry, rx));
    out->colourfulness = n ? static_cast<float>(chromaSum / n) : 0.0f;
    out->detail_std = plane_detail_std(lab.L, lab.w, lab.h);

    const Palette pal = kmeans_palette(lab, 16, 6);
    const int sw = std::min(16, pal.k);
    if (sw > 0) {
        LabImg swl;
        swl.alloc(sw, 1);
        for (int i = 0; i < sw; ++i) {
            swl.L[static_cast<size_t>(i)] = pal.L[static_cast<size_t>(i)];
            swl.A[static_cast<size_t>(i)] = pal.A[static_cast<size_t>(i)];
            swl.B[static_cast<size_t>(i)] = pal.B[static_cast<size_t>(i)];
        }
        origin_image srgb = to_rgb8(from_lab(swl));
        if (srgb.data) {
            const size_t bytes_out = static_cast<size_t>(sw) * 3;
            std::memcpy(out->swatches, srgb.data,
                        std::min(bytes_out, sizeof(out->swatches)));
            origin_free(&srgb);
            out->swatch_count = sw;
        }
    }

    out->bake_version = style_stats_hash(out);
    return 1;
}

extern "C" int origin_stylize_baked(const origin_image *src,
                                    const origin_style_stats *style, double strength,
                                    int max_edge, int screentone_on,
                                    origin_image *out, origin_metrics *metrics) {
    if (!style) {
        set_error("null style");
        return 0;
    }
    return stylize_impl(src, nullptr, style, "stylecopy.baked", "stylecopy", strength,
                        max_edge, screentone_on, out, metrics);
}

// -------------------------------------------------------- canvas expansion --
//
// Patch quilting with two corrections over the previous implementation:
//   1. a lock mask, so pixels inside the original footprint are never written;
//   2. a minimum-error boundary cut (dynamic programming) between the patch and
//      the existing canvas, instead of blending the two structures together.
//
// The search is a coarse random sample plus a local refinement around the
// spatially corresponding offset, which keeps continuation coherent.

extern "C" int origin_expand(const origin_image *src, int left, int right, int top,
                             int bottom, int patch, int overlap, origin_image *out) {
    if (!src || !src->data || !out) {
        set_error("null argument");
        return 0;
    }
    std::memset(out, 0, sizeof(*out));
    left = std::max(0, left);
    right = std::max(0, right);
    top = std::max(0, top);
    bottom = std::max(0, bottom);
    if (left + right + top + bottom == 0) {
        set_error("no expansion requested");
        return 0;
    }
    Img s = from_rgb8(src);
    if (s.w < 8 || s.h < 8) {
        set_error("source too small to expand");
        return 0;
    }
    const int sw = s.w, sh = s.h;
    const int nw = sw + left + right;
    const int nh = sh + top + bottom;
    if (static_cast<long long>(nw) * nh > 64000000LL) {
        set_error("canvas too large");
        return 0;
    }
    patch = std::max(8, std::min(patch, std::min(48, std::min(sw, sh))));
    overlap = std::max(3, std::min(overlap, patch / 2));

    Img canvas;
    canvas.alloc(nw, nh);
    std::vector<unsigned char> locked(static_cast<size_t>(nw) * nh, 0);
    std::vector<unsigned char> known(static_cast<size_t>(nw) * nh, 0);

    for (int y = 0; y < sh; ++y) {
        for (int x = 0; x < sw; ++x) {
            const size_t di = static_cast<size_t>(y + top) * nw + (x + left);
            const float *p = s.px(y * sw + x);
            float *d = canvas.px(static_cast<int>(di));
            d[0] = p[0];
            d[1] = p[1];
            d[2] = p[2];
            locked[di] = 1;
            known[di] = 1;
        }
    }
    for (int y = 0; y < nh; ++y) {
        for (int x = 0; x < nw; ++x) {
            const size_t di = static_cast<size_t>(y) * nw + x;
            if (known[di]) continue;
            const int sx = std::clamp(x - left, 0, sw - 1);
            const int sy = std::clamp(y - top, 0, sh - 1);
            const float *p = s.px(sy * sw + sx);
            float *d = canvas.px(static_cast<int>(di));
            d[0] = p[0];
            d[1] = p[1];
            d[2] = p[2];
        }
    }

    const int step = std::max(1, patch - overlap);
    const int maxOX = std::max(0, sw - patch);
    const int maxOY = std::max(0, sh - patch);
    const int Wov = std::min(overlap, patch);
    const int Hov = std::min(overlap, patch);
    uint32_t rng = 0x9e3779b9u;

    for (int by = 0; by < nh; by += step) {
        for (int bx = 0; bx < nw; bx += step) {
            bool need = false;
            const int yEnd = std::min(nh, by + patch);
            const int xEnd = std::min(nw, bx + patch);
            for (int y = by; y < yEnd && !need; ++y)
                for (int x = bx; x < xEnd; ++x)
                    if (!known[static_cast<size_t>(y) * nw + x]) {
                        need = true;
                        break;
                    }
            if (!need) continue;

            int bestX = 0, bestY = 0;
            double bestScore = 1e30;
            auto evaluate = [&](int ox, int oy, double &score) -> bool {
                double err = 0.0;
                int cnt = 0;
                for (int y = 0; y < patch; y += 2) {
                    const int ty = by + y;
                    if (ty >= nh) continue;
                    for (int x = 0; x < patch; x += 2) {
                        const int tx = bx + x;
                        if (tx >= nw) continue;
                        const size_t ti = static_cast<size_t>(ty) * nw + tx;
                        if (!known[ti]) continue;
                        const float *cp = canvas.px(static_cast<int>(ti));
                        const float *sp = s.px((oy + y) * sw + (ox + x));
                        for (int c = 0; c < 3; ++c) {
                            const double d = static_cast<double>(cp[c]) - sp[c];
                            err += d * d;
                        }
                        cnt++;
                    }
                }
                if (cnt < 6) return false;
                err /= cnt;
                const double dx = static_cast<double>(ox) - (bx - left);
                const double dy = static_cast<double>(oy) - (by - top);
                score = err + 0.00035 * (dx * dx + dy * dy);
                return true;
            };

            for (int a = 0; a < 300; ++a) {
                int ox, oy;
                if (a < 60) {
                    ox = std::clamp(bx - left + ((a % 7) - 3) * 6, 0, maxOX);
                    oy = std::clamp(by - top + (((a / 7) % 7) - 3) * 6, 0, maxOY);
                } else {
                    rng = rng * 1664525u + 1013904223u;
                    ox = static_cast<int>((rng >> 8) % static_cast<uint32_t>(maxOX + 1));
                    oy = static_cast<int>((rng >> 16) % static_cast<uint32_t>(maxOY + 1));
                }
                double sc = 0.0;
                if (evaluate(ox, oy, sc) && sc < bestScore) {
                    bestScore = sc;
                    bestX = ox;
                    bestY = oy;
                }
            }
            for (int dy = -3; dy <= 3; ++dy) {
                for (int dx = -3; dx <= 3; ++dx) {
                    const int ox = std::clamp(bestX + dx, 0, maxOX);
                    const int oy = std::clamp(bestY + dy, 0, maxOY);
                    double sc = 0.0;
                    if (evaluate(ox, oy, sc) && sc < bestScore) {
                        bestScore = sc;
                        bestX = ox;
                        bestY = oy;
                    }
                }
            }

            // minimum-error vertical cut through the left overlap band
            std::vector<int> cutX(static_cast<size_t>(patch), 0);
            if (bx > 0 && Wov > 0) {
                std::vector<float> prev(static_cast<size_t>(Wov), 0.0f);
                std::vector<float> cur(static_cast<size_t>(Wov), 0.0f);
                std::vector<std::vector<int>> from(static_cast<size_t>(patch),
                                                   std::vector<int>(static_cast<size_t>(Wov), 0));
                for (int y = 0; y < patch; ++y) {
                    const int ty = by + y;
                    for (int x = 0; x < Wov; ++x) {
                        const int tx = bx + x;
                        float cost = 0.0f;
                        if (ty < nh && tx < nw) {
                            const size_t ti = static_cast<size_t>(ty) * nw + tx;
                            if (known[ti]) {
                                const float *cp = canvas.px(static_cast<int>(ti));
                                const float *sp = s.px((bestY + y) * sw + (bestX + x));
                                for (int c = 0; c < 3; ++c) {
                                    const float d = cp[c] - sp[c];
                                    cost += d * d;
                                }
                            }
                        }
                        float bp = y > 0 ? prev[static_cast<size_t>(x)] : 0.0f;
                        int bi = x;
                        if (y > 0) {
                            for (int d = -1; d <= 1; ++d) {
                                const int xx = x + d;
                                if (xx < 0 || xx >= Wov) continue;
                                if (prev[static_cast<size_t>(xx)] < bp) {
                                    bp = prev[static_cast<size_t>(xx)];
                                    bi = xx;
                                }
                            }
                        }
                        cur[static_cast<size_t>(x)] = cost + bp;
                        from[static_cast<size_t>(y)][static_cast<size_t>(x)] = bi;
                    }
                    prev = cur;
                }
                int bi = 0;
                float bv = 1e30f;
                for (int x = 0; x < Wov; ++x) {
                    if (prev[static_cast<size_t>(x)] < bv) {
                        bv = prev[static_cast<size_t>(x)];
                        bi = x;
                    }
                }
                for (int y = patch - 1; y >= 0; --y) {
                    cutX[static_cast<size_t>(y)] = bi;
                    bi = from[static_cast<size_t>(y)][static_cast<size_t>(bi)];
                }
            }

            // minimum-error horizontal cut through the top overlap band
            std::vector<int> cutY(static_cast<size_t>(patch), 0);
            if (by > 0 && Hov > 0) {
                std::vector<float> prev(static_cast<size_t>(Hov), 0.0f);
                std::vector<float> cur(static_cast<size_t>(Hov), 0.0f);
                std::vector<std::vector<int>> from(static_cast<size_t>(patch),
                                                   std::vector<int>(static_cast<size_t>(Hov), 0));
                for (int x = 0; x < patch; ++x) {
                    const int tx = bx + x;
                    for (int y = 0; y < Hov; ++y) {
                        const int ty = by + y;
                        float cost = 0.0f;
                        if (tx < nw && ty < nh) {
                            const size_t ti = static_cast<size_t>(ty) * nw + tx;
                            if (known[ti]) {
                                const float *cp = canvas.px(static_cast<int>(ti));
                                const float *sp = s.px((bestY + y) * sw + (bestX + x));
                                for (int c = 0; c < 3; ++c) {
                                    const float d = cp[c] - sp[c];
                                    cost += d * d;
                                }
                            }
                        }
                        float bp = x > 0 ? prev[static_cast<size_t>(y)] : 0.0f;
                        int bi = y;
                        if (x > 0) {
                            for (int d = -1; d <= 1; ++d) {
                                const int yy = y + d;
                                if (yy < 0 || yy >= Hov) continue;
                                if (prev[static_cast<size_t>(yy)] < bp) {
                                    bp = prev[static_cast<size_t>(yy)];
                                    bi = yy;
                                }
                            }
                        }
                        cur[static_cast<size_t>(y)] = cost + bp;
                        from[static_cast<size_t>(x)][static_cast<size_t>(y)] = bi;
                    }
                    prev = cur;
                }
                int bi = 0;
                float bv = 1e30f;
                for (int y = 0; y < Hov; ++y) {
                    if (prev[static_cast<size_t>(y)] < bv) {
                        bv = prev[static_cast<size_t>(y)];
                        bi = y;
                    }
                }
                for (int x = patch - 1; x >= 0; --x) {
                    cutY[static_cast<size_t>(x)] = bi;
                    bi = from[static_cast<size_t>(x)][static_cast<size_t>(bi)];
                }
            }

            for (int y = 0; y < patch; ++y) {
                const int ty = by + y;
                if (ty >= nh) break;
                for (int x = 0; x < patch; ++x) {
                    const int tx = bx + x;
                    if (tx >= nw) break;
                    bool take = true;
                    if (bx > 0 && x < Wov) take = (x >= cutX[static_cast<size_t>(y)]);
                    if (by > 0 && y < Hov) take = take && (y >= cutY[static_cast<size_t>(x)]);
                    if (!take) continue;
                    const size_t ti = static_cast<size_t>(ty) * nw + tx;
                    if (locked[ti]) continue;
                    const float *sp = s.px((bestY + y) * sw + (bestX + x));
                    float *dp = canvas.px(static_cast<int>(ti));
                    dp[0] = sp[0];
                    dp[1] = sp[1];
                    dp[2] = sp[2];
                    known[ti] = 1;
                }
            }
        }
    }

    for (int y = 0; y < nh; ++y) {
        for (int x = 0; x < nw; ++x) {
            const size_t di = static_cast<size_t>(y) * nw + x;
            if (known[di]) continue;
            const int sx = std::clamp(x - left, 0, sw - 1);
            const int sy = std::clamp(y - top, 0, sh - 1);
            const float *p = s.px(sy * sw + sx);
            float *d = canvas.px(static_cast<int>(di));
            d[0] = p[0];
            d[1] = p[1];
            d[2] = p[2];
        }
    }

    *out = to_rgb8(canvas);
    if (!out->data) {
        set_error("output allocation failed");
        return 0;
    }
    return 1;
}
