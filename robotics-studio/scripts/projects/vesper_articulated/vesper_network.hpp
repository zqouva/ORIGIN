#pragma once
#include <algorithm>
#include <array>
#include <cmath>

// Tiny feed-forward network: 1 input -> 2 tanh units -> 3 linear outputs.
// The fixed weights below are hand-authored, NOT learned from data. This is an
// inference example, not a trained policy, feedback controller, or safety layer.
namespace vesper {
inline std::array<double, 3> neural_offsets(double phase) {
  constexpr std::array<double, 2> input_weights = {1.0, -1.0};
  constexpr std::array<double, 2> hidden_bias = {0.0, 0.0};
  constexpr std::array<std::array<double, 2>, 3> output_weights = {{{0.5, -0.5}, {0.5, -0.5}, {-0.5, 0.5}}};
  constexpr std::array<double, 3> output_bias = {0.0, 0.0, 0.0};
  std::array<double, 2> hidden{};
  for (std::size_t i = 0; i < hidden.size(); ++i)
    hidden[i] = std::tanh(input_weights[i] * phase + hidden_bias[i]);
  std::array<double, 3> result{};
  for (std::size_t i = 0; i < result.size(); ++i) {
    double output = output_bias[i];
    for (std::size_t j = 0; j < hidden.size(); ++j) output += output_weights[i][j] * hidden[j];
    result[i] = std::clamp(output * (0.15 / std::tanh(1.0)), -0.15, 0.15);
  }
  return result;
}
}
