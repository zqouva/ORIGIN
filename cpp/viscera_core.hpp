// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: c++20 high-speed rasterizer, kubelka-munk, ssao & aces post-processing
// @purpose: replace rigid rust shape templates with fast c++ painterly core
// @timestamp: 2026-12-08

#pragma once
#include <cstdint>
#include <vector>

namespace viscera {

struct Vec3 {
    float x, y, z;
};

struct Canvas {
    int w, h;
    std::vector<float> rgb;   // w * h * 3
    std::vector<float> alpha; // w * h

    Canvas(int w_, int h_);
    void blend_pixel(int x, int y, Vec3 col, float a);
    void finish_aces(float tooth_strength);
};

float kubelka_munk_r(float k, float s);
Vec3 shade_cel_soft(Vec3 base, Vec3 normal, Vec3 light_dir, Vec3 rim_col, float sharpness);

} // namespace viscera
