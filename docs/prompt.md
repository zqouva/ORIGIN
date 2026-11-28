# The prompt compiler

PixAI's prompting method, implemented with arithmetic instead of a model.

## The idea, borrowed

Tags are votes. `(mug:1.4)` says "mug, and 1.4× as much of it". In a diffusion
model those votes are directions in a learned latent space and a guidance scale
chooses how far to travel along them. Nothing about that requires a network to
*describe*; it requires one to *do*. What we can do without weights is take the
same votes and resolve them into numbers the renderer actually consumes.

## What is supported

| Syntax | Meaning |
| --- | --- |
| `tag, tag` | one vote each, weight 1.0 |
| `(tag)` | weight × 1.1 per pair of brackets |
| `(tag:1.4)` | weight set outright |
| `[tag]` | weight × 0.9 per pair of brackets |
| `tag, tag --no blurry, dark` | negative prompt |
| `negative: ...` or `a mug \| blurry` | the same thing |

## How a vote becomes a picture

Each recognised tag is classified (`subject`, `shot`, `light`, `tone`,
`material`, `quality`). Roles that describe a **continuous** choice are resolved
as a weighted mean:

```
shot  = Σ(weightᵢ · valueᵢ) / Σ(weightᵢ)      ∈ [-1 wide, +1 tight]
temp  = Σ(weightᵢ · valueᵢ) / Σ(weightᵢ)      ∈ [-1 warm, +1 cool]
```

`close up` is +1.0, `portrait` +0.55, `full body` −0.45, `wide shot` −1.0. So
`(close up:2.0), wide shot` lands at +0.33 — the heavier tag wins the vote, not
the last one written. That is the whole "model": a documented, testable vote,
not an opaque embedding.

Roles that describe **presence** (`mug`, `desk`, `night`) are not averaged. The
object either exists in the scene or it does not; the weight scales the *style*
effect that comes with it, through the renderer's `blendTo` (weight 1 = the
rule's full effect, 1.4 overshoots it, 0.5 halves it).

## The parameters that reach the renderer

```
mug*1.40,desk*1.00#shot=1.00;temp=-0.80;contrast=1.02;sat=1.06;detail=1.30;grain=0.005;fog=0.015;exposure=1.00
```

* `shot` — camera distance multiplier `exp(-shot · 0.45)` around the subject
  (which is auto-framed from the objects' bounding radius).
* `temp` — light and sky tint: cool lifts blue, lowers red, and the reverse.
* `contrast`, `saturation` — applied after the sRGB gamma, where those words mean
  what a person means by them.
* `detail` — microcontrast and shading samples, from quality tags.
* `grain`, `fog` — film grain and depth haze.
* `exposure` — the negative prompt's `dark`/`bright` votes and quality lift.

## Quality tags

`masterpiece`, `best quality`, `highly detailed`, `sharp focus`, `8k` and friends
raise `detail` and `contrast`. In a diffusion model they work because that
vocabulary was in the training captions; here they work because they are defined
to mean a specific change to a specific number, and the UI shows that number.

## Honesty

The UI displays every tag with its weight and every derived parameter, plus the
tags that were **not** placed. Nothing is silently rewritten, and no tag is
claimed to work if the vocabulary does not contain it.

This is a compiler for a deterministic renderer. It cannot produce the range of
a trained diffusion model, because that range is the model — megabytes of learned
weights. What it does is make the controls real: weights, negatives, shot votes
and quality terms change the frame in ways you can measure.
