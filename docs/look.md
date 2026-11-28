# The look system

Tsubaki.3's report describes an image model trained with a style axis, a palette, a
locked character identity, a light rig, two-stage correctness-then-aesthetic
post-training, and a rubric evaluator. ORIGIN has no model, no weights and no
training, so this is the same list of *properties* implemented as parameters of a
deterministic renderer.

| Tsubaki property | What ORIGIN does instead |
| --- | --- |
| style LoRA / style axis | `shade` is a shading model: `photo`, `cel`, `manga`, `painterly`, `cg`, `flat`, `lineart`. The geometry never changes; only how light is quantised. |
| prompt weighting | `(tag:1.4)` weights become numbers: shot, temperature, contrast, saturation, detail, grain, fog, exposure. |
| colour palette control | three hex stops remap the image value through a gradient, so the frame gains one tonal identity while keeping its structure. |
| character consistency | a name hashes to hair, skin and outfit through HSL. The same name is the same person at every seed and in every scene. There is no face embedding because there is no encoder. |
| lighting coherence | one physical rig per story beat (golden hour, overcast, underwater, neon, studio, backlit, dramatic). Cel mode draws its key for the camera instead, the way animation does. |
| rubric evaluator + refinement | `rubric()` measures contrast, subject fill, edge energy, colourfulness, balance and exposure on the rendered buffer; values outside the preferred band get one correction pass, and the better frame is kept. |
| progressive resolution | not implemented: one resolution per request (`width`/`height`), rendered once and refined once. |

## HANAMI — the anime module

`module` is a named assembly of the parameters above, so one choice is one grade
rather than six sliders. Two grades ship:

| module | shading | finish |
| --- | --- | --- |
| `hanami` | cel, warm key / cool shadow split, drawn contour, chroma held in shadow | the Tsubaki.2 look: flat, saturated, readable |
| `hanami hq` | the same shading | the Tsubaki.3 finish: deeper contrast, detail floor 1.7 (the unsharp pass), three samples per axis up to 250k pixels |

Cel is drawn for the camera rather than lit by the rig, so the module skips the
shadow and occlusion rays entirely: it is the fastest path in the engine, not the
slowest. Framing is solved to fit the **subject** (objects a rule flagged), not
every object in the scene; scenery such as a desk is no longer allowed to drag
the camera back until the subject is a thumbnail.

## Honest limits

- This is a stylised 3D assembly, not an illustration model. Faces, hands and hair
  are geometry — spheres and rounded boxes welded by smooth union, with no cylinder
  left in the vocabulary — and a trained model's line quality and anatomy are out
  of reach. HANAMI grades the renderer; it is not a substitute for the adapter the
  pipeline trains, and `/api/generate` prefers that adapter whenever one is
  configured.
- The rubric is a small set of image statistics with hand-chosen preference curves.
  It is not a learned aesthetic model. It can prefer a well-exposed, well-balanced
  frame, and it cannot tell you the face is wrong.
- "Consistency" means parameter consistency: same name, same colours and build. It is
  not the same identity under a different pose, because there is no pose model.
- The palette is a value remap, not a per-material palette. It reduces material
  separation, by design; 42% of the original colour survives the mix.

## API

`POST /api/generate` takes an optional `look` object:

```json
{
  "description": "character, close up, golden hour",
  "look": {
    "module": "hanami-hq",
    "shade": "cel",
    "light": "golden hour",
    "character": "Mio",
    "expression": "smile",
    "palette": ["#2b1d3a", "#8b5cf6", "#f7e9ff"],
    "lens": "wide"
  },
  "width": 640, "height": 800, "seed": 11
}
```

The response adds `rubric` (six terms and a total, 0–1), `passes`, and `adjusted`
(what the correction pass changed, or that it was rejected).
