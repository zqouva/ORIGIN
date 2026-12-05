# ORIGIN Generation 2 & 3 — the visual intelligence dossier

This directory replaces the previous image-generation plan. The raymarching scene
renderer (`server/cpp/origin_scene.cpp`) has been deleted; `origin_generate` is
now implemented by the native 2D engine in `server/cpp/gen2/`. The C ABI, the
HTTP routes, the client, and the prompt grammar are unchanged, so existing
prompts and existing callers still work.

Two generations are specified here, and one of them is partly built:

| | what it is | status |
|---|---|---|
| **Generation 2** | native 2D visual construction: sheet stack, field algebra, paint models, verification-guided composition | **implemented** (`server/cpp/gen2/`, 31 invariants, CLI) |
| **Generation 3** | the same substrate extended to animation, editing, identity memory and autonomous discovery | **specified**, with the animation mechanism prototyped (rig-parameter frames) |

## The documents

Read in this order. Each one is self-contained enough to be read alone.

| file | deliverable | what it answers |
|---|---|---|
| [`A-research.md`](A-research.md) | research dossier | What the cited work actually demonstrates, and what it does not. |
| [`B-capability.md`](B-capability.md) | capability analysis | Why Tsubaki.3-class systems work, stated as separable mechanisms. |
| [`C-viscera.md`](C-viscera.md) | VISCERA analysis | **Definition recovered from the architect's brief**: the whole construct → acquire → verify → discover loop. Its five organs, which exist, and the integration plan. |
| [`D-invention.md`](D-invention.md) | invention proposal | **ORIGAMI**: stratified 2D fields under verification-guided construction. The mechanism, not the acronym. |
| [`E-generation-2.md`](E-generation-2.md) | Generation 2 spec | The implemented engine: representation, rasteriser, paint models, composition, refinement. |
| [`F-generation-3.md`](F-generation-3.md) | Generation 3 spec | Animation, editing, identity, the studio, and why in-betweens are parameter interpolation. |
| [`G-autonomy.md`](G-autonomy.md) | autonomous development | How the system proposes, tests, accepts and rolls back its own changes. |
| [`H-adapters.md`](H-adapters.md) | LoRA / SafeTensors | What a LoRA can and cannot do to a non-neural generator, with the three tiers that are real. |
| [`I-formalism.md`](I-formalism.md) | mathematics | Field algebra, complexity, memory, pseudocode, failure modes. |
| [`J-benchmark.md`](J-benchmark.md) | benchmark plan | **§1 is the measured state of the current images** (flat-area, edge-area, chroma, value range) with the seven defects traced to code, plus the falsifiable suite and the external instruments (OneIG-Bench anime set, PixAI Tagger 1.0). |
| [`K-roadmap.md`](K-roadmap.md) | roadmap | Staged work that does not destabilise Gen 0 / Gen 1. |

## Reproduce what exists

```sh
# what the current frames are actually made of
./.venv/bin/python tools/imgstat.py bench/gen2/*.png

# invariants (deterministic, no weights, no GPU)
cd server/cpp/gen2
g++ -std=c++20 -O2 -Wall -Wextra -I.. gen2_field.cpp gen2_scene.cpp gen2_induce.cpp \
    gen2_tests.cpp ../origin_core.cpp -o /tmp/gen2_tests -pthread
/tmp/gen2_tests        # 31 checks, ~1 s

# look at a frame without the server
g++ -std=c++20 -O3 -I.. gen2_field.cpp gen2_scene.cpp gen2_induce.cpp gen2_main.cpp \
    ../origin_core.cpp -o /tmp/gen2_render -pthread
/tmp/gen2_render 'portrait*1.0,backlit*1.0#shot=0.3;shade=cel;expr=1' out.png 640 800 11
```

The server build (`server/rust/build.rs`) compiles `origin_core.cpp` as C++17 and
the three `gen2/` units as C++20 into the same static archive. `cargo` is not
installed in this workspace, so that link was verified by compiling the C++ and
checking the exported symbol, not by building the server.

## What this dossier does not claim

- It does not claim the current engine matches Tsubaki.3. It does not. The
  frames it produces are clean flat-vector constructions. Measured in
  [`J-benchmark.md`](J-benchmark.md) §1: the portrait is **79.5% flat area** and
  the still life **97%**, against targets of 45% and 55%. The seven defects are
  traced to specific code in that section, and three of them cannot be fixed by
  changing parameters — only by adding operators that do not exist yet.
- It does not claim a new mathematical primitive. The primitives are published
  work (distance fields, distance-transform normals, guided filtering, SSIM,
  greedy set cover). What is proposed is a specific composition and a specific
  claim about where quality can come from when there are no pretrained weights.
- It does not claim VISCERA is complete. Its construction organ is built; its
  supervision organ is a four-statistic seed, its discovery organ is one
  induction routine, and its persistence organ does not exist. See
  [`C-viscera.md`](C-viscera.md) §3.
