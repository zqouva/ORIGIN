#pragma once
#include <cstdint>
#include <string>
#include <string_view>

// In Studio these imports address the virtual model. On native targets, provide
// the same C ABI using your own robot-specific adapter and independent safety.
#ifdef __wasm__
#define ORIGIN_IMPORT(module, name) __attribute__((import_module(module), import_name(name)))
#else
#define ORIGIN_IMPORT(module, name)
#endif
extern "C" {
ORIGIN_IMPORT("origin_robot", "part_count") int origin_part_count(int kind);
ORIGIN_IMPORT("origin_robot", "part_find") int origin_part_find(int kind, const char* name, int length);
ORIGIN_IMPORT("origin_robot", "part_text") int origin_part_text(int kind, int index, int field, char* output, int capacity);
ORIGIN_IMPORT("origin_robot", "joint_value") double origin_joint_value(int index, int field);
ORIGIN_IMPORT("origin_robot", "set_position") int origin_set_position(int index, double value);
ORIGIN_IMPORT("origin_robot", "sleep_ms") int origin_sleep_ms(int milliseconds);
ORIGIN_IMPORT("origin_core", "motion") std::uint32_t origin_motion(std::uint32_t phase);
}
#undef ORIGIN_IMPORT

namespace origin {
constexpr int joint = 0, link = 1;
constexpr int id = 0, name = 1, hardware_id = 2, notes = 3;
constexpr int position = 0, lower = 1, upper = 2;
inline int find(int kind, std::string_view ref) {
  return origin_part_find(kind, ref.data(), static_cast<int>(ref.size()));
}
inline std::string part_text(int kind, int index, int field) {
  const int size = origin_part_text(kind, index, field, nullptr, 0);
  if (size < 0 || size > 8192) return {};
  std::string result(static_cast<std::size_t>(size), '\0');
  if (origin_part_text(kind, index, field, result.data(), size) != size) return {};
  return result;
}
}
