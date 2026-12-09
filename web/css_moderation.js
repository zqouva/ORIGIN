// @author: zqouva/makellik/sacredludt/anthropophagomania
// @description: profile css image submission & moderation (no nudity, racist words, or gore)
// @purpose: only allow approved images in custom profile css
// @timestamp: 2026-12-08

// [`css_image_moderation`]
const BLOCKED_TERMS = ["gore", "nsfw", "nude", "nudity", "slur"];

export function moderateCssImage({ url, label = "", skinRatio = 0.0, goreRedRatio = 0.0 }) {
  const text = `${url} ${label}`.toLowerCase();
  for (const term of BLOCKED_TERMS) {
    if (text.includes(term)) {
      return { approved: false, reason: `blocked term: ${term}` };
    }
  }
  if (skinRatio > 0.68) {
    return { approved: false, reason: "flagged for potential nudity" };
  }
  if (goreRedRatio > 0.55) {
    return { approved: false, reason: "flagged for potential heavy gore" };
  }
  return { approved: true, approvedUrl: url };
}
