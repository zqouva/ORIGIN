// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: oklab pde field engine: spectral init, curl advection, perona-malik shock, gray-scott, analytical score pull
// @purpose: non-neural painterly refinement that crystallises form instead of blurring it
// @timestamp: 2026-12-08

#pragma once
#include <cstdint>
#include <vector>

namespace viscera::pde {

// [`params`]
struct Params {
    float alpha = 1.4f;        // 1/f^alpha spectral slope
    float f = 0.030f;          // gray-scott feed
    float k = 0.058f;          // gray-scott kill
    float dt = 0.15f;
    float k_edge = 0.06f;      // edge-stopping scale
    float dt_shock = 0.10f;
    float lambda_score = 0.35f;
    float lambda_react = 0.45f;
    float sigma_start = 2.0f;
    float sigma_end = 0.05f;
    float advect = 26.0f;
    int coarse_iters = 80;
    int detail_iters = 40;
};

// [`field`]
class Field {
public:
    int w = 0, h = 0;
    std::vector<float> L, A_, B_;   // oklab L + gray-scott morphogens
    std::vector<float> ca, cb;      // oklab chroma channels

    void resize(int w_, int h_);
    void spectral_init(uint64_t seed, float alpha);
    void advect(uint64_t seed, float dt, float strength);
    void diffuse_shock(float dt, float k_edge, float dt_shock);
    void reaction(float dt, float feed, float kill);
    void shade_from_morphogen();
    void score_pull(const std::vector<float>& guide, float sigma, float lambda);
    void upsample_from(const Field& src);
    void to_rgb(std::vector<uint8_t>& out) const;
};

// [`fft`]
void fft2(std::vector<float>& re, std::vector<float>& im, int n, bool inverse);

// [`pyramid`]
std::vector<uint8_t> render(const std::vector<float>& guide, int w, int h,
                            uint64_t seed, const Params& p);

} // namespace viscera::pde
