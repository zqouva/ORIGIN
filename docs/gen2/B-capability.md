# B — Capability analysis: what actually makes a Tsubaki.3-class system work

This document separates the properties of a strong anime image model into
mechanisms, then says for each one whether ORIGIN can reproduce it, how, and
what it would cost. "Reproduce the capability, not the dependency" is the rule;
the last column is the honest answer, not the aspiration.

## 1. The decomposition

A convincing illustration is the joint product of seven separable things. They
are listed in order of how much of the perceived quality they carry.

| # | mechanism | what it is | where it comes from in a diffusion system |
|---|---|---|---|
| 1 | **prior density** | having seen enough images that "a face" is cheaper than "a mistake" | 10^8 image–text pairs |
| 2 | **global coherence** | every part of the frame is conditioned on every other part | attention over all patches |
| 3 | **iterative correction** | the image is revised, not emitted once | 20–50 denoising steps |
| 4 | **structural grammar** | anatomy, perspective, cloth behaviour obey constraints | learned, reinforced by correctness RL |
| 5 | **style control** | line weight, palette, shading model, rendering finish | style axis, LoRAs, SFT |
| 6 | **prompt binding** | each named thing appears, once, where it was asked | cross-attention + long captions |
| 7 | **finish** | the last 10% that reads as "professional": line confidence, value structure, edge control | aesthetic RL + curated SFT |

Numbers 1, 4 and 7 are what the eye notices. Numbers 2, 3, 6 are what makes it
*usable*. ORIGIN's strategy is to take 2, 3 and 6 by construction, buy 4 from
explicit structure, and be honest that 1 and 7 are the hard ones.

## 2. Capability equivalence table

Status codes: **built** (in this repository, tested), **spec** (designed in this
dossier, not built), **absent** (not achievable by the stated route).

| Tsubaki capability | ORIGIN mechanism | status | honest gap |
|---|---|---|---|
| DiT global information exchange | every sheet is a function of the whole canvas plane; composition is evaluated per sample, so a hand and a shadow share one coordinate system | **built** | Global *consistency* does not imply global *plausibility*. Two sheets can be globally coherent and anatomically wrong. |
| Latent image representation | resolution-independent programs; the "latent" is the program, and it is inspectable | **built** | A program is not a compressed manifold. It does not interpolate like one: two nearby programs can be visually far apart. |
| Diffusion refinement | verification-guided search over composition and paint parameters (`refine`, 13 candidate frames) | **built** (small) | A 13-step coordinate descent is not a 50-step denoiser. It corrects framing, balance and coverage, not semantics. |
| Text–image alignment | prompt → contract (atomic claims with predicates) → sheet selection → predicate check | **spec** (`D` §7, `E` §7) | Predicates are geometric and colour-based. "A melancholy expression" is not verifiable internally without a model. |
| Anime-specific knowledge | an explicit lexicon: proportions in head units, cel shading, fringe/hair lock grammar, uniform construction, screentone | **built** (small) | A lexicon is a few hundred decisions. A model has billions. The lexicon's coverage is the ceiling on concept range. |
| Progressive resolution | render at the sampling rate; all geometry is in normalized units; line width scales with the long edge | **built** (measured: 2.56/255 mean difference between 1× and 2× downsampled) | Detail does not *increase* with resolution; it is sampled more finely. Real 4K illustration has detail that only exists at 4K. |
| Character consistency | identity is a record: hashed hair/skin/outfit colours plus a named rig; the same name is the same person at every seed | **built** | Consistency of *parameters*, not of *drawing*. A turned head is a different construction and can drift. |
| Reference generation | attribute-selective construction: extract palette, line weight, proportions from a reference into the sheet parameters | **spec** (`F` §4) | Requires a reference *analysis* stage. Without a feature model this is colour/stroke statistics, not semantic understanding. |
| Image editing | region-aware reconstruction: re-run only the sheets whose masks intersect the edit region; everything else is bit-identical | **spec** (`F` §3) | Works when the edit maps onto sheets. A free-form "make her older" has no sheet. |
| Aesthetic post-training | a measured rubric (coverage, balance, contrast, edge density) + one correction pass; best frame kept | **built** | Hand-chosen preference curves, not learned taste. It can prefer a well-composed frame; it cannot tell that a face is uncanny. |
| Correctness alignment | structural predicates: containment, count, symmetry, connectivity, relation | **spec** (`E` §7) | Needs the contract compiler; today only coverage/balance/contrast are checked. |
| LoRA conditioning | three tiers: index, fingerprint, distill-from-oracle (`H`) | **spec** + **built** (tier 0: the existing safetensors reader) | Tier 1 is weak. Tier 2 requires the base model, i.e. borrowing. |
| Text rendering in-image | font-outline sheets: glyphs as polygon programs, so text is exact rather than generated | **spec** | Actually a place ORIGIN can *beat* diffusion: vector glyphs are exact at any resolution, with no spelling errors. Worth building. |

## 3. What this buys, and what it does not

**Buys:**

- **Determinism and reproducibility.** Same prompt, same bytes, any machine, any
  resolution. A diffusion model cannot offer this; it is the single largest
  practical advantage ORIGIN has.
- **Edit locality.** Re-compositing one sheet leaves every other pixel
  bit-identical. `qtest` already enforces the same invariant for canvas
  expansion (0 changed channels).
- **Inspectability.** "Why is the arm there?" has an answer: a joint angle, a
  capsule radius, a z-order. There is no such answer inside a UNet.
- **Resolution independence.** No tiling, no upscaler, no seam.
- **Zero marginal cost per image** after the scene is authored, and no GPU.
- **Exact text, exact palette, exact line weight.**

**Does not buy:**

- **Texture and painterly richness.** A field engine produces what its operators
  can express. Fur, fabric weave, painterly brushwork and photographic material
  response are not in the vocabulary, and adding them one at a time is the
  actual work of the next year.
- **Concept range.** The lexicon covers what someone wrote. "A 1990s shoujo
  manga panel of a girl crying in the rain, screentone, hatching" is expressible
  only because those parts were built.
- **The last 10%.** Line confidence and value structure are craft. A rubric can
  detect a badly balanced frame; it cannot draw a beautiful one.

## 4. The one comparison that would matter

The claim worth testing is **not** "ORIGIN beats Tsubaki.3 on a beauty contest".
It is:

> On prompts whose content is inside ORIGIN's lexicon, ORIGIN achieves *higher
> structural adherence and perfect repeatability* at a fraction of the cost,
> while losing on texture and style range.

That is falsifiable, it is plausible, and `J-benchmark.md` is built to test
exactly it. If the structural half fails too, the architecture is wrong and the
dossier says so.
