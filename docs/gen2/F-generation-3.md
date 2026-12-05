# F — Generation 3 specification: animation, editing, identity, studio

Generation 3 is not a second generator. It is the same sheet stack with four
additions: **time**, **regions**, **identity over time**, and **analysis of
existing images**. If any of those needs a different representation, the design
has failed the "one visual intelligence" requirement.

Status: the animation *mechanism* is prototyped (rig phase in `gen2`, tested);
everything else here is specified.

---

## 1. Why animation is the natural test of the architecture

A diffusion model generates images independently. Animating with one means
either conditioning each frame on the last (drift accumulates) or blending
frames (structure dissolves). Neither is how animation is made.

In production, a cut is: **原画** (keys) → **中割** (in-betweens drawn on arcs,
spaced by a **timing chart**) → **動画検査** (continuity check). The in-between is
a *drawing*, made in the drawing's own parameter space. That is exactly what a
parametric stack provides for free.

## 2. The animation model

```
Shot     := { rig, keys[], chart, camera, background, effects }
Key      := { t, pose, expression, props, light }
Pose     := joint angles + spine curve + head turn + hand shape
chart    := list of (t, spacing)    // タイムシート: which frames are on twos, threes…
Frame(t) := build(rig, interpolate(keys, chart, t), …)
```

**Interpolation is in rig space, never in pixel space:**

```
θ(t) = CatmullRom(θ_key ; t)                  arcs, not straight lines
s(t) = chart(t)                                non-uniform spacing
```

Two consequences that separate this from frame interpolation:

1. **Volume is preserved.** A head turning is a rotation of a parameter; the
   distance field is rebuilt, so the face does not smear.
2. **Timing is authored.** On twos, on threes, a held key, a snap — the chart is
   data, not a frame rate.

`build()` is already a pure function of `Request`, so a frame is
`build(request with pose t)`. The prototype uses `sin(2π t)` for sway and blink;
the production version swaps that for keyed channels. No change to the
rasteriser.

**What must be added:** a key store, a channel interpolator (Catmull-Rom with
per-channel tension), a chart evaluator, and a pose→request lowering. All are
small; none touch the field algebra.

## 3. Editing: region-aware reconstruction

An edit is a **sheet-level operation**, not a pixel operation:

```
edit(frame, region, instruction):
  1. hit  = sheets whose bbox ∩ region ≠ ∅
  2. plan = apply instruction to hit's parameters (pose, colour, size, order)
  3. re-render hit ∪ {sheets whose paint depends on hit}
  4. everything else is copied bit-identically
```

Because the engine is deterministic and sheets are bbox-clipped, step 4 is exact:
`qtest` already enforces the same invariant for canvas expansion (0 changed
channels inside the locked footprint).

| operation | mechanism | honesty |
|---|---|---|
| inpaint | add/remove sheets inside the region | exact outside the region |
| outpaint | extend the background grammar into new canvas; quilt only if the grammar cannot | exact lock on the original footprint |
| recolour | change a sheet's paint parameters | exact |
| restyle | change `shade` / paint kind for all sheets | global by definition |
| repose | change joint angles | the only operation that can change the silhouette |
| "make her older" | **no sheet exists** | must be refused or routed to the contract, not faked |

That last row is the discipline: an edit that does not map to a parameter is
reported as unsupported. It is the difference between a tool and a demo.

## 4. Reference-guided generation and identity

A reference image is analysed into **attributes**, never into pixels:

```
analyse(ref) → { palette (k-means in Lab),
                 line_weight (edge width distribution),
                 value_structure (histogram quantiles),
                 proportions (head/body ratio if a figure is detected),
                 κ defaults (shading softness) }
```

These become sheet parameters. It is honest to call this *attribute transfer*;
it is not identity preservation, because nothing in the pipeline knows what a
face is.

**Identity over time** is a record, not a redraw:

```
Identity := { name, hash, palette{hair,skin,outfit}, rig_id, proportions,
              expression_set, prop_set, style_id }
```

The same record applied to any pose yields the same character. Drift is
impossible by construction, which is the one axis where this approach is
*stronger* than a sampler. The weakness must be stated: the character is only as
expressive as the rig's joint set.

## 5. The studio

| capability | mechanism | status |
|---|---|---|
| character sheet | one identity × N poses, laid out on a grid | spec — the rig already supports it |
| expression sheet | `expr` channel × N | spec |
| turnaround | rotate the rig's head-turn and body-yaw parameters | spec (needs a yaw parameter, not a 3D rotation) |
| colour breakdown | render with `shade=flat` per sheet, one sheet per layer | spec |
| line-art pass | `shade=lineart` (ink only) | **built** (`lineart` paint path) |
| lighting study | same stack, different `temp`/key angle | **built** |
| pose mannequin | the body sheets without clothing | spec (a build flag) |
| brush creation | save a `Paint` + `κ` + ink width as a named style record | spec |
| style analysis | the `analyse()` of §4 | spec |

## 6. Continuity checking (動画検査)

Automatable checks on a shot, all from stack + frames:

```
registration   : a chosen anchor (head centre) must not jump > ε between frames
volume         : sheet area must vary smoothly (|Δarea| < band)
line count     : ink length per sheet must not oscillate
identity       : palette hash must be constant across the shot
silhouette     : the body mask's area/perimeter ratio must stay in band
prop continuity: a prop present at t and t+2 must be present at t+1
```

These are exactly the checks a 動画検査 does by flipping paper. They are cheap,
deterministic, and they catch the failure this architecture is most likely to
produce: a parameter that jumps because a key was mis-specified.

## 7. Dialogue and mouth shapes

Mouth shapes are a small enum (A/I/U/E/O/closed) mapped to a mouth-sheet
parameter set. Timing comes from a phoneme track. This is traditional lip-sync
and it is exact, not generated — a genuine advantage over a model that invents
mouths.

## 8. What Gen 3 must not become

- A separate neural video model. If frames come from a different engine, the
  "one visual intelligence" requirement is broken.
- A frame-interpolation tool. Blending is explicitly rejected as a solution
  (`D` §11, `A` §7).
- A collection of unrelated tools sharing a menu. Every operation above is a
  transformation of the same `Scene` type; if one is not, it does not belong.

## 9. Dependencies on Gen 2 work

Gen 3 is blocked on four Gen 2 items, in order:

1. **Key/pose store** (small) — unlocks §2.
2. **Sheet hit-testing and dirty-region re-render** (small) — unlocks §3.
3. **`analyse()`** (medium) — unlocks §4 and the style tools.
4. **A real verifier** (large) — unlocks continuity confidence and everything in
   `G`.

Only (4) is research. The rest is engineering.
