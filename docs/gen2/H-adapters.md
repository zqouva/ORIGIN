# H — LoRA and SafeTensors: a technically honest adapter system

## 1. The fact that governs everything else

A LoRA is a low-rank update to a specific weight matrix of a specific
architecture:

```
W' = W + (α/r) · B·A        A ∈ R^{r×k}, B ∈ R^{d×r}
```

The pair `(A,B)` has no meaning without `W`. It is expressed *in the basis of the
base model's activations*. ORIGIN has no `W`, no activations, and no tensor
runtime — by design. Therefore:

> **A LoRA cannot be translated into ORIGIN's native generator in general.**
> There is no function from `(A,B)` to field parameters. Any system claiming one
> is either running the base model or is not applying the LoRA at all.

This document specifies the three things that *can* be done, what each costs,
and what each is honestly worth. Nothing here is universal compatibility.

## 2. Tier 0 — index (built)

`POST /api/lora` already does this (`docs/lora.md`):

1. Parse the safetensors header: 8-byte little-endian length, then JSON.
2. Validate: header is JSON, tensor count > 0, total size sane, ≤ 96 MB.
3. Read `__metadata__`: `ss_network_dim` (rank), `ss_network_alpha`,
   `ss_base_model_version`, `ss_tag_frequency` (a JSON string inside a string).
4. SHA-256 the file; derive a stable six-colour card from the digest.
5. Publish a style card with rank, base model and top training tags.
6. Return `executes_weights: false`.

**What it is worth:** you can see what the file is, identify its base model, and
share a stable reference to it. Nothing influences a render.

**Security:** `.ckpt` and `.pt` are pickled and are refused at the header check.
Do not "convert" untrusted files with tools you have not read.

## 3. Tier 1 — statistical fingerprint (specified)

Some of a LoRA's effect is visible in its own numbers, without the base model:

| signal | extraction | becomes | strength |
|---|---|---|---|
| rank `r` and `α/r` | metadata | a *capacity* prior: low rank → subtle, high → strong | weak |
| weight norms per tensor block | `‖B·A‖` per module | a **layer profile**: which parts of the pipeline it pushes (down-blocks ≈ structure, up-blocks ≈ texture/colour) | moderate |
| `ss_tag_frequency` | metadata | a **concept list**: what it was trained on | descriptive, not generative |
| palette from the digest | hash | card colour only | decorative — explicitly not a style claim |

The layer profile is the only one with real information. In SDXL-family LoRAs,
down-block deltas correlate with composition/structure and up-block deltas with
appearance. So a fingerprint can say: *this adapter is mostly a colour/finish
adapter*, and ORIGIN can bias its `Paint` selection accordingly.

**What it cannot do:** reproduce the adapter's look. A fingerprint is a
description, not a transfer. Calling it "LoRA support" would be the exact
theatre `docs/lora.md` refuses.

## 4. Tier 2 — distillation from the oracle (specified, requires the base model)

This is the only route that actually transfers the *effect*, and it is honest
about its dependency:

```
distil(lora, base, probes):
  1. require base + lora + a diffusion runtime   (borrowed, declared)
  2. render probes with base        → P₀
  3. render the same probes with lora → P₁
  4. analyse(P₀), analyse(P₁)       → attribute deltas
       Δline   = edge-width distribution shift
       Δpalette= Lab centroid / spread shift
       Δvalue  = histogram quantile shift
       Δκ      = shading softness (edge gradient at terminator)
       Δdetail = high-frequency energy ratio
  5. fit ORIGIN Style parameters to Δ by coordinate descent on the probes
  6. validate on held-out probes: does ORIGIN-with-style track P₁ better
     than ORIGIN-without?
  7. store the Style record; keep the original file and metadata untouched
```

`analyse()` is the same routine as `F` §4. The fit in step 5 is small (≈8
parameters), so it converges in a few dozen evaluations.

**What it produces:** an ORIGIN-native style record that reproduces the
*statistical signature* of the adapter — its line weight, palette, value
structure and finish. It does not reproduce its content, because ORIGIN's
lexicon has no concept for it.

**What it costs:** the base model and a GPU, i.e. exactly the dependency ORIGIN
was trying to avoid. That is why it is tier 2 and why the response must say so.

**What must never be claimed:** that the LoRA's weights ran inside ORIGIN. The
stored record is a fit to observed outputs, and the provenance field says
`derived_from: lora:<sha256>, method: distillation, base: <model>`.

## 5. API shape

```
POST /api/lora            { name, data }              → card, executes_weights:false   [tier 0]
POST /api/lora/fingerprint{ id }                      → layer profile, concept list    [tier 1]
POST /api/lora/distil     { id, base_url, probes }    → style record id                [tier 2]
GET  /api/style/:id                                   → exported Style record (text)
```

Every response carries `executes_weights` and a `method` field. A client that
shows a LoRA card must show which tier produced it.

## 6. Storage

```
adapters/<sha256>.safetensors     the original bytes, immutable
adapters/<sha256>.json            header metadata + tier-0 card
styles/<hash>.json                a tier-2 Style record, with provenance
```

Content addressing means the same file imported twice is one record. The
original is never rewritten.

## 7. The honest scorecard

| promise | kept? |
|---|---|
| import a PixAI/SDXL LoRA and see what it is | yes |
| keep the original file and metadata | yes |
| influence ORIGIN's line, palette, shading from its statistics | partially (tier 1) |
| make ORIGIN render in the LoRA's style without the base model | **no** |
| make ORIGIN render in the LoRA's style *with* the base model available | yes, as a fitted approximation (tier 2) |
| universal compatibility with any adapter | **no** — and no system has it |

If a user asks "will this LoRA work in ORIGIN", the correct answer is: the card
will, the look will if you let ORIGIN look at what it does.
