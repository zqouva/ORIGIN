# The look system

Tsubaki.3's report describes an image model trained with a style axis, a palette, a
locked character identity, a light rig, two-stage correctness-then-aesthetic
post-training, and a rubric evaluator. ORIGIN has no model, no weights and no
training, so this is the same list of *properties* implemented as parameters of a
deterministic generator.

**Where these parameters go now.** The look object is compiled by
`server/rust/src/prompt.rs` into the description suffix
(`;shade=…;expr=…;charhair=…;pal=…;module=…`), and the Generation 2 engine
(`server/cpp/gen2/`) consumes that suffix directly:

| look key | reaches Gen 2 as |
|---|---|
| `shade` | the paint model per sheet (`cel`, `cg`, `photo`, `flat`, `lineart`, `manga`) |
| `palette` | a three-stop luminance remap at 55% strength, applied in the grade |
| `character` | the identity record: hair, skin and outfit, hashed from the name |
| `light` | a token that selects the rig (tint, ambient, rim, direction) |
| `expression` | the facial rig's openness and mouth curve |
| `lens` | parsed, **not applied**: Gen 2 has no lens to distort, and faking it would be a post-filter, not a camera |
| `module` | parsed, **not applied**: the HANAMI grades were properties of the deleted 3D renderer |

That table is the honest state. A key that is parsed and ignored is listed as
ignored rather than quietly dropped.

| Tsubaki property | What ORIGIN does instead |
| --- | --- |
| style LoRA / style axis | `shade` is a shading model: `photo`, `cel`, `manga`, `painterly`, `cg`, `flat`, `lineart`. The geometry never changes; only how light is quantised. |
| prompt weighting | `(tag:1.4)` weights become numbers: shot, temperature, contrast, saturation, detail, grain, fog, exposure. |
| colour palette control | three hex stops remap the image value through a gradient, so the frame gains one tonal identity while keeping its structure. |
| character consistency | a name hashes to hair, skin and outfit through HSL. The same name is the same person at every seed and in every scene. There is no face embedding because there is no encoder. |
| lighting coherence | one physical rig per story beat (golden hour, overcast, underwater, neon, studio, backlit, dramatic). Cel mode draws its key for the camera instead, the way animation does. |
| rubric evaluator + refinement | `rubric()` measures contrast, subject fill, edge energy, colourfulness, balance and exposure on the rendered buffer; values outside the preferred band get one correction pass, and the better frame is kept. |
| progressive resolution | not implemented as a pyramid: a request is one resolution, rendered once and refined once. Gen 2 is resolution-*independent* (geometry is in normalized units), but it does not add detail at higher resolution — it samples the same construction more finely. |

## HANAMI — retired

`hanami` and `hanami hq` were grades of the 3D scene renderer: a cel path that
drew its key "for the camera" and skipped shadow and occlusion rays. That
renderer no longer exists, so the module is parsed and not applied. The two
grades it encoded are now properties of the sheet stack instead: `shade=cel` for
the shading, `expr` for the face, `charhair/skin/outfit` for the identity, and
the `pal` remap for the grade.

The equivalent of `hanami hq` in Gen 2 is not a flag but a render: cel sheets
with a larger `κ` (softer terminator), a heavier contour, and a deeper palette
remap. Which is to say: the grade is now three parameters a caller can see,
rather than a name that hides them.

## Honest limits

- This is a stack of flat 2D sheets, not an illustration model. Faces, hands and
  hair are distance fields composited in paint order, and a trained model's line
  quality, texture and anatomy are out of reach. The look parameters grade that
  construction; they are not a substitute for the adapter the pipeline trains, and
  `/api/generate` prefers that adapter whenever one is configured.
- The rubric is a small set of image statistics with hand-chosen preference curves.
  It is not a learned aesthetic model. It can prefer a well-exposed, well-balanced
  frame, and it cannot tell you the face is wrong.
- "Consistency" means parameter consistency: same name, same colours, same rig. In
  Gen 2 the rig does have joint angles, so a posed identity is the same *record*;
  it is still not a face embedding, and a turn of the head is a different
  construction.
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
