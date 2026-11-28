# The data pipeline

Two things live here: the machinery that turns an indexed image board into a
trainable dataset, and the trained adapter that ORIGIN now generates with
instead of raymarching primitives.

```
pipeline/
  wds_source.py    PRIMARY: stream the Hub's webdataset shards, keep the tags
  hf_source.py     the same job over plain tars, plus the metadata indexer
  danbooru.py      API client: token bucket, retries, resumable paging
  policy.py        the gate: ratings, hard blocks, and the licence stance
  acquire.py       enumerate -> gate -> download -> hash -> dedupe -> manifest
  dit.py           diffusion transformer trained from scratch (the DiT backend)
  audit.py         dataset + backbone report, no GPU required
  local_source.py  folders you already hold a licence for (kohya convention)
  captions.py      tags -> caption (trigger, quality, deterministic order)
  preprocess.py    decode/validate/bucket/caption, threaded, content-addressed
  trainer.py       SDXL/SD1.5 LoRA: latent cache, text cache, AMP, resume
  evaluate.py      held-out loss, optional CLIP, best-checkpoint promotion
  orchestrator.py  the unattended loop
  dashboard.py     monitoring UI (stdlib HTTP, reads the same SQLite file)
  inference.py     the trained model behind HTTP, for the ORIGIN server
  cli.py           every entry point
```

Everything shares one SQLite database (`pipeline-data/pipeline.db`, WAL). A
worker's progress is a row, never a value in memory, so killing any of them
loses at most the item in flight.

## Where the images come from

The primary source is a mirrored copy of the board on the HuggingFace Hub, read
as webdataset shards rather than through the API. That is the same pictures with
the same tags, one HTTP stream per shard, no per-post request budget, and a
cursor that is a shard name instead of a page id — so resuming is a string
comparison, not a re-scan.

```sh
./.venv/bin/python -m pipeline.cli hf --list                       # what shards exist
./.venv/bin/python -m pipeline.cli hf --backend wds --shards 1 --images 8 --tags api
./.venv/bin/python -m pipeline.cli hf --ingest-metadata --limit 200000   # tags -> SQLite
./.venv/bin/python -m pipeline.cli prepare
```

| repo | what it holds | note |
| --- | --- | --- |
| `nyanko7/danbooru2023` | `original/` ~8.5 GB shards, `recent/` ~40–50 MB shards, `metadata/posts.json` (20.7 GB) | open; what the runs below used |
| `KBlueLeaf/danbooru2023-webp-4Mpixel` | `512px/`, `images/`, `updates/` | **gated: auto** — a token is required, and `tree` lists fine while `resolve` returns 401 without one |

A gated repo needs `HF_TOKEN` set for the run (accept the dataset's terms on the
Hub first). The failure is explicit: `Access to dataset … is restricted`, never a
silent empty run. Nothing else about ingestion changes.

Tags come from, in order: the shard's JSON sidecar (`tag_string_general`,
`rating`, `score`) → `post_tags` filled by `--ingest-metadata` → a per-id API
lookup (`--tags api`) → none. A caption without its tags is a picture of an
unlabelled thing, so the sidecar is preferred and the API is the fallback.

Both backends normalise ratings to `general`/`sensitive`/`questionable`/
`explicit` on the way in. Danbooru sends one letter (`g`), and comparing that to
`general` rejected every safe post — a one-character bug that made the first
1000-post run look like a licence problem. `store._migrate()` rewrites the old
rows and re-queues the verdicts that were made against the broken comparison.

## What may be downloaded

Danbooru's terms grant *Danbooru* a licence to host what users upload. They
grant nothing to a third party who downloads the files, and the API's own rules
cap reads at 10 requests/second globally with a request to stay near 1 for long
sessions. The pipeline therefore keeps a licence stance explicit instead of
assuming one.

* **Metadata is indexed for every accessible post.** Tags, scores, dimensions
  and ratings are factual; keeping them costs one HTTP page and makes the index
  auditable.
`policy.mode` decides how images are treated:

* **`open` (default)** — that the operator has formed their own view of the
  source's terms and takes it. Files are stored with `license:
  operator-declared` and an evidence string naming the dataset and shard, so the
  manifest still says where every byte came from and on what basis it was kept.
  This is what a mirrored training corpus needs; a download that refuses to run
  until a licence URL is invented trains nothing and documents nothing.
* **`granted`** — only a matching grant in `pipeline/licenses.json` allows a
  file. Use it for third-party art packs or a redistribution you have to justify
  per artist:

```json
{"grant": {"kind": "artist", "match": "some_artist", "license": "cc-by-4.0",
           "evidence": "https://artist.example/licence"}}
```

`kind` is `artist`, `tag` or `post`. In either mode a refusal is stored as
`excluded` with the reason (`no_licence_grant`, `rating:explicit`,
`blocked_tag:watermark`, `small:320x240`, …), which is reproducible: the same
post on the same day gets the same answer.

Every kept file writes a row into `manifest` — post id, content hash, artist,
licence, evidence, source URL. `python -m pipeline.cli manifest` exports it as
JSONL, and `GET /api/manifest` serves it from the dashboard. Provenance travels
with the dataset instead of being reconstructed later.

Two more hard rules, independent of grants: explicit and questionable ratings are
never acquired, and the tag blocklist (`loli`, `real_person`, `ai-generated`,
`watermark`, …) rejects a post even when a grant covers it.

## Running it

```sh
python3 -m venv .venv && ./.venv/bin/pip install -r pipeline/requirements.txt
./.venv/bin/python -m pipeline.cli doctor --network     # what is installed, what is reachable
./.venv/bin/python -m pipeline.cli init                 # dirs, config, empty grant file
./.venv/bin/python -m pipeline.cli hf --shards 1 --images 8   # stream a Hub shard
./.venv/bin/python -m pipeline.cli acquire --pages 4    # the API path, if you want it
./.venv/bin/python -m pipeline.cli audit --json pipeline-data/audit.json
./.venv/bin/python -m pipeline.cli prepare              # decode, bucket, caption
./.venv/bin/python -m pipeline.cli plan                 # what training would do
./.venv/bin/python -m pipeline.cli dashboard --port 8788
./.venv/bin/python -m pipeline.cli loop                 # unattended: acquire -> train -> eval
./.venv/bin/python -m pipeline.cli serve                # trained model on :3010 for ORIGIN
```

Credentials are read from the environment and never written anywhere:

| variable | what it is |
| --- | --- |
| `DANBOORU_LOGIN` | your account name |
| `DANBOORU_API_KEY` | the key from your profile |
| `ORIGIN_PIPELINE_DATA` | override the data directory |
| `ORIGIN_RPS` | requests/second (default 1.0) |

Authenticated reads need **both**: the API authenticates as `login:api_key`, so a
key alone is ignored and the client falls back to anonymous pacing. Set them as
project secrets rather than pasting them into a shell history or a config file.

### A dataset you already own

```sh
./.venv/bin/python -m pipeline.cli import-local --path ~/my-art --license cc-by-4.0
```

`image.png` next to `image.txt` (tags, one per line or comma separated) is the
kohya convention; no sidecar means the caption is the trigger plus the quality
prefix. The folder is recorded in the manifest with your declared licence, which
makes this the fastest honest way to get a dataset: your own work, or a pack you
bought.

## Data model

```
posts     id, tags (general/artist/character/copyright), rating, dims, file_url,
          status: new | queued | stored | excluded | failed   (+ reason, + sha256)
files     sha256 -> path, dimensions, reference count        (content-addressed)
samples   (sha256, bucket) -> caption, caption_hash, processed_path, status
manifest  post_id -> sha256, artist, licence, evidence, source url
cursors   posts_before (walk down), posts_after (incremental walk up)
checkpoints, runs, metrics, events, kv
```

Deduplication is on the content hash, not the post id: a re-upload or a re-encode
costs one row, not a second training sample.

## Preprocessing

* **Threads, not processes.** Pillow drops the GIL inside the decoder, so a
  thread pool gets real parallelism without forking the caption data.
* **Buckets.** Aspect ratio is preserved; each image goes to the bucket with the
  largest area that fits `max_pixels` and respects `max_side` (1024). A 16:9 post
  and a 3:4 post train in different grids instead of being squashed into one.
* **Content-addressed output.** `<processed>/<w>x<h>/<sha256>.png`; the sample
  row is keyed `(sha256, bucket)`, so a restart re-does nothing. `prepare` on an
  unchanged dataset reports `considered: 0`.
* Rejected images say why: `decode:*`, `small:*`, `flat_image`,
  `aspect_too_wide`.

## Training

`train` is a LoRA fine-tune over the ready samples, SDXL or SD1.5 chosen by
`train.base_model`.

| concern | what it does |
| --- | --- |
| latent cache | VAE-encodes each sample once, stores float16 `.npy` keyed by `(model, sha, size)`; repeated epochs cost no VAE time |
| text cache | caption embeddings computed once into a CPU dict, moved per batch |
| mixed precision | `bf16`/`fp16` autocast, configurable |
| gradient accumulation | effective batch = `batch_size × grad_accum` |
| gradient checkpointing | on by default for SDXL |
| chunking | `steps_per_chunk` (500) then evaluate, then back to acquisition — the UNet stays loaded between chunks |
| checkpointing | adapter + optimiser state + step + dataset version written together every `save_every` |
| recovery | `resume_from` in the database; a crash costs at most `save_every` steps |
| dataloading | `DataLoader` with `num_workers`, `pin_memory`, prefetch and persistent workers |

`plan` runs without torch and prints the sample count, bucket histogram, steps,
effective batch, and a labelled VRAM/disk estimate — deciding what to run is a
different job from running it.

### The DiT backend

`train --backend dit` (or `train.backend = "dit"`) trains a diffusion
transformer on the samples' latents instead of adapting a frozen U-Net. Nothing
is borrowed: patchify, adaLN-Zero timestep conditioning, cross-attention onto
the caption tokens from a frozen CLIP text encoder, and a linear patch head.

| piece | why it is here |
| --- | --- |
| 32×32 latents | a 22M-parameter model trains on a desktop GPU in hours, not weeks |
| adaLN-Zero | gates start at zero, so the block begins as identity and learns its own scale |
| Min-SNR-γ | weights the loss by clamped SNR, so high-noise and low-noise steps both contribute |
| tag dropout | 10% of captions are emptied per batch, which is what makes CFG and negative prompts mean anything later |
| EMA weights | samples come from the EMA model; raw weights wobble visibly |
| DDIM previews | `sample()` writes PNGs at the current step, so a checkpoint can be looked at immediately |
| chunked resume | same contract as the LoRA path: save, evaluate, continue from the same step |

The VRAM maths is in `audit`, not in this paragraph, because they disagree at
different resolutions: at 256px the DiT is ~2.2 GB and ~35 GFLOP/sample, while
SDXL at 1024px is ~9.7 GB and ~39 TFLOP/sample. Per output megapixel that is
about 1/70th of the compute — a smaller model at a smaller size, not a better
one. Nothing here claims otherwise.

Quality recipe shared by both backends: quality-prefix captions (`origin_style,
masterpiece, best quality, …`), deduplicated tags in a deterministic order,
artist and character last, tag dropout, Min-SNR weighting, and an aesthetic gate
before a sample is allowed in.

## Audit

```sh
./.venv/bin/python -m pipeline.cli audit --json pipeline-data/audit.json
```

No GPU, no torch: it reads the rows the pipeline already wrote. Dataset side —
duplicates by hash, rating mix, exclusions by reason, bucket balance, caption
length, unique/instance/singleton tag counts, top tags, and licence mix. Training
side — effective batch, steps per epoch, and per-backend parameters, FLOPs and a
VRAM floor, with the DiT/LoRA ratio computed **per output megapixel** because a
1024px U-Net and a 256px transformer are not comparable any other way.

What it catches in practice: 78% of tags appear exactly once on a 22-sample set,
which is the signature of a sample too small to learn anything but memorisation;
and `samples missing a manifest row` must stay 0, or provenance has drifted from
the files.

### Not restarting

The loop only starts a chunk when `dataset_version - trained_version >=
min_new_samples` or no adapter exists. Between chunks the run is `paused`, not
`finished`; the next chunk resumes the same run at the same step. A restart of
the *process* resumes from the last checkpoint, which is the same thing the
crash path does.

## Evaluation

Two signals: held-out denoising loss (fixed noise, fixed timestep, fixed
holdout — free once the model is loaded) and optional CLIP image-text score on
the preview prompts. The best checkpoint is copied to
`checkpoints/best.safetensors` with a `best.json` naming the step and the metric
that won, so nothing downstream has to guess.

## Monitoring

`dashboard --port 8788`: dataset counts, acquisition rate, loss sparkline,
bucket histogram, checkpoint table, event log. It reads the SQLite file
directly, so it adds no writes and no daemon to the pipeline.

## Generation

`ORIGIN_INFERENCE_URL=http://127.0.0.1:3010` makes the Rust server send
`/api/generate` to `pipeline/cli.py serve`, which loads
`checkpoints/best.safetensors` on the base model. The prompt is the compiled
scene tokens plus the adapter's trigger (`ORIGIN_MODEL_TRIGGER`, default
`origin_style`), and `look.module`/`shade` add the anime grade tokens, so a
prompt means the same thing on both backends.

The DiT backend is not wired into `serve`: it writes `.pt` checkpoints and
samples them through `DiTTrainer.sample()`, while `serve` loads only a LoRA
adapter. That is a missing path, not a working one — the HTTP side still serves
the LoRA model, and the renderer serves the fallback.

Responses now carry `engine`: `diffusion` or `procedural`. With no model
configured, or with the model server down, ORIGIN falls back to the renderer and
says so in `engine_note` — a fallback that pretends to be the model is worse
than a fallback.

## What is verified, and what is not

Verified on this machine (no GPU):

* **Live Hub ingestion** — `hf --backend wds --pattern "recent/data-1000.tar" --shards 1
  --images 8 --tags api`: 19 members streamed, 8 stored, 8 refused on rating, 2
  deleted, 1 banned, 1.0 MB in 16.9 s. The processed output is a real 1024×1024
  page from the mirrored board, not a fixture.
* `prepare` on those files: 8/8 ready into 6 buckets, aesthetic 0.62–1.00,
  captions carrying real character/copyright/artist tokens.
* `audit` on the resulting database, and the numbers in this document come from
  that run.
* The licence gate in `granted` mode against the live API, folder import,
  preprocessing idempotence, `plan`, the dashboard's state endpoint, 30 unit
  tests, and the Rust fallback path returning `engine: procedural`.

**Not verified here:** the training step loops (LoRA and DiT), sampling, and the
diffusion inference path. There is no CUDA device in this workspace, no torch,
and no base checkpoint, so `train` stops at `MissingDependency` with the install
command printed. Everything up to that boundary is exercised; the boundary
itself is not. The first real run is on a GPU box with `pip install torch
diffusers transformers accelerate peft safetensors`.

**Not tested by any of this:** the gated `KBlueLeaf` repo. Its `tree` listing
resolves; `resolve` answers 401 without `HF_TOKEN`, which is the check that
proves the token path is the only thing missing.
