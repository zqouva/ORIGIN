// Vesper virtual controller using ORIGIN's L0 evaluator and a small C++ neural network.
// This is a bounded simulation example, not a balance controller or hardware driver.
#include "origin_robot.hpp"
#include "vesper_network.hpp"
#include <algorithm>
#include <cmath>
#include <cstdio>

int main() {
  const char* names[] = {"neck_yaw_joint", "left_shoulder_pitch_joint", "right_shoulder_pitch_joint"};
  int joints[3];
  double base[3], lower[3], upper[3];
  for (int i = 0; i < 3; ++i) {
    joints[i] = origin::find(origin::joint, names[i]);
    if (joints[i] < 0) { std::fprintf(stderr, "Missing or ambiguous joint: %s\n", names[i]); return 1; }
    base[i] = origin_joint_value(joints[i], origin::position);
    lower[i] = origin_joint_value(joints[i], origin::lower);
    upper[i] = origin_joint_value(joints[i], origin::upper);
    if (!std::isfinite(base[i])) { std::fprintf(stderr, "Invalid joint position: %s\n", names[i]); return 1; }
  }
  std::puts("Vesper C++ controller: ORIGIN L0 + untrained neural network");
  for (std::uint32_t step = 0; step <= 8; ++step) {
    const std::uint32_t state = origin_motion(step % 8);
    if (state > 4) { std::fputs("ORIGIN evaluation failed.\n", stderr); return 1; }
    const double phase = (static_cast<int>(state) - 2) * 0.5;
    const auto offsets = vesper::neural_offsets(phase);
    for (int i = 0; i < 3; ++i) {
      double target = base[i] + offsets[i];
      if (std::isfinite(lower[i])) target = std::max(target, lower[i]);
      if (std::isfinite(upper[i])) target = std::min(target, upper[i]);
      if (origin_set_position(joints[i], target) != 0) { std::fprintf(stderr, "Target rejected: %s\n", names[i]); return 1; }
    }
    if (step != 8 && origin_sleep_ms(500) != 0) return 1;
  }
  std::puts("ORIGIN virtual motion complete.");
}
