# ORIGIN

A native, non-neural image-synthesis architecture, being rebuilt in stages.

No pretrained weights. No diffusion, no DiT, no neural inference, no gradient
training. No 3-D scene. The image is constructed in image space from a semantic
reading of the prompt.

The interface in `web/` is unchanged.

## Where the project actually is

The pipeline is a chain of typed stages. A stage exists only when its module
exists, compiles, and has tests.

```
PromptInput → SemanticIntent → VisualIntentGraph → CompositionPlan
   → StructuralRepresentation → AppearanceRepresentation
   → CandidateImage → EvaluationReport → RefinedCandidate → RasterOutput
```

| stage | type | module | status |
|---|---|---|---|
| prompt | `prompt::SemanticIntent` | `src/prompt/` | built, tested |
| visual graph | `visual_graph::VisualGraph` | `src/visual_graph/` | built, tested |
| composition | `composition::CompositionPlan` | `src/composition/` | built, tested |
| structure | `synthesis::structure` | — | not built |
| appearance | `synthesis::appearance` | — | not built |
| refinement | `synthesis::refinement` | — | not built |
| raster | `raster::Canvas` | `src/raster/` | buffers built; composite not built |

`POST /api/intent` returns the first three stages for any prompt, including the
validator's findings and the ranking of the layouts the planner rejected. That
route is the evidence: the architecture's own intermediate representations, not
a description of them.

```sh
curl -s localhost:8080/api/intent \
  -H 'content-type: application/json' \
  -d '{"prompt":"brown-skinned anime girl, long hair in a high ponytail, large red bow, city street at dusk, dynamic pose"}'
```

## Why the previous renderer was not the answer

`src/render/mod.rs` composed a frame by looking up a **template per subject
word** and stamping fixed ellipses at fixed coordinates
(`build_parts`, currently lines 596–744), then shading them as height fields.
A prompt could choose a template; it could not describe a subject it did not
already have, and no property of a prompt changed the structure of the drawing
in more than a numeric nudge.

Then `src/render/mat2d.rs` added materials — ceramic, wood, skin, hair, fabric,
metal — with bump normals, contact occlusion, GGX-shaped highlights, bloom and
depth of field. That is a *shading* subsystem. Shading a fixed ellipse better
does not make an image generator; it makes a better-looking ellipse. It is
scheduled for deletion, not defended.

## The pipeline, stage by stage

**prompt** — `tags::read` binds each property word to the nearest noun in its
clause, so `long hair in a high ponytail with a large red bow` yields three
separate bindings rather than five properties on one subject. `relations`
reads prepositions and verbs into typed relations, and a preposition points at
the *head* of its noun phrase (`in a city street` names the street).
`normalize` collapses to one value per key and **records contradictions**.
Words the lexicon does not know are reported as `unplaced`; coverage is computed
from them, never asserted.

**visual_graph** — entities, typed links, and checkable constraints, each with
the clause or rule that produced it. The graph adds the anatomy the prompt
implies (a figure always has a head and a torso, because a bow has to attach to
something) and marks it `implied`. `validate` rejects a graph structurally —
dangling constraints, parent cycles, self-parents — without rendering anything.

**composition** — placements in image space, a coverage order, and a ranked
focal list. The planner generates three candidate layouts, scores each on four
separately reported criteria, and keeps the best. No camera, no perspective
matrix.

## What is scheduled for removal, and when

| file | reason | when |
|---|---|---|
| `src/render/mat2d.rs` | a shader collection, not an image architecture | stage 3, in the same change that points `/api/generate` at structure synthesis |
| `src/render/mod.rs` `build_parts`/`compose_frame`/`judge` | per-word ellipse templates; a global rubric with invented weights | stage 3 |
| `src/ctt/` | an unrelated interpreter with its own rasteriser; no stage of this architecture calls it | **removed** (recoverable at the checkpoint tag) |

`stylize` and `expand` in `src/render/mod.rs` operate on an image they are given
rather than generating one, so they are appearance operators and move into
`synthesis/appearance/` when that stage exists.

## Honest limitations

* No image is produced by the new pipeline yet. `/api/generate` still serves the
  old renderer and says so (`engine: "renderer"`); `/api/intent` produces no
  pixels and says so.
* The lexicon is a hand-written table of ~85 nouns and ~150 property words. A
  prompt outside it degrades to `unplaced` words, and the coverage number in the
  response falls — that is the measurement, not a failure mode to hide.
* The proportional grammar in `visual_graph::child_region` is a placeholder: it
  knows where a ponytail and a bow sit relative to a head, and nothing about
  anatomy, cloth or pose. It is measured by how often the constraints it
  generates are unsatisfiable, and replaced at stage 6.
* Quality comparable to a trained diffusion model is **not** claimed and is not
  currently reachable by this code. That is the research target, not a result.

## The reasoning substrate

`src/l0`–`src/l4` and `src/g` predate the image work and are retained as the
project's reasoning and persistence layer: a typed term language with a
fuel-bounded evaluator, an append-only hash-chained ledger that every claim and
published record is written to, a behavioural quotient over observations, and a
k-means encoder fitted on this install's own frames. There are no pretrained
weights anywhere in the tree and no path from an observation to an axiom.

## Run

```sh
cd origin
cargo test              # 55 unit + 7 requirement tests
cargo run --release     # http://127.0.0.1:8080
```

`ORIGIN_PORT`, `ORIGIN_STATE` (default `./state`) and `ORIGIN_WEB` are read at
startup. The first account created on a fresh install is the owner.
