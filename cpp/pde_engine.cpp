// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: c++20 implementation of perona-malik anisotropic diffusion, shock filter & gray-scott
// @purpose: edge-locking pde refinement in oklab color space
// @timestamp: 2026-12-08

#include "pde_engine.hpp"
#include <algorithm>
#include <cmath>

namespace viscera::pde {

Field2D::Field2D(int w_, int h_)
    : w(w_), h(h_), L(w_*h_, 0.5f), a(w_*h_, 0.0f), b(w_*h_, 0.0f),
      A(w_*h_, 1.0f), B(w_*h_, 0.0f) {}

void Field2D::perona_malik_step(float dt, float k_edge, float dt_shock) {
    std::vector<float> nextL = L;
    const float invk2 = -1.0f / std::max(k_edge * k_edge, 1e-6f);
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int i = y * w + x;
            float dN = L[i - w] - L[i], dS = L[i + w] - L[i];
            float dW = L[i - 1] - L[i], dE = L[i + 1] - L[i];
            float cN = std::exp(dN * dN * invk2), cS = std::exp(dS * dS * invk2);
            float cW = std::exp(dW * dW * invk2), cE = std::exp(dE * dE * invk2);
            float lap = dN + dS + dW + dE;
            float grad = std::sqrt(0.25f * ((dE - dW)*(dE - dW) + (dS - dN)*(dS - dN)));
            float shock = (lap > 0.0f ? 1.0f : -1.0f) * grad;
            nextL[i] = std::clamp(L[i] + dt * (cN*dN + cS*dS + cW*dW + cE*dE) - dt_shock * shock, 0.0f, 1.0f);
        }
    }
    L.swap(nextL);
}

void Field2D::gray_scott_step(float dt, float da, float db, float f, float k) {
    std::vector<float> nA = A, nB = B;
    for (int y = 1; y < h - 1; ++y) {
        for (int x = 1; x < w - 1; ++x) {
            int i = y * w + x;
            float lapA = A[i-w] + A[i+w] + A[i-1] + A[i+1] - 4.0f * A[i];
            float lapB = B[i-w] + B[i+w] + B[i-1] + B[i+1] - 4.0f * B[i];
            float abb = A[i] * B[i] * B[i];
            nA[i] = std::clamp(A[i] + dt * (da * lapA - abb + f * (1.0f - A[i])), 0.0f, 1.0f);
            nB[i] = std::clamp(B[i] + dt * (db * lapB + abb - (k + f) * B[i]), 0.0f, 1.0f);
        }
    }
    A.swap(nA);
    B.swap(nB);
}

void Field2D::to_srgb(std::vector<float>& out_rgb) const {
    out_rgb.resize(w * h * 3);
    for (int i = 0; i < w * h; ++i) {
        float l_ = L[i] + 0.3963377774f * a[i] + 0.2158037573f * b[i];
        float m_ = L[i] - 0.1055613458f * a[i] - 0.0638541728f * b[i];
        float s_ = L[i] - 0.0894841775f * a[i] - 1.2914855480f * b[i];
        float l = l_*l_*l_, m = m_*m_*m_, s = s_*s_*s_;
        out_rgb[i*3]   = std::clamp(+4.0767416621f*l - 3.3077115913f*m + 0.2309699292f*s, 0.0f, 1.0f);
        out_rgb[i*3+1] = std::clamp(-1.2684380046f*l + 2.6097574011f*m - 0.3413193965f*s, 0.0f, 1.0f);
        out_rgb[i*3+2] = std::clamp(-0.0041960863f*l - 0.7034186147f*m + 1.7076147010f*s, 0.0f, 1.0f);
    }
}

} // namespace viscera::pde
