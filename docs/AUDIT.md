# ORIGIN — Repository Audit (Stage A)

Date: 2026-12-06 · Branch: `arena/6a64a9ea-origin` · Base: `49e16de` (merge of PR #2)
Method: read every source file in `origin/src` (~18,000 lines incl. tests/web),
inspected committed renders in `renders/`, ran `grep` dependency checks.
**No Rust toolchain exists in this sandbox** (rustup is only distributed from
`static.rust-lang.org`, which is unreachable here), so `cargo test` could not be
executed this session. Every claim below is from code reading and render
inspection, not from a test run. Geometry changes made this session were
validated with an independent Python mirror render (see `docs/RECONSTRUCTION.md`).

## 1. What the repository actually is

A Rust HTTP service (`origind`) + static web UI. Two largely disconnected halves:

| Half | Modules | Reality |
|---|---|---|
| Reasoning substrate (Gen 0/1 claims) | `l0` (term/check/eval/index/search/ledger/trace), `l1` quotient, `l2` evidence ledger, `l3` analogy/composition/abduction/refinement, `l4` weighted-tag language, `g` grounding encoder | Real, small, typed, tested code. **Not used by the image pipeline at all** (no `use crate::l0` in `construct/`). |
| Image pipeline (VISCERA as built) | `prompt` → `visual_graph` → `construct/{solve,figure,environment,curve,paint,render,evaluate,revise}` | A hand-authored 2-D vector construction engine. Deterministic, inspectable, honest about unknowns. This is what actually draws. |
| Support | `knowledge` attempt store, `adapters` (safetensors/LoRA inspection), `render`/`image`/`raster` editor ops, `service`/`state`/`net` | Attempt recording is wired to the API. Adapters parse/inspect only — correctly, no fake execution. `render`+`raster`+`geom` are a second, older image stack used by the editor routes, parallel to `construct/render.rs` (duplicated rasterisation paths). |

There is **no COU/RSA layer** in the code (`grep COU|RSA` → nothing). The
directive's Gen 0 vocabulary (COU, RSA) is not present; what exists is the
L0–L4 term substrate, which is a different (also legitimate) foundation.
`construct` abstractions (`figure`, `street`, `tree`, `vessel`) are plain
functions with ports — composable in practice, but not COUs with contracts
checked by L0.

## 2. Module classification

| Module | Verdict | Evidence |
|---|---|---|
| `l0/*` | **Valid infrastructure** | Typed terms, fuel-bounded eval, hash-chained ledger, exhaustive search. Keep. |
| `l1`, `l2`, `l3`, `l4`, `g` | Valid infrastructure, disconnected from VISCERA | Quotient/claims/reasoning/tagging work standalone; image pipeline never calls them. |
| `knowledge/store.rs` | Reusable foundation | Records attempts + knob vectors + violations; promotion is manual/versioned. This is the seed of Gen-1 acquisition for VISCERA. |
| `adapters/*` | Valid, correctly scoped | Safetensors header parse, LoRA rank/alpha/module mapping, compatibility report. No claim of execution. Keep as-is. |
| `prompt/*` | Incomplete architecture | Lexicon + nearest-noun binding works for covered words. Unknown words correctly become failing requirements. But: no `tiger`/`robe` nouns, no counts beyond plurals, pose is a single float. |
| `visual_graph/*` | Reusable foundation | Hierarchy + constraints + validation. Sound. |
| `construct/curve.rs` | Reusable foundation | Catmull-Rom→cubic, flattening, winding fill test, `tapered()` linear-width ribbons. The linear taper is a root cause of stick limbs (see D2). |
| `construct/paint.rs` | Misleading abstraction risk | `Rgb`/`Paint` = flat/linear/radial gradient + ink. Fine as a *primitive*, but the README's own warning applies: this is a colour utility, not an appearance architecture. No structure-aware shading (no cross-limb cylindrical shading, no strand-direction highlights). |
| `construct/figure.rs` | **Fundamentally incorrect in its limb/head/garment construction** (D2–D5) | Skeleton exists, but limbs are constant-taper ribbons + ellipse hands; shoe is an ellipse; every garment noun draws the same shirt shell. |
| `construct/environment.rs` | Incomplete, partly incorrect (D6) | Street perspective exists but near walls are blank triangles covering ~40% of frame; lamp glow discs radius 0.13·h; centre lane marks render as grey squares between the figure's legs. |
| `construct/render.rs` | Valid infrastructure | Supersampled scanline fill, painter's order, alpha compositing, coverage measurement. O(surfaces × covered px). |
| `construct/evaluate.rs` | Incomplete architecture (D7) | Requirements are real measurements with evidence — good. But anatomy check hardcodes biped counts (2 arms/2 legs/2 eyes) for *every* figure including creatures; no hand/foot/garment-cut/strand checks. |
| `construct/revise.rs` | Reusable foundation | Coordinate ascent on geometric controls with strict-improvement acceptance + `stuck_on`. Honest bounded loop. |
| `construct/solve.rs` | Defective routing (D1) | Routes every `is_figure()` subject (incl. `Category::Creature`) to the biped `figure::build`. A cat is drawn as a humanoid (proof: `renders/construct/cat.png`). |
| `service.rs`, `state.rs`, `net/` | Valid infrastructure | HTTP API, accounts, media, ledger-backed state. Keep operational. |
| `render/`, `raster/`, `geom.rs`, `image/` | Redundant second stack | Editor-side image ops duplicate `construct/render.rs` + `paint.rs` colour handling. Not dead (editor routes use it), but two rasterisers is a maintenance hazard. Not touched this session. |

## 3. Defect report (verified against committed renders)

- **D1 — Creatures are built as bipeds.** `solve.rs` sends `Category::Creature`
  to `figure::build`. `renders/construct/cat.png` shows a standing humanoid
  figure for a cat prompt. There is no quadruped body plan at all.
- **D2 — Limbs are sticks.** Arms = two `tapered()` ribbons (width linearly
  interpolated 0.27→0.12 units) + an elliptical hand. No muscle profile
  (deltoid/biceps/forearm bulge), no continuous contour across the elbow, hand
  is a detached ellipse. Legs are better (authored contour) but the shoe is an
  ellipse blob. Renders: arms/legs read as tubes with ball ends.
- **D3 — Face features misplaced.** Eye line at y=0.60 head-heights, brows at
  0.43–0.46 (too far above), sclera is a hexagon, iris small and centred →
  "googly eye" read at 640×480. Nose/mouth are token strokes.
- **D4 — Hair is a flat mass.** Back hair = one gradient contour; ponytail =
  3 overlapping ribbons that composite into a solid slab; highlights come only
  from the surface gradient, never from strand direction. Bangs = 3 blunt locks.
- **D5 — Every garment is the same shirt.** `coat/dress/robe(absent)/kimono/
  cloak/armor` all emit the identical hip-length shell (`garment.shirt`).
  Semantic change (robe vs shirt) does not change structure — directive §24
  violation. Folds: 4 short hem strokes, invisible at render scale.
- **D6 — Street composition defects.** Near walls fill the frame edges as blank
  perspective quads; lamp glow = concentric discs of radius 0.13·h (the two big
  circles in every street render); centre dashed lane renders *behind the
  figure's legs* as floating grey squares.
- **D7 — Evaluator cannot see structural failure.** `anatomy/{id}/limbs`
  requires exactly 2 `figure.arm.upper` + 2 `figure.leg` + 2 `figure.eye` for
  every figure subject. A correctly built quadruped would *fail* it. No
  requirement exists for hands, feet, garment cut, hair strands, quadruped
  anatomy, or umbrella translucency (umbrella is in the lexicon and in the
  directive's example prompt, and is silently ignored by both builder and
  evaluator).
- **D8 — Lexicon gaps.** No `tiger`, `lion`, `horse`, `deer`, `bear`, `rabbit`,
  `robe`. The directive's reference scene (girl + tiger + umbrella) cannot be
  expressed: tiger → unplaced word; umbrella → ignored accessory.
- **D9 — Benchmark is self-graded.** `tests/benchmark.rs` asserts roles and the
  engine's own requirements; the README table (19/19 etc.) measures
  self-consistency, not visual quality. The README does admit this ("nowhere
  near a diffusion model"), but the 0.80 aggregate assert still functions as a
  vanity gate.
- **D10 — Duplicated raster/colour stacks** (`construct/render+paint` vs
  `render+raster+image`). Two places to fix blending; editor and generator can
  disagree.

## 4. What is genuinely good and must be preserved

- Determinism + provenance everywhere; unknown words fail by name (no placeholder blobs).
- Ports as attachment frames (bow tied to `ponytail.root` is checked by measurement).
- Revision loop that changes *geometry* and reports `stuck_on` instead of faking success.
- `knowledge` attempt store with knob vectors and violations (the Gen-1 acquisition seed).
- Adapters that inspect LoRA/safetensors honestly without pretending to execute them.
- L0 substrate (typed terms, bounded eval, ledger) — the real Gen-0 foundation, even if
  the COU/RSA naming in the directive does not map onto it yet.

## 5. Reconstruction plan (this session executes Stages E–H partially, honestly)

1. **Anatomy module** (`construct/anatomy.rs`): variable-width limb outlines
   from width *profiles* (not linear taper), continuous hand/foot contours.
2. **Figure repair**: profile limbs, contour hands/feet, anatomically placed
   face, strand-direction hair highlights, garment cut selected by noun
   (shirt vs robe/coat/dress/kimono long shell + sash + wide sleeves),
   umbrella accessory with translucent canopy attached to the wrist port.
3. **Quadruped abstraction** (`construct/creature.rs`): spine/neck/head/leg/
   tail skeleton, species parameters (ear shape, tail, markings), tiger
   stripes as body-following ribbons, sitting pose variant. Routed from
   `solve.rs` by category; evaluator gets quadruped-specific requirements.
4. **Street repair**: smaller lamp glow, windows on near walls, lane marks
   offset from centre.
5. **Evaluator strengthening**: hand/foot presence, quadruped anatomy,
   umbrella presence+translucency, garment-cut presence.
6. **Benchmark**: new cases (tiger, robe girl, umbrella girl) asserting
   structural roles; existing cases unchanged in intent.
7. **Docs**: this audit, `VISCERA-RESEARCH.md` (Stage D), `RECONSTRUCTION.md`
   (Stage H report with honest capability marks).

Explicitly **not** claimed: photorealism, painterly quality, learned anatomy,
Gen-2/Gen-3 anything. The output remains stylised vector construction — but
with coherent silhouettes, correct body plans per category, and semantic
changes that actually change structure.
