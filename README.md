# ORIGIN

A native, non-neural image generator, built in the open from its own stages.

No pretrained weights. No diffusion, no DiT, no neural inference, no gradient
training. No 3-D scene and no camera. An image is **constructed** in image space
from a semantic reading of the prompt: a structure is built first, appearance is
painted onto it, and a revision loop tries to repair what its evaluators can
name.

The interface in `web/` is unchanged.

## The pipeline

```
description
  → SemanticIntent        prompt/        words → subjects, properties, relations
  → VisualGraph           visual_graph/  entities, links, checkable constraints
  → CompositionPlan       composition/   regions, z-order, focal order, trace
  → Structure             synthesis/structure/   swept-spine parts in a tree
  → Painted               synthesis/appearance/  shading, line, texture
  → Refined               synthesis/refinement/  seven evaluators, revision, history
  → PNG                   image/         encode
```

`synthesis/pipeline.rs` is the only module that decides that order. Everything
else is called by it and returns a value.

| stage | type | module | evidence |
|---|---|---|---|
| prompt | `prompt::SemanticIntent` | `src/prompt/` | 30 unit tests, `unplaced` words reported |
| visual graph | `visual_graph::VisualGraph` | `src/visual_graph/` | validator rejects cycles, dangling constraints |
| composition | `composition::CompositionPlan` | `src/composition/` | 13 tests, seeded coordinate ascent with a step trace |
| structure | `synthesis::structure::Structure` | `src/synthesis/structure/` | 31 tests; anatomy, branching, massing, vessels |
| appearance | `synthesis::style::Painted` | `src/synthesis/appearance/` | 38 tests; shading, line, texture |
| refinement | `synthesis::refinement::RefinementReport` | `src/synthesis/refinement/` | 21 tests; 7 evaluators, accepted-only-on-improvement |
| geometry | `synthesis::geometry` | `src/synthesis/geometry/` | curves, fields, transforms, intersections, boundaries |
| knowledge | `knowledge::Store` | `src/knowledge/` | 23 tests; attempts, abstractions, versions, rollback |
| adapters | `adapters::AdapterReport` | `src/adapters/` | 29 tests; Safetensors/LoRA inspection, never execution |

## Structure is one representation, not a library of objects

A part is a **generalised cylinder**: a `Polyline` spine in arc length, a left
and right half-width at every vertex, two cap roundness values, and optional
deformations (`bend`, `taper`, `wave`, `bulge`, `flatten`). A part attaches to a
fraction of its parent's spine with an offset and a turn, so a limb follows the
parent when the parent bends. The silhouette is a smooth union of those fields
(`Shape::sdf`), and the line layer strokes their outlines.

Nothing in that representation knows what a "girl" is. What decides anatomy is a
**morphology grammar** chosen from semantic features — biped, quadruped,
branching, massing, vessel, scenery, generic — and each grammar is one procedure
over the same parts.

Structure never reads a palette, a style word, or a colour. The benchmark asserts
this: restyling a prompt leaves every part id and shape identical (F3).

## Refinement

`refinement::refine` paints the frame, runs seven evaluators (appearance,
composition, geometric, semantic, silhouette, structural, style), takes the worst
violation **that names a knob**, applies that knob, rebuilds, repaints, and keeps
the result only on a strict improvement of the weighted total. Rejected attempts
stay in the history with the score that rejected them.

A frame is `passed` only when no evaluator reports a hard violation (severity
≥ 0.8). The benchmark fails the build if `passed` is ever true with a hard
violation open (F5).

The totals are **ordering signals**: they compare one candidate with another, not
one image with good art.

## Endpoints

```sh
POST /api/generate   {"description": "...", "width": 640, "height": 480,
                      "seed": 1, "rounds": 3, "look": {}}
   → engine, png (base64), intent, graph, plan, structure, grammars, appearance,
     refinement (scores, violations, resolved, attempts), knowledge

POST /api/intent     {"prompt": "..."}
   → the same front half without pixels: graph, validation, plan, structure

GET  /api/knowledge  → attempts, promoted abstractions, versions, verification

POST /api/lora       {"name": "...", "data": "<base64 safetensors>"}
   → the adapter report: tensors, ranks, LoRA pairs, unrecoverable properties
```

`/api/generate` returns `engine: "origin.synthesis/1"`. Nothing in it runs a
network.

## The benchmark

```sh
cd origin
cargo test --test benchmark -- --nocapture
```

Ten prompts, 640×480, three refinement rounds, PNGs written to
`../renders/bench/`. The suite checks F1–F6 and reports F7 (time) and F8
(coverage). Measured on this machine, debug build:

```
prompt       parts   score start ->  end  state     time       coverage  grammar
girl            32    0.677 -> 0.677     pass   4694 ms  0.399  biped(character)+massing(street)
mug              8    0.754 -> 0.754     pass   1128 ms  0.048  vessel(mug)+massing(table)
tree            31    0.603 -> 0.603     open   3367 ms  0.604  scenery(field)+branching(tree)
tower            8    0.658 -> 0.658     pass   1051 ms  0.025  massing(tower)
cat             10    0.820 -> 0.820     pass   1576 ms  0.047  quadruped(creature)
house            8    0.658 -> 0.658     pass   1110 ms  0.025  massing(house)
vase             8    0.754 -> 0.754     pass   1133 ms  0.048  vessel(vase)+massing(table)
two_figures     34    0.820 -> 0.820     pass   2144 ms  0.079  biped(character)
field            4    0.679 -> 0.679     pass   3203 ms  0.600  scenery(field)
portrait        20    0.820 -> 0.820     pass   1513 ms  0.063  biped(character)
```

Nine of ten frames pass on the first evaluation, so the revision loop is only
exercised by the tenth — and there it rejected all three attempts, because the
knobs its violations name do not move the score it measures. That is a measured
gap in the loop, not a success; it is item 6 in the report's limitation list.

## Knowledge

`knowledge::Store` persists attempts (`feature_key`, knobs, scores, verdict,
duration), promotes a knob set to a version only when the measured total
improved, and can roll back. Retrieval seeds the first knob set for a similar
prompt; it never decides the result. Every promoted version carries the evidence
that promoted it.

## Adapters

`adapters::inspect` reads a Safetensors file out of the HTTP service: header
sizes, dtypes, shapes, LoRA `down`/`up` pairs, rank consistency, alpha, training
metadata, and an architecture fingerprint. It reports what it **cannot** recover
(the base checkpoint, the optimizer, the caption distribution, the sampling
schedule). A LoRA is not executed and no response says it was.

## Run

```sh
cd origin
cargo test                  # 234 unit + 7 requirement + 3 benchmark tests
cargo run --release         # http://127.0.0.1:8080
```

`ORIGIN_PORT`, `ORIGIN_STATE` (default `./state`), `ORIGIN_WEB`. The first
account created on a fresh install is the owner.

## Honest limitations

1. **This is not diffusion quality and does not claim to be.** The images read
   as flat vector construction: a figure with the right parts in the right
   places, not a convincing illustration. Reaching diffusion quality needs
   data, weights and compute, and there is no path to it from this code alone.
2. **The noun→grammar table is authored prior knowledge.** `morphology()` maps
   words to grammars by hand. It should be learned from measured results; today
   it is a table, and the table is where "a street is a building mass" lives.
3. **The lexicon is small** (~90 nouns, ~200 property words). Anything outside it
   becomes `unplaced` and the coverage number in the response falls.
4. **Poses are shared across instances.** `count > 1` replicates one construction
   with an offset; there is no per-instance pose variation.
5. **Foliage, cloth folds and facial features are thin.** Branches taper to bare
   twigs; there is no leaf mass, no cloth simulation, and eyes are two marks.
6. **The revision loop is exercised by one prompt in ten**, and there it fails to
   improve. Its knobs were written for the figure grammar first.
7. **A LoRA cannot be converted to ORIGIN.** Its effect is a function on a
   different parameter space. The adapter measures it; nothing pretends to run
   it.
8. **Timings in the table are a debug build.** Release is roughly 3–5× faster.
