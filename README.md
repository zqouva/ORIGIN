# ORIGIN

A visual engine with two generation paths. Rust server, C++ compute core,
browser client — and, when one has been trained, a diffusion adapter produced by
the dataset pipeline in `pipeline/`.

The procedural core is deterministic: no neural network inside it, no pretrained
weights, no model files, no outbound calls. Every pixel it makes is explicit
mathematics over the input bytes. The model path is the opposite by design —
trained weights, GPU time, sampling — and it is labelled as such in every
response.

```
server/rust   Rust + axum 0.7     HTTP, JSON, transport, embedded client
server/cpp    C++17 core (ABI 6)  decode, decompose, stylise, expand, encode
              C++20 gen2/        native 2D generation: sheet stack, fields, paint
web           client              source, style, 1:1 canvas, session, console
tools         bench.cpp           measurement harness
              qtest.cpp           regression suite (analytic ray tracer)
bench/        refs, baseline, outputs
docs/         AUDIT.md · ENGINE.md · BENCHMARK.md
```

```
browser ──HTTP/JSON──> Rust (axum) ──C ABI──> C++ core
                                                 │
                                      stb decode │ stb encode
                                                 ▼
                                              PNG bytes
```

The Rust side never touches pixel data: it decodes base64, calls the C ABI and
re-encodes the result. The C++ side knows nothing about HTTP.

## Build and run

Requires `cargo` (stable), `g++` with C++17. The only vendored code is
`stb_image.h` / `stb_image_write.h` (public domain, decode/encode only).

```sh
cd server/rust
cargo build --release
PORT=3003 ./target/release/origin-server
# http://localhost:3003
```

The client is embedded into the binary with `include_str!`, so a client edit
needs a `cargo build` to reach the browser.

## Generation: model first, renderer as fallback

`POST /api/generate` asks the trained model first. Point
`ORIGIN_INFERENCE_URL` (e.g. `http://127.0.0.1:3010`) at the inference server in
`pipeline/inference.py` and the request is forwarded with the compiled prompt;
the adapter is loaded from `pipeline-data/checkpoints/best.safetensors`. A
request may force a path with `"backend": "model"` or `"procedural"`.

Every reply names the engine that produced the frame, and `engine_note` explains
a fallback instead of quietly serving a renderer image. Acquisition, licensing,
preprocessing, training and evaluation are documented in
[`docs/PIPELINE.md`](docs/PIPELINE.md).

## The tag model (`tagllm/`)

A separate, narrow model that maps a sentence to Danbooru tags, so the image
model is addressed in the vocabulary it understands. Small decoder, trained
with Prior-Residual Tag Distillation: a frozen co-occurrence prior added to the
logits, and cross-entropy weighted by how wrong that prior was.

```sh
./.venv/bin/python -m tagllm.ablation --seeds 5 --steps 1600   # CPU, ~1 min, no torch
./.venv/bin/python -m tagllm.cli build --jsonl posts.jsonl --out tagllm-data
./.venv/bin/python -m tagllm.cli train --data tagllm-data --steps 4000
```

On a controlled CPU proxy the prior cuts steps-to-target by about 5× and the
residual weighting takes it to about 7.6×, at a small cost in final F1. Those
are proxy numbers, not a Danbooru benchmark — the method, the measurement and
the things it does not claim are in [`docs/tagllm.md`](docs/tagllm.md). Kaggle
setup: [`kaggle/README.md`](kaggle/README.md).

## Where the data comes from

The pipeline streams a mirrored copy of the board from the HuggingFace Hub as
webdataset shards, tags included, and writes one SQLite row per post:

```sh
./.venv/bin/python -m pipeline.cli hf --shards 1 --images 8 --tags api
./.venv/bin/python -m pipeline.cli prepare
./.venv/bin/python -m pipeline.cli audit
./.venv/bin/python -m pipeline.cli train --backend dit   # or --backend lora
```

`audit` reports dataset health (duplicates, rating mix, bucket balance, tag
singletons, licence mix) and what each backbone costs, without a GPU. Two
training backends share the same data path: a LoRA over SDXL/SD1.5, and a
22M-parameter diffusion transformer trained from scratch on the samples'
latents. Training needs `torch`, `diffusers` and `transformers`; this workspace
has none of them and no GPU, so that last step is written and audited but not
executed here.

## The native generator (Generation 2)

The raymarcher is gone. `origin_generate` is now implemented by
[`server/cpp/gen2/`](server/cpp/gen2/): an image is a stack of **flat sheets**,
each one a program over the canvas plane — a signed-distance mask plus a paint
model — composited in paint order like cels on a background. There is no camera,
no ray and no 3D scene. Volume is read off each sheet's own distance field (a
distance-transform normal), which is how a flat drawing gets lit.

```
request ─ parse ─ compose ─ refine ─┬─ sheet 1  mask + paint ─┐
                                    ├─ sheet 2                │ composite
                                    └─ sheet n                ▼
                                                          grade ─ PNG
```

The ABI, the HTTP routes, the client and the prompt grammar did not change, so
existing prompts still work. What changed is what consumes them: tokens select
sheets, `shot` scales and crops the rig, `temp` sets the key and shadow hue,
`shade` selects the paint model, and `frame` moves joint angles rather than
blending frames.

It is deterministic (same request, same bytes), resolution-independent (a 2×
render downsamples to the 1× render within 2.56/255), and CPU-only (~0.35 s for
a 640×800 frame, ~0.9 s with the 13-step refinement). Thirty-one invariants and
a CLI ship with it:

```sh
cd server/cpp/gen2
g++ -std=c++20 -O2 -I.. gen2_field.cpp gen2_scene.cpp gen2_induce.cpp \
    gen2_tests.cpp ../origin_core.cpp -o /tmp/gen2_tests -pthread && /tmp/gen2_tests
```

**It does not look like a trained illustration model, and it is not claimed to.**
It looks like clean flat vector art: a proportional rig, cel shading from
distance fields, contour ink, and a small lexicon of backgrounds and props.

That is measurable, not a matter of taste. `tools/imgstat.py` reports what a
frame is made of:

```
./.venv/bin/python tools/imgstat.py bench/gen2/*.png
portrait.png    flat=0.795  edge=0.060   <- fraction of pixels of exactly one colour
mug.png         flat=0.970  edge=0.008
```

A competent illustration of these subjects sits near 0.45 and 0.55 flat, with
more edge. The gap is the operator vocabulary, not the parameters: three of the
seven defects in [`docs/gen2/J-benchmark.md`](docs/gen2/J-benchmark.md) §1.2
cannot be reached by any setting of `shot`, `contrast` or `detail`. The plan that
closes them is Stage 0.5 of [`docs/gen2/K-roadmap.md`](docs/gen2/K-roadmap.md).

The architecture, VISCERA's organs, the honest limits and the falsifiable claims
are in [`docs/gen2/`](docs/gen2/00-index.md).

## What changed in this generation

The Generation 2 engine rebuilt images from SLIC region means. That
representation is why output was blotchy, muddy and soft: a region mean
destroys the detail inside the region and steps at its border. The core now
uses a native-resolution two-band representation — an edge-preserving guided
base plus an untouched detail band — with structure-tensor flow for stroke
direction, coverage-composited ink, an area-calibrated tone-plane halftone, and seam-cut
quilting for canvas expansion. Details and formulas:
[`docs/ENGINE.md`](docs/ENGINE.md). Numbers: [`docs/BENCHMARK.md`](docs/BENCHMARK.md).
Defect-by-defect audit: [`docs/AUDIT.md`](docs/AUDIT.md).

## API

| method | path          | body                                                          |
| ------ | ------------- | ------------------------------------------------------------- |
| GET    | `/api/health` | —                                                              |
| POST   | `/api/stylize`| `{image, style, strength, max_edge, reference?, screentone}`   |
| POST   | `/api/expand` | `{image, left, right, top, bottom, patch, overlap}`             |

`image` and `reference` are base64 (a `data:` prefix is accepted). Responses
carry `png` (base64) plus measured `metrics`. **Output is always the source
resolution**; `max_edge` (0 = native) is a compute budget, not an output size.

## Styles

`photoreal`, `painterly`, `flat`, `manga`, `watercolor`, `lineart`, `pixel`,
`stylecopy`.

The names follow how illustration tools describe style; each one here is a
fixed sequence of operators over the shared decomposition, not a sampled
model. `stylecopy` needs a reference image.

## Tests

```sh
g++ -O2 -std=c++17 -Wall -Wextra -pthread -I server/cpp \
    tools/qtest.cpp server/cpp/origin_core.cpp -o /tmp/qtest && /tmp/qtest
```

Seven analytic scenes × eight styles, scored against geometry rather than
against the style's own output, plus two invariants: bit-identical frames
across a render sequence (no buffer bleed) and zero changed channels inside
the original footprint after a canvas expansion.

## Client

Single page, no framework, no build step. Source/style/strength, native or
budgeted compute, split comparison with a draggable divider, 1:1 and zoom/pan,
a session strip of recent renders, per-render metrics, an eight-style
benchmark table, and a deterministic command console (`help`, `stylize`,
`expand`, `metrics`, `save`). Shortcuts: `1–8` styles, `R` render, `B`
benchmark, `E` expand, `D` download, `space` split, `0` fit, `` ` `` console.

The console executes engine commands; it is not a language model, and there is
no prompt-to-image path.

## Honest limits

- **Text-to-image is a construction, not a model.** The native path has no
  prompt model: it composes from a documented lexicon, so it can put a mug on a
  desk but not invent an arbitrary scene, and a figure is a flat 2D
  construction with a proportional rig — not an illustration model. The
  diffusion path is real text-to-image, but it exists only after a checkpoint has
  been trained; with no checkpoint, `/api/generate` falls back to the native
  engine and says so in `engine_note`.
- **This is not diffusion quality.** A trained model has billions of
  parameters learned from images; ORIGIN has none. The gap is architectural,
  not a tuning problem. `docs/gen2/B-capability.md` separates the mechanisms and
  says which ones this route can and cannot reproduce.
- What ORIGIN does credibly is **image-conditioned** work: rebuild an existing
  image in a chosen visual language while preserving its actual structure —
  fur, woven plaid, depth of field — at the image's own resolution.
- `lineart` and `manga` are deliberately destructive styles: they are
  evaluated against their own intent (edge structure, tone), not SSIM.
- Roblox Luau and Scratch ports do not exist.
