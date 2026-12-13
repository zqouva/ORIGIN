// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: rectified-flow schedule + estimator-corrector polish/repose operators
// @purpose: give the pde pyramid an h3-style noise budget and a self-regeneration pass
// @timestamp: 2026-12-08

#pragma once
#include <algorithm>
#include <cstdint>
#include <vector>

namespace viscera::flow {

// [`schedule`]
// MiniMax-H3 ships shift=12.0 (visual) / 3.0 (audio) in scheduler_config.json.
constexpr float H3_SHIFT_VISUAL = 12.0f;

static inline float shift_map(float t, float shift) {
    return (shift * t) / (1.0f + (shift - 1.0f) * t);
}

// Budget of PDE iterations, weighted toward high noise exactly like H3's step grid.
inline std::vector<int> iteration_budget(int total, int levels, float shift = H3_SHIFT_VISUAL) {
    std::vector<float> w(levels);
    float sum = 0.0f;
    for (int i = 0; i < levels; ++i) {
        float t = 1.0f - (float)i / std::max(levels - 1, 1);   // coarse = high noise
        w[i] = shift_map(t, shift) + 0.05f;
        sum += w[i];
    }
    std::vector<int> out(levels);
    int acc = 0;
    for (int i = 0; i < levels; ++i) {
        out[i] = std::max(1, (int)(total * w[i] / sum));
        acc += out[i];
    }
    out[0] += std::max(0, total - acc);
    return out;
}

// [`velocity`]
// Rectified-flow velocity field v = x1 - x0, with t interpolating x0 -> x1.
inline void flow_velocity(const std::vector<float>& x0, const std::vector<float>& x1,
                          std::vector<float>& v) {
    v.resize(x0.size());
    for (size_t i = 0; i < x0.size(); ++i) v[i] = x1[i] - x0[i];
}

inline void flow_step(std::vector<float>& x, const std::vector<float>& v, float dt) {
    for (size_t i = 0; i < x.size(); ++i) x[i] += dt * v[i];
}

// [`estimator_corrector`]
// H3-Regenerate-2K analogue: re-encode the result against the original context,
// then re-render, correcting drift instead of blind super-resolution.
struct PolishParams {
    float correct = 0.55f;   // pull toward the guide at low frequencies
    float detail = 0.35f;    // re-inject high-frequency texture
    float clamp_lo = 0.0f;
    float clamp_hi = 1.0f;
};

} // namespace viscera::flow
