# tagllm — a tag model, and the training method it uses

A small decoder whose only job is mapping a sentence to Danbooru tags, trained
with **Prior-Residual Tag Distillation (PRTD)**.

Read the "What is not claimed" section before quoting any number from this
page. It is short.

```
tagllm/
  algebra.py    tag sets as boolean expressions, closure, compression
  graph.py      co-occurrence statistics + the closed-form prior
  corpus.py     Danbooru metadata -> (prompt, tag set) pairs
  prtd.py       the method: prior caching, residual weights, decode bias
  model.py      the decoder (torch)
  train.py      training loop, resume, AMP
  evaluate.py   tag F1, hidden recall, expression validity
  ablation.py   CPU-only controlled experiment (numpy only)
  cli.py        build / ablate / train / eval
kaggle/         notebook + setup notes
```

## The problem it solves

Anime image models are addressed in tags, and people write sentences. The gap
is not world knowledge — it is vocabulary. `"girl in the rain at night, looking
back"` has to become `1girl, from_behind, night, rain, city, looking_at_viewer,
depth_of_field, ...`, and the model that receives that string has never heard
"looking back".

Two ways to close it:

* **Big model, big vocabulary, general text encoder.** What the image side
  already does. Expensive, and it is the part being reused rather than fixed.
* **A narrow model that speaks only tags.** Small enough to run next to the
  sampler, trained on nothing but tag statistics.

`tagllm` is the second. It is not a chat model and has no idea what a girl is;
it knows which tags co-occur.

## The method

Three pieces. Only the combination is new; every part has prior art on its own.

### 1. A frozen co-occurrence prior

Count P(tag) and P(tag | tag) over the training corpus once. For a prompt whose
tags are partly visible, build a naive-Bayes log-odds vector

```
s(b) = logit P(b) + (1/sqrt(k)) · Σ_a clip( log P(b|a)/P(b) )
```

with `k` the number of visible tags and the per-neighbour lift clipped to ±5.
The damping matters: undamped, ten agreeing tags drive the prior to certainty
and it overrides the model instead of guiding it.

`tagllm/graph.py`. Computed once per prompt at build time and shipped as a
top-K sparse table — 6 MB at 16k tags, against 1 GB for the dense matrix.

### 2. Residual-weighted cross-entropy

The prior is added to the logits at decode, and the loss is weighted by how
wrong it was:

```
w(b) = 1 + λ(1 − p_prior(b)),   mean-preserving
```

Tags the co-occurrence table already expects get little gradient. Tags it does
not expect — the ones a user's specific sentence actually adds — get all of it.
Mean-preserving so the arms keep the same effective learning rate.

**A correction, recorded because it is the useful part of the experiment.** The
first version weighted by the prior's NLL, `1 + λ·−log p_prior`. That is
unbounded: a confidently wrong tag gets weight ~20, and the noise in those tags
swamped the gradient. It measured *worse* than the unweighted prior arm. The
bounded residual `1 + λ|y − p|` is the version that works.

### 3. Set-expression targets

The target is not a flat list. `algebra.compress` writes a tag set as
`1girl & long_hair & (twin_tails | braid) & !glasses`, dropping tags that the
rest imply (`closure` puts them back) and marking slots where more than one
answer is acceptable.

This buys three things a flat list cannot:

* the output **parses and evaluates** — a malformed generation is caught, not
  quietly forwarded to the sampler;
* **alternatives survive** as one decision with several legal answers;
* **implied tags are dropped** and recovered by closure, so the model spends its
  positions on decisions instead of restating consequences.

Round-trip is a tested property: `closure(expand(compress(T).text)) == T`,
including cycles like `a → b → a`.

## The measurement

`tagllm/ablation.py`, five seeds, 1600 steps, identical model, data, features
and optimiser. The only differences are the prior and the loss weights.

```
vocab=123  train=5600  val=1400  steps=1600  targets=[0.45, 0.5]
arm             step@0.45  step@0.50   mean F1    sec
bce                1300.0       None    0.4530   2.32
prior               255.0       None    0.4706   2.47
prtd                170.0       None    0.4687   2.64
prtd-ordered        225.0       None    0.4581   2.65
```

Reproduce: `python -m tagllm.ablation --seeds 5 --steps 1600`.

Reading it:

| | |
|---|---|
| `bce` → `prior` | **5.1× fewer steps** to macro-F1 0.45. Nearly all of the win is here. |
| `prior` → `prtd` | **1.5× again** (7.6× total), at 0.4 points less final F1. |
| `prtd-ordered` | Ordering the curriculum by residual is **worse** than shuffling. It reached the target slower and finished 1.1 points down. Dropped from the method. |

Two honest caveats about this table:

1. **It is a proxy.** A synthetic world with planted dependencies and a linear
   multi-label model. It is not Danbooru and not a transformer. It shows the
   mechanism moves in the right direction and it puts a number on the direction;
   it does not give you a Danbooru score.
2. **No arm reached 0.50 inside the budget**, so `step@0.50` is empty for all
   four. That column is printed rather than hidden. The 0.45 target was set
   because it was reachable by the baseline, and a target the baseline can never
   reach measures nothing.

The single most transferable finding: **the prior is worth about 5× and the
weighting about 1.5×.** If you only implement one, implement the prior.

## What is not claimed

* **Not "never researched".** Additive prior/logit bias, residual fitting over a
  frozen model, error-weighted loss, double-checked tag statistics, hierarchical
  output layers and surprisal curricula are all published ideas (Morin & Bengio
  2005; Hong et al. 2023, among others). This is a *combination* aimed at
  tag generation, and no systematic literature review was run. Treat "new" as
  "new in this codebase", not as a priority claim.
* **Not "faster than anything seen".** 7.6× fewer steps on a 123-tag synthetic
  proxy with 5.6k examples is not a claim about training at scale. The effect on
  a 16k-tag corpus with a transformer is unmeasured until someone runs section 4
  of the Kaggle notebook.
* **Not Tsubaki quality.** Tsubaki.3 is a closed multimodal diffusion model. A
  tagger is a different system: PixAI's own is 486M parameters and scores
  macro-F1 in the 0.55 range on 30,877 tags. This model produces better prompts;
  it does not produce images.

## Training it

```sh
python -m tagllm.cli build  --jsonl posts.jsonl --out tagllm-data
python -m tagllm.cli ablate --seeds 5 --steps 1600
python -m tagllm.cli train  --data tagllm-data --steps 4000
python -m tagllm.cli eval   --data tagllm-data --ckpt tagllm-ckpt --examples 256
```

Needs `torch` for `train`/`eval`; `build` and `ablate` need only numpy. Kaggle
setup, dataset shapes and session limits: [`kaggle/README.md`](../kaggle/README.md).

## The number that actually matters

`f1` is flattered by construction: a third of every tag set is handed to the
model in the prompt. The metric to optimise is **`hidden_recall`** — recall
restricted to the tags the prompt did not name.

```
python -m tagllm.cli eval --data tagllm-data --ckpt tagllm-ckpt --examples 256
```

If `f1` is high and `hidden_recall` is low, the model has learned to repeat the
prompt, which is the failure mode this whole design exists to avoid.

## If you want the claim to survive review

The experiment that would turn the proxy into evidence:

1. Real Danbooru metadata, 500k+ posts, the top 16k tags.
2. The 384×6 transformer from `model.py`, four arms, three seeds each.
3. Report `step@0.45` and final `hidden_recall`, not `f1`.
4. Compare against a LoRA of a general 100M text model on the same pairs. That
   is the baseline that matters, not plain BCE — the prior only has to beat the
   cost of the alternative, not the cost of doing nothing.
