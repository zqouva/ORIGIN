/* SPDX-FileCopyrightText: 2001 Robert Penner. All rights reserved.
 * SPDX-License-Identifier: BSD-3-Clause
 * Translated from Blender's blenlib/intern/easing.cc; see third_party/blender-easing.
 */
export type Curve = 'linear' | 'constant' | 'cubic-in' | 'cubic-out' | 'cubic-in-out' | 'bounce-in' | 'bounce-out' | 'bounce-in-out';
export const curves: readonly Curve[] = ['linear', 'constant', 'cubic-in', 'cubic-out', 'cubic-in-out', 'bounce-in', 'bounce-out', 'bounce-in-out'];

// Blender BLI_easing_cubic_ease_in/out/in_out, evaluated from zero to one.
function cubicIn(time: number, begin: number, change: number, duration: number) {
  time /= duration;
  return change * time * time * time + begin;
}
function cubicOut(time: number, begin: number, change: number, duration: number) {
  time = time / duration - 1;
  return change * (time * time * time + 1) + begin;
}
function cubicInOut(time: number, begin: number, change: number, duration: number) {
  if ((time /= duration / 2) < 1.0) return change / 2 * time * time * time + begin;
  time -= 2.0;
  return change / 2 * (time * time * time + 2) + begin;
}
// Blender BLI_easing_bounce_ease_out/in/in_out.
function bounceOut(time: number, begin: number, change: number, duration: number) {
  time /= duration;
  if (time < (1 / 2.75)) return change * (7.5625 * time * time) + begin;
  if (time < (2 / 2.75)) { time -= (1.5 / 2.75); return change * ((7.5625 * time) * time + 0.75) + begin; }
  if (time < (2.5 / 2.75)) { time -= (2.25 / 2.75); return change * ((7.5625 * time) * time + 0.9375) + begin; }
  time -= (2.625 / 2.75);
  return change * ((7.5625 * time) * time + 0.984375) + begin;
}
function bounceIn(time: number, begin: number, change: number, duration: number) {
  return change - bounceOut(duration - time, 0, change, duration) + begin;
}
function bounceInOut(time: number, begin: number, change: number, duration: number) {
  if (time < duration / 2) return bounceIn(time * 2, 0, change, duration) * 0.5 + begin;
  return bounceOut(time * 2 - duration, 0, change, duration) * 0.5 + change * 0.5 + begin;
}
/** Curve on the segment leaving a key; t is normalized to [0, 1]. */
export function ease(curve: Curve, t: number): number {
  if (curve === 'constant') return t >= 1 ? 1 : 0;
  if (curve === 'cubic-in') return cubicIn(t, 0, 1, 1);
  if (curve === 'cubic-out') return cubicOut(t, 0, 1, 1);
  if (curve === 'cubic-in-out') return cubicInOut(t, 0, 1, 1);
  if (curve === 'bounce-in') return bounceIn(t, 0, 1, 1);
  if (curve === 'bounce-out') return bounceOut(t, 0, 1, 1);
  if (curve === 'bounce-in-out') return bounceInOut(t, 0, 1, 1);
  return t;
}
