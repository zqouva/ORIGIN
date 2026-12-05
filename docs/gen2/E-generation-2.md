# E — Generation 2 specification (implemented)

This is the design of the engine that now occupies `server/cpp/gen2/` and
implements `origin_generate`. It describes what the code does, in the order the
code does it, and ends with the limits that are visible from outside.

## 1. Files

| file | lines | responsibility |
|---|---|---|
| `gen2.h` | ~220 | the model: `V2`, `Rgb`, `Mask`, `Paint`, `Sheet`, `Light`, `Scene`, `Request`, `Metrics`, `Image`, `Induction` |
| `gen2_field.cpp` | ~560 | distance algebra, bounds, paint models, the sheet rasteriser, frame metrics |
| `gen2_scene.cpp` | ~1080 | the composition grammar (backgrounds, figure, still life), parsing, refinement, the C ABI |
| `gen2_induce.cpp` | ~170 | mask induction (greedy cover + coordinate descent) |
| `gen2_main.cpp` | ~80 | CLI renderer (writes PNG) |
| `gen2_tests.cpp` | ~200 | 31 invariants |

The build (`server/rust/build.rs`) compiles these as C++20 alongside the C++17
`origin_core.cpp` into one static archive.

## 2. Coordinate and unit conventions

- Pixels, origin top-left, +y down. Nothing is stored in normalized space; every
  dimension is derived from `W`, `H` at build time.
- `px = H / 800` is the resolution scale for *stroke* quantities (ink width,
  feather, inflate). Geometry scales with `H`; strokes scale with the same
  factor, which is why a 2× render downsamples to the 1× render within 2.56/255.
- The figure uses **head units**: `u = fh / 6.6`, where
  `fh = H · (0.62 + 1.25 · shot01^1.6)`. One number sets the crop.

## 3. Evaluation

`Mask::sdf(V2)` walks the program tree recursively; depth is bounded by
construction (guarded at 96). Every primitive is a closed-form distance:

```
disk        |p−c| − r
ellipse     (|(p−c)/r| − 1) · min(rx,ry)                     (approximation)
box         |max(q,0)| + min(max(q),0) − k ,  q = |p−c| − (h−k)
capsule     |p−a − t(b−a)| − mix(r₀,r₁,t) ,  t = clamp(⟨p−a,b−a⟩/|b−a|²)
polygon     min segment distance, sign from the crossing test
halfplane   ⟨p−a, n̂⟩ ,  n̂ = perp(b−a)/|…|      (negative one side)
union       min · intersection max · difference max(a,−b)
smooth-u    mix(b,a,h) − k·h·(1−h) ,  h = clamp(½+½(b−a)/k)
```

`bounds()` returns a conservative AABB, or `false` for unbounded masks
(half-planes), in which case the rasteriser uses the whole canvas. Bounds are
what keeps a 40-sheet frame affordable.

## 4. Rasterisation

Per sheet, per pixel in the clipped bbox:

```
d      = sdf(p)
cov    = clamp(½ − d/δ, 0, 1)          δ = max(0.75, 1 + feather/2)
ink    = 1 − smoothstep(w/2, w/2+1, |d|)          if w > 0
g      = (d[x+1]−d[x−1], d[y+1]−d[y−1])          from the sampled buffer
colour = paint(p, d, g, κ, light)
out    = blend(out, inkCol, ink·0.92·α)            ink on both sides of the edge
out    = blend(out, colour, cov·α, β)              if cov > 0
```

Three details that matter:

1. **The gradient comes from the sampled buffer, not from extra SDF calls.**
   Five evaluations per pixel would be the naive way to get a normal; one
   evaluation plus a neighbour difference is five times cheaper and is exactly
   the field at this sampling rate.
2. **Ink is composited before the coverage test**, so a contour is not clipped to
   the inside of its own shape (the common cause of "half-width" outlines).
3. **The buffer is bbox-local**, so paint is never evaluated outside a sheet.

## 5. Paint models

| kind | formula | used for |
|---|---|---|
| `Flat` | `c₀` | graphic shapes, silhouettes |
| `Ramp` | 3-stop gradient along a direction: `u<½ ? mix(c₀,c₁,2u) : mix(c₁,c₂,2u−1)` | skies, floors, hair, bottles |
| `Cel` | distance-transform normal (§4 of `D`), quantised into 2–3 bands, cool shadow tint, rim term | skin, cloth, props |
| `Hatch` | `u = ⟨p,d̂⟩/s + 0.18·noise`; coverage from `|frac(u)−½|` | rain, grain, hair sheen |
| `Tone` | rotated 45° screen, dot radius `√(tone/π)` so *area = tone* | manga (paint kind present; not yet wired to a style) |
| `Glow` | `c₀·(1 − |p−o|/r)^k` | lamps, moon, light pools |
| `Noise` | value noise, optional threshold | paper, snow, stars |
| `Grid` | repeating aperture field with per-cell hash | windows: a facade costs two numbers |

`Cel` has a `smooth` flag: `false` quantises (cel), `true` is continuous
(`cg`/`photo`).

## 6. Composition grammar

```
frame    := background subject? prop* effect*
```

**Backgrounds** (`bg_studio`, `bg_bedroom`, `bg_street`). Each builds a value
structure, a horizon, and two or three placed props. `street` adds a seeded
skyline with a window grid, a converging dashed centre line, a streetlight with
a light pool, and rain as a field. Selection: `street` → street, `bedroom` →
bedroom, `desk`/`studio` → studio, `rain` → night street, else studio.

**Figure** (`add_figure`). A forward-kinematics rig in head units:

```
head 0.60u   neck 1.12u   shoulder 1.54u   chest 2.00u
waist 2.67u  hip 3.04u    knee 4.76u       ankle 6.42u
head radii 0.45u × 0.55u   shoulder half-width 0.62u
```

with `sway`, `tilt`, `swing` driven by `sin(2π·frame/frames)`. Sheets, in paint
order: back hair → body (one welded silhouette) → top → skirt → sleeves → boots →
head → face (eyes/iris/pupil/highlight/lashes/brows/nose/mouth/blush) → hair cap
and fringe → sheen → optional ribbon.

**Still life** (`add_still_life`): table, contact shadow, then mug / bottle /
lamp. Used only when a prop token is present, so a landscape is not given a
table.

**Effects**: contact shadow (multiply), light shaft (add), rain (add), glow.

## 7. Conditioning and the contract

Implemented today: the existing `prompt.rs` description string, parsed into
tokens (`name*weight`) and a key/value art direction
(`shot, temp, contrast, sat, detail, grain, fog, exposure, shade, expr, lens,
module, pal, charhair, charskin, charoutfit`).

- **Tokens** select sheets.
- **`shot`** scales the rig and crops.
- **`temp`** sets the key tint and the shadow hue (warm key / cool shadow).
- **`shade`** selects the paint model per sheet (`cel`, `cg`, `photo`, `flat`,
  `lineart`, `manga`, `painterly`).
- **`expr`** moves the facial rig.
- **`pal`** is a three-stop luminance remap at 55% strength.
- **`charhair/skin/outfit`** are the identity record; the same hexes are the same
  character.
- **`grain/fog/contrast/sat/exposure`** are the grade.

Not implemented: the claim-bearing contract of `D` §7. The four global
predicates (`coverage`, `balance`, `contrast`, `edge`) are measured and used by
`refine`; per-claim predicates are specified and not built. Every token that is
not in the lexicon reaches the scene builder and is ignored — the client already
reports unknown tags, and the engine adds nothing to that lie.

## 8. Verification-guided composition

`refine(scene, req, budget)` renders at 240 px on the long edge and scores:

```
score = 0.42·cover + 0.22·balance + 0.21·contrast + 0.15·edge
cover = clamp(1 − |coverage − 0.26| / 0.26, 0, 1)      (subject share of frame)
edge  = clamp(1 − |edge − 0.45| / 0.45, 0, 1)
```

Coordinate descent over `pan` (±0.05), `shot` (±0.06) and the key-light angle
(±0.28 rad), two rounds, 13 renders. The full-resolution frame is rendered once,
after the best composition is chosen. On a 640×800 portrait this is ~0.9 s total
including the search; without search it is ~0.35 s.

The score is a **floor, not an objective** (`D` §10): it can be satisfied by a
bad frame. Its job is to stop the obvious failures (subject too small, frame
unbalanced, light behind the figure) before a human sees them.

## 9. Memory and metrics

`VisualMemory` in the sense of `D` §9 is **not** implemented; there is no
persistent store yet. What exists is the in-process stack and the metrics report:
`sheets`, `nodes`, `lights`, `coverage`, `balance`, `contrast`, `edge`,
`colorfulness`, `contract`, `refine_steps`. Those are what the benchmark in `J`
would log.

## 10. Animation frames

`frame`/`frame_count` advance the rig phase. This is **parameter interpolation**,
not frame blending: joint angles, sway and blink are functions of the phase, so
each frame is an independent construction of the same character. The invariant
test asserts that frames differ (6.3% of channels between frames 0 and 2) but not
wildly. This is the mechanism Gen 3 extends (`F` §2); it is not yet a full
in-between system (no timing charts, no keyframe store).

## 11. Performance and cost

Measured on this workspace (single core, `-O3`, no GPU):

| frame | sheets | nodes | time |
|---|---|---|---|
| 640×800 portrait, 13-step refine | 32 | 154 | ~0.9 s |
| 640×800 street | 27 | 27 | ~0.5 s |
| 640×800 still life, 13-step refine | 11 | 49 | ~0.4 s |

Complexity is `O(Σ_sheets bbox_pixels · nodes · paint_cost)`. Memory is one
`f32` distance buffer per sheet bbox plus the frame (`3·f32` per pixel). A 4K
frame is ~100 MB of linear RGB and is the practical limit; the ABI caps at 4096.

## 12. Limits visible from outside

1. **It looks like clean flat vector art.** That is the honest description. It is
   not an illustration model.
2. **The lexicon is small.** Unknown concepts fall back to a generic composition.
3. **Texture is absent.** No fur, no fabric weave, no painterly brush.
4. **Anatomy is stiff.** The rig is proportional, not posed; there is no spine
   curve or weight shift.
5. **Occlusion is per-sheet.** A hand can pass through a sleeve because there is
   no depth, only paint order.
6. **The verifier is weak.** Four global statistics, no semantics.
7. **No memory.** Nothing survives the process.

Each of these is a work item in `K-roadmap.md`, not a hidden caveat.
