// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: c++20 implementation of viscera painterly rasterizer & optics
// @purpose: fast supersampled blending, kubelka-munk, and aces tone-mapping
// @timestamp: 2026-12-08

#include "viscera_core.hpp"
#include <algorithm>
#include <cmath>

namespace viscera {

Canvas::Canvas(int w_, int h_) : w(w_), h(h_), rgb(w_ * h_ * 3, 0.0f), alpha(w_ * h_, 0.0f) {}

void Canvas::blend_pixel(int x, int y, Vec3 col, float a) {
    if (x < 0 || y < 0 || x >= w || y >= h) return;
    int idx = (y * w + x) * 3;
    float inv = 1.0f - a;
    rgb[idx]     = rgb[idx] * inv + col.x * a;
    rgb[idx + 1] = rgb[idx + 1] * inv + col.y * a;
    rgb[idx + 2] = rgb[idx + 2] * inv + col.z * a;
    alpha[y * w + x] = std::min(1.0f, alpha[y * w + x] + a);
}

static inline float aces(float x) {
    return std::clamp((x * (2.51f * x + 0.03f)) / (x * (2.43f * x + 0.59f) + 0.14f), 0.0f, 1.0f);
}

void Canvas::finish_aces(float tooth_strength) {
    for (int y = 0; y < h; ++y) {
        for (int x = 0; x < w; ++x) {
            int idx = (y * w + x) * 3;
            float g = (float(((x * 73856093) ^ (y * 19349663)) & 0xff) / 255.0f - 0.5f) * tooth_strength;
            rgb[idx]     = std::clamp(aces(rgb[idx]) + g, 0.0f, 1.0f);
            rgb[idx + 1] = std::clamp(aces(rgb[idx + 1]) + g, 0.0f, 1.0f);
            rgb[idx + 2] = std::clamp(aces(rgb[idx + 2]) + g, 0.0f, 1.0f);
        }
    }
}

float kubelka_munk_r(float k, float s) {
    float ks = k / std::max(s, 1e-5f);
    return std::clamp(1.0f + ks - std::sqrt(ks * ks + 2.0f * ks), 0.0f, 1.0f);
}

Vec3 shade_cel_soft(Vec3 base, Vec3 n, Vec3 l, Vec3 rim, float sharpness) {
    float ndotl = std::clamp(n.x * l.x + n.y * l.y + n.z * l.z, -1.0f, 1.0f);
    float t = std::clamp((ndotl + 0.1f) * sharpness, 0.0f, 1.0f);
    float fresnel = std::pow(1.0f - std::abs(n.z), 2.5f) * 0.45f;
    return {
        std::clamp(base.x * (0.65f + 0.35f * t) + rim.x * fresnel, 0.0f, 1.0f),
        std::clamp(base.y * (0.65f + 0.35f * t) + rim.y * fresnel, 0.0f, 1.0f),
        std::clamp(base.z * (0.72f + 0.28f * t) + rim.z * fresnel, 0.0f, 1.0f),
    };
}

} // namespace viscera

// [`c_abi_for_python`]
extern "C" {

viscera::Canvas* viscera_canvas_new(int w, int h) {
    return new viscera::Canvas(w, h);
}

void viscera_canvas_free(viscera::Canvas* c) {
    delete c;
}

void viscera_fill_circle(viscera::Canvas* c, float cx, float cy, float r, float cr, float cg, float cb, float a) {
    if (!c) return;
    int x0 = std::max(0, (int)std::floor(cx - r));
    int x1 = std::min(c->w - 1, (int)std::ceil(cx + r));
    int y0 = std::max(0, (int)std::floor(cy - r));
    int y1 = std::min(c->h - 1, (int)std::ceil(cy + r));
    float r2 = r * r;
    for (int y = y0; y <= y1; ++y) {
        for (int x = x0; x <= x1; ++x) {
            float dx = x - cx, dy = y - cy;
            if (dx * dx + dy * dy <= r2) {
                c->blend_pixel(x, y, {cr, cg, cb}, a);
            }
        }
    }
}

void viscera_finish_aces(viscera::Canvas* c, float tooth) {
    if (c) c->finish_aces(tooth);
}

const float* viscera_canvas_rgb(const viscera::Canvas* c) {
    return c ? c->rgb.data() : nullptr;
}

} // extern "C"

// [`c_abi_strokes_and_shading`]
extern "C" {

void viscera_draw_cubic(
    viscera::Canvas* c,
    float x0, float y0, float x1, float y1,
    float x2, float y2, float x3, float y3,
    float radius, float cr, float cg, float cb, float a
) {
    if (!c) return;
    const int steps = 48;
    for (int i = 0; i <= steps; ++i) {
        float t = (float)i / (float)steps;
        float u = 1.0f - t;
        float x = u*u*u*x0 + 3.0f*u*u*t*x1 + 3.0f*u*t*t*x2 + t*t*t*x3;
        float y = u*u*u*y0 + 3.0f*u*u*t*y1 + 3.0f*u*t*t*y2 + t*t*t*y3;
        float p = std::max(0.15f, std::pow(std::sin(3.14159265f * t), 0.5f));
        viscera_fill_circle(c, x, y, radius * p, cr, cg, cb, a * p);
    }
}

void viscera_fill_shaded_ellipse(
    viscera::Canvas* c,
    float cx, float cy, float rx, float ry,
    float cr, float cg, float cb, float a
) {
    if (!c) return;
    int x0 = std::max(0, (int)std::floor(cx - rx));
    int x1 = std::min(c->w - 1, (int)std::ceil(cx + rx));
    int y0 = std::max(0, (int)std::floor(cy - ry));
    int y1 = std::min(c->h - 1, (int)std::ceil(cy + ry));
    viscera::Vec3 light{-0.45f, -0.65f, 0.60f};
    viscera::Vec3 rim{0.25f, 0.70f, 0.85f};
    for (int y = y0; y <= y1; ++y) {
        for (int x = x0; x <= x1; ++x) {
            float nx = (x - cx) / std::max(rx, 1.0f);
            float ny = (y - cy) / std::max(ry, 1.0f);
            float r2 = nx * nx + ny * ny;
            if (r2 > 1.0f) continue;
            float nz = std::sqrt(std::max(0.0f, 1.0f - r2));
            auto col = viscera::shade_cel_soft({cr, cg, cb}, {nx, ny, nz}, light, rim, 2.4f);
            c->blend_pixel(x, y, col, a);
        }
    }
}

} // extern "C"

// [`c_abi_poly_and_eyes`]
extern "C" {

void viscera_fill_poly(
    viscera::Canvas* c,
    const float* xs, const float* ys, int n,
    float cr, float cg, float cb, float a
) {
    if (!c || n < 3) return;
    float minx = xs[0], maxx = xs[0], miny = ys[0], maxy = ys[0];
    for (int i = 1; i < n; ++i) {
        minx = std::min(minx, xs[i]); maxx = std::max(maxx, xs[i]);
        miny = std::min(miny, ys[i]); maxy = std::max(maxy, ys[i]);
    }
    int x0 = std::max(0, (int)std::floor(minx));
    int x1 = std::min(c->w - 1, (int)std::ceil(maxx));
    int y0 = std::max(0, (int)std::floor(miny));
    int y1 = std::min(c->h - 1, (int)std::ceil(maxy));
    for (int y = y0; y <= y1; ++y) {
        for (int x = x0; x <= x1; ++x) {
            bool inside = false;
            for (int i = 0, j = n - 1; i < n; j = i++) {
                if (((ys[i] > y) != (ys[j] > y)) &&
                    (x < (xs[j] - xs[i]) * (y - ys[i]) / (ys[j] - ys[i] + 1e-6f) + xs[i])) {
                    inside = !inside;
                }
            }
            if (inside) c->blend_pixel(x, y, {cr, cg, cb}, a);
        }
    }
}

void viscera_draw_anime_eye(
    viscera::Canvas* c,
    float cx, float cy, float rx, float ry,
    float ir, float ig, float ib
) {
    if (!c) return;
    viscera_fill_shaded_ellipse(c, cx, cy, rx, ry, 0.98f, 0.98f, 0.99f, 1.0f);
    viscera_fill_circle(c, cx, cy + 1.0f, ry * 0.72f, ir, ig, ib, 1.0f);
    viscera_fill_circle(c, cx, cy + 1.0f, ry * 0.34f, 0.08f, 0.09f, 0.12f, 1.0f);
    viscera_fill_circle(c, cx - rx * 0.25f, cy - ry * 0.25f, ry * 0.22f, 1.0f, 1.0f, 1.0f, 0.95f);
    viscera_draw_cubic(c, cx - rx, cy - ry * 0.3f, cx - rx * 0.3f, cy - ry * 1.1f,
                       cx + rx * 0.3f, cy - ry * 1.1f, cx + rx, cy - ry * 0.2f,
                       2.2f, 0.10f, 0.09f, 0.12f, 1.0f);
}

} // extern "C"

// [`c_abi_inkstudio_brushes_and_diffusion_refine`]
extern "C" {

void viscera_ink_stroke(
    viscera::Canvas* c,
    float x0, float y0, float x1, float y1,
    float x2, float y2, float x3, float y3,
    float radius, float hardness, float cr, float cg, float cb, float a
) {
    if (!c) return;
    const int steps = 96;
    for (int i = 0; i <= steps; ++i) {
        float t = (float)i / (float)steps;
        float u = 1.0f - t;
        float cx = u*u*u*x0 + 3.0f*u*u*t*x1 + 3.0f*u*t*t*x2 + t*t*t*x3;
        float cy = u*u*u*y0 + 3.0f*u*u*t*y1 + 3.0f*u*t*t*y2 + t*t*t*y3;
        float p = std::max(0.12f, std::pow(std::sin(3.14159265f * t), 0.45f));
        float r = radius * p;
        int ix0 = std::max(0, (int)std::floor(cx - r));
        int ix1 = std::min(c->w - 1, (int)std::ceil(cx + r));
        int iy0 = std::max(0, (int)std::floor(cy - r));
        int iy1 = std::min(c->h - 1, (int)std::ceil(cy + r));
        for (int y = iy0; y <= iy1; ++y) {
            for (int x = ix0; x <= ix1; ++x) {
                float d = std::sqrt((x - cx)*(x - cx) + (y - cy)*(y - cy)) / std::max(r, 0.5f);
                if (d >= 1.0f) continue;
                float falloff = (d <= hardness) ? 1.0f : 1.0f - (d - hardness) / std::max(1.0f - hardness, 1e-4f);
                c->blend_pixel(x, y, {cr, cg, cb}, a * p * std::clamp(falloff, 0.0f, 1.0f));
            }
        }
    }
}

void viscera_diffusion_refine(viscera::Canvas* c, int steps, float sigma_color) {
    if (!c || steps <= 0) return;
    std::vector<float> tmp = c->rgb;
    const int w = c->w, h = c->h;
    const float inv2s2 = -0.5f / std::max(sigma_color * sigma_color, 1e-5f);
    for (int s = 0; s < steps; ++s) {
        for (int y = 1; y < h - 1; ++y) {
            for (int x = 1; x < w - 1; ++x) {
                int idx = (y * w + x) * 3;
                float r0 = c->rgb[idx], g0 = c->rgb[idx+1], b0 = c->rgb[idx+2];
                float sr = 0, sg = 0, sb = 0, sw = 0;
                for (int dy = -1; dy <= 1; ++dy) {
                    for (int dx = -1; dx <= 1; ++dx) {
                        int nidx = ((y + dy) * w + (x + dx)) * 3;
                        float dr = c->rgb[nidx] - r0;
                        float dg = c->rgb[nidx+1] - g0;
                        float db = c->rgb[nidx+2] - b0;
                        float w_col = std::exp((dr*dr + dg*dg + db*db) * inv2s2);
                        sr += c->rgb[nidx] * w_col;
                        sg += c->rgb[nidx+1] * w_col;
                        sb += c->rgb[nidx+2] * w_col;
                        sw += w_col;
                    }
                }
                tmp[idx] = sr / sw; tmp[idx+1] = sg / sw; tmp[idx+2] = sb / sw;
            }
        }
        c->rgb.swap(tmp);
    }
}

} // extern "C"

// [`c_abi_smudge_and_sharpen`]
extern "C" {

void viscera_smudge_stroke(
    viscera::Canvas* c,
    float x0, float y0, float x1, float y1,
    float x2, float y2, float x3, float y3,
    float radius, float pickup
) {
    if (!c) return;
    const int steps = 64;
    float pr = 0.0f, pg = 0.0f, pb = 0.0f;
    bool init = false;
    for (int i = 0; i <= steps; ++i) {
        float t = (float)i / (float)steps;
        float u = 1.0f - t;
        float cx = u*u*u*x0 + 3.0f*u*u*t*x1 + 3.0f*u*t*t*x2 + t*t*t*x3;
        float cy = u*u*u*y0 + 3.0f*u*u*t*y1 + 3.0f*u*t*t*y2 + t*t*t*y3;
        int ix = std::clamp((int)cx, 0, c->w - 1);
        int iy = std::clamp((int)cy, 0, c->h - 1);
        int idx = (iy * c->w + ix) * 3;
        if (!init) {
            pr = c->rgb[idx]; pg = c->rgb[idx+1]; pb = c->rgb[idx+2];
            init = true;
        } else {
            pr = pr * (1.0f - pickup) + c->rgb[idx] * pickup;
            pg = pg * (1.0f - pickup) + c->rgb[idx+1] * pickup;
            pb = pb * (1.0f - pickup) + c->rgb[idx+2] * pickup;
        }
        viscera_fill_circle(c, cx, cy, radius, pr, pg, pb, 0.35f);
    }
}

void viscera_sharpen(viscera::Canvas* c, float amount) {
    if (!c) return;
    std::vector<float> tmp = c->rgb;
    const int w = c->w, h = c->h;
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int idx = (y * w + x) * 3;
            for (int ch = 0; ch < 3; ++ch) {
                float blur = 0.25f * (
                    c->rgb[((y-1)*w + x)*3 + ch] + c->rgb[((y+1)*w + x)*3 + ch] +
                    c->rgb[(y*w + x-1)*3 + ch] + c->rgb[(y*w + x+1)*3 + ch]
                );
                tmp[idx + ch] = std::clamp(c->rgb[idx + ch] + amount * (c->rgb[idx + ch] - blur), 0.0f, 1.0f);
            }
        }
    }
    c->rgb.swap(tmp);
}

} // extern "C"
