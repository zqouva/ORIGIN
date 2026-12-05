# Running tagllm on Kaggle

Open `tagllm-kaggle.ipynb`, set **Accelerator → GPU T4 x2** and
**Internet → On**, run all. The first sections work with zero data attached;
the training section is only meaningful once a real corpus is.

## Data

`tagllm.corpus.read_jsonl` wants one JSON object per line:

```json
{"id": 8123456, "rating": "s",
 "tag_string_general": "1girl solo long_hair blue_eyes ...",
 "tag_string_character": "hatsune_miku",
 "tag_string_copyright": "vocaloid"}
```

Any Danbooru metadata export converts to that. The notebook has
`parquet_to_jsonl` for parquet dumps; for CSV, `pandas.read_csv(chunksize=...)`
and write the same keys. Columns other than the four above are ignored, not
guessed at.

**Sizing.** `--max-vocab 16000` is the useful ceiling for this model size: every
tag kept is another row in the output layer. `--min-count 20` throws away the
tags that appear too rarely to be learned from text, which on Danbooru is most
of them — the long tail is real and this does not solve it.

**Memory.** Building the prior needs the dense V×V table while it is being
counted: 16k tags is about 1 GB in float32. That is fine on a Kaggle CPU box
with 30 GB. Above ~24k tags `TagGraph.fit` refuses rather than OOMs; raise
`--min-count` until it fits.

## What it costs

Rough, and worth confirming rather than trusting: at `d_model 384`, 6 layers,
batch 64 and ~45 tags per example, a T4 runs on the order of 3–5 steps/second
for a 16k-tag output layer. 4,000 steps is therefore in the 15–25 minute range,
not the 12-hour range.

**Do not plan from that estimate.** Run 200 steps, read the printed `elapsed`,
multiply. That number is the only budget that counts, and it depends on the
corpus you actually built.

The knee is early. In the proxy, 80% of the reachable F1 arrives in the first
~400 steps and the curve flattens hard after that. Check the log before paying
for 20,000.

## Sessions

Kaggle kills a session eventually, and `/kaggle/working` does not persist
between them.

* The loop checkpoints every 500 steps, writing the model, the optimiser, the
  step count and the config together.
* Resume with `--resume /kaggle/working/tagllm-ckpt`; it picks up at the saved
  step instead of zero.
* To keep a finished checkpoint, **Save Version → Save & Run All**, then create
  a dataset from that notebook's output, or download `tagllm-ckpt/` and
  `tagllm-data/prior.npz` (the prior is needed to decode, so they travel
  together).

## Two GPUs

`train.py` uses one. `T4 x2` gives you two separate 16 GB cards, not a 32 GB
card, and this model does not need the second. Set Accelerator to **GPU T4 x1**
unless you intend to run two configurations side by side.

## After training

```sh
python -m tagllm.cli eval --data tagllm-data --ckpt tagllm-ckpt --examples 256
```

Read `hidden_recall`, not `f1`. See [`../docs/tagllm.md`](../docs/tagllm.md#the-number-that-actually-matters).
