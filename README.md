# ORIGIN

ORIGIN takes a description and constructs an image in two-dimensional image space.
No neural weights, no diffusion, no GAN, no 3-D scene, no external image API, no
finished-image library, and no per-noun template.

A prompt does not select a drawing. It becomes a semantic graph, the graph is
*solved* into surfaces through reusable construction abstractions, the surfaces are
rasterised, the raster is evaluated against the description, and failing
requirements are repaired by changing the construction.

```
prompt ─▶ visual graph ─▶ solve ─▶ Scene ─▶ render ─▶ Raster
                             │                             │
                             │                             ▼
                             │                        evaluate ─▶ requirements
                             └──── revise (controls) ◀────────────┘
```

## What exists, and what each part actually does

| module | input | output | mechanism |
|---|---|---|---|
| `src/prompt` | prose | `SemanticIntent` (subjects, parts, attributes, relations, framing, style) | clause parsing, a noun/attribute lexicon, ownership resolution |
| `src/visual_graph` | intent | entities with parent links, depth, ports, checkable constraints | hierarchy build + validation |
| `src/construct/solve.rs` | graph + frame | `Scene` + `Controls` | picks an abstraction per entity, sizes its cell, places its ports |
| `src/construct/curve.rs` | landmarks | cubic paths, ribbons, offsets | Catmull-Rom → cubic Bézier, flattening, non-zero fill test |
| `src/construct/figure.rs` | subject + cell | ~40 surfaces | skeleton solve → torso/limb/head contours, hair, cloth, bow |
| `src/construct/environment.rs` | scene intent | street, sky, rain, trees, props | perspective construction to a vanishing point, seeded rewriting, revolved profiles |
| `src/construct/render.rs` | surfaces | `Raster` | supersampled scanline fill, painter's order, per-surface gradients, ink, vignette |
| `src/construct/evaluate.rs` | scene + raster + intent | `Requirement[]` | geometric predicates and raster measurements with evidence |
| `src/construct/revise.rs` | requirements | `Trace` | coordinate ascent over geometric controls, strict-improvement acceptance |

### Surfaces, not level sets

A `Surface` is a closed cubic path with paint. Nothing solid exists underneath it,
so a silhouette is exactly the curve that was authored. That is the whole reason a
jawline can be a jawline: a signed-distance field can only express the boundary of
a union of solids, so a field-first renderer can only ever produce blobs.

```rust
pub struct Surface {
    pub group: String,   // the semantic entity it belongs to
    pub role: String,    // what part of the construction produced it
    pub path: Path,      // closed cubics, in pixels
    pub layer: i32,      // painter's order
    pub paint: Paint,    // fill + gradient/radial field + outline + shadow
}
```

### Ports, not rectangles

An abstraction publishes named attachment frames. A bow attaches to
`ponytail.tie`; hair attaches to `crown`; a sleeve rides `shoulder.r`. When the
head moves, the bow moves, because it was placed relative to a frame that the head
published — not relative to "a head-sized box".

```rust
pub struct Port { pub at: Pt, pub dir: f32, pub scale: f32 }
```

### Several representations, chosen by the kind of structure

* **Cubic contours** for silhouettes with high curvature: jaw, hem, hair mass.
* **Tapered ribbons** along a spine for limbs, locks, folds, rain, branches.
* **Repetition systems** for windows, skyline blocks, tree branching (a seeded
  rewriting rule, not a fixed branch list).
* **Revolved profiles** for vessels: one silhouette mirrored about an axis.
* **Slabs / masses** for furniture and buildings: a horizontal top plane plus legs.

The figure is a different representation from a tree, which is different from a
street. Forcing all three through one primitive is what produced the earlier
result.

## What the previous implementation got wrong

The engine that this replaced (`src/synthesis`, `src/composition`, ~9.8k lines)
built every part as a generalised cylinder — a spine with a width profile — unioned
those cylinders into a scalar field, and took the zero level set with marching
squares. Everything followed from that decision:

1. **Silhouettes were unions of tubes.** A torso was three capsules; a head was an
   ellipse. No path could express a jaw, a hem, or the negative space under an arm.
2. **Anatomy was a preset.** A noun table selected `biped`, and `biped` emitted a
   fixed body plan. Semantics could scale it, never change it.
3. **Appearance could not fix structure.** Seven evaluators scored the painted
   frame, but the revision knobs moved widths and angles inside a field that
   re-unioned to nearly the same shape, so nine of ten benchmark prompts "passed"
   on the first evaluation and the loop was decoration.
4. **The frame was a rectangle of entities.** Composition searched placements for
   boxes, not for a construction whose parts constrain each other.
5. **Evaluation was not connected to the request.** A coverage score cannot tell
   whether the requested ponytail exists.

## Evaluation is a list of measurements

Every requirement is derived from the prompt and carries the number that decided
it, where it came from, and the clause that produced it:

```
hair/char-1/ponytail    a gathered tail        tail 146 px long, root Some(Pt { x: 224.0, y: 76.3 })
hair/char-1/tail-distinct  reads clear of the torso   0% of the tail overlaps the torso bbox
accessory/char-1/bow    a tied bow with two lobes   2 lobes, 11x12 px
garment/char-1/covers   the garment covers the torso 100% of the torso is inside the garment contour
lexicon/hypercube       every noun is represented    the lexicon has no binding for this word
```

A word the lexicon does not know becomes a **failing** requirement that names the
word. An entity with no abstraction becomes a failing requirement that names the
entity, and no placeholder shape is drawn. Nothing is silently dropped, and no
score is invented: `grade` is satisfied requirements over total requirements, and
that is all it is.

## Revision changes geometry

`revise` looks for the first failing requirement that has a repair, applies the
repair to a geometric control (`ponytail_length`, `looseness`, `arm_lift_r`,
`bow_scale`, `size`, `lean`, …), rebuilds the frame, re-renders and re-evaluates.
A change is kept only if the number of satisfied requirements rises, or stays equal
while the measured error falls. When no repair exists for a failure, the loop stops
and reports `stuck_on` — a bounded, inspectable failure instead of an unbounded
search pretending to be optimisation.

## API

`POST /api/generate` — `{ description, width, height, seed, rounds }` returns the
PNG (base64), the intent, the graph, the construction (`surfaces`, `roles`,
`ports`, `controls`), the full `evaluation`, and the revision `trace`.

`GET /api/health` — engines, abstractions and the reasoning-substrate manifest.
`POST /api/intent` — the same construction without recording an attempt.
`GET /api/knowledge` — recorded attempts, promoted versions, chain verification.

## Benchmark

Ten descriptions, 640×480, three revision rounds, debug build. The table is what
`cargo test --test benchmark -- --nocapture` prints.

| case | surfaces | requirements met | ms | unmet |
|---|---:|---:|---:|---|
| girl (ponytail, bow, loose shirt, rainy street at night) | 647 | 19/19 | 525 | — |
| girl_loose | 232 | 9/9 | 454 | — |
| girl_shirt | 232 | 10/10 | 434 | — |
| street_night | 634 | 2/2 | 401 | — |
| street_dry | 238 | 1/1 | 390 | — |
| tree | 209 | 1/1 | 322 | — |
| tree_bare | 209 | 1/1 | 345 | — |
| mug on a desk | 198 | 1/1 | 419 | — |
| tower | 251 | 2/2 | 392 | — |
| unknown ("hypercube") | 219 | 1/2 | 392 | `lexicon/hypercube` |

The last row is the intended failure: an unknown noun is reported by name and
nothing is drawn in its place.

## Known limitations

* **Quality.** These are stylised vector constructions. They are legible and
  semantically checkable; they are nowhere near a diffusion model, and this is not
  a claim that they are.
* **One figure abstraction.** A crowd is instanced bodies with no interaction
  between them; there is no second body plan for a non-human creature.
* **Faces.** A few curves: two eyes, brows, a nose shadow, a mouth. No expression
  control, no profile view, no age.
* **Cloth.** No simulation. The shell is an offset of the body with a hem, and the
  folds are strokes at authored anchors (shoulder, hem, waist).
* **Occlusion** is painter's order over surfaces, not depth-tested geometry.
  A part behind another is behind it because it was emitted on a lower layer.
* **Lighting** is one gradient per surface plus a contact shadow. There is no
  shadow cast from one body part onto another, and no light transport.
* **Revision** can only repair what it has a rule for. Missing abstractions stop
  it, and it says so.
* **Knowledge is authored.** Proportions, the lexicon, and the abstraction set are
  priors written by hand and labelled with a version. Nothing in this engine was
  learned from data, and the store records measurements; it does not invent rules.
* **Performance** is O(surfaces × covered pixels). 640×480 is ~0.3–0.5 s in a debug
  build; larger frames and rain are the expensive cases.

## Layout

```
origin/src/
  construct/   curve · paint · figure · environment · solve · render · evaluate · revise
  prompt/      parse · tags · relations · normalize · semantic
  visual_graph/ entity · relationship · constraints · validation
  knowledge/   attempt store, versioned promotion, provenance
  adapters/    Safetensors/LoRA inspection (measurement only, never execution)
  render/      image operators for the editor (stylize, expand)
  net/ image/ util/ service.rs state.rs
```

`cargo test` runs 140 unit tests, 11 architectural requirements and the benchmark
suite.
