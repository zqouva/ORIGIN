// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: oklab pde engine (curl-noise advection, perona-malik + shock filter, gray-scott)
// @purpose: non-neural mathematical image synthesis & edge-locking refinement
// @timestamp: 2026-12-08

#pragma once
#include <vector>

namespace viscera::pde {

struct Field2D {
    int w, h;
    std::vector<float> L, a, b; // Oklab channels
    std::vector<float> A, B;    // Gray-Scott morphogen channels

    Field2D(int w_, int h_);
    void perona_malik_step(float dt, float k_edge, float dt_shock);
    void gray_scott_step(float dt, float da, float db, float f, float k);
    void to_srgb(std::vector<float>& out_rgb) const;
};

} // namespace viscera::pde
