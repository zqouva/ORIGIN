# J — Benchmark plan and the current measured state

Two things in one document: **what the images are actually made of, measured**
(§1 — that is what "horrible" translates to in numbers), and **the suite that
would settle the claims** (§2–§8).

Every number in §1 was measured on the frames in `bench/gen2/` by the script in
§1.4. Nothing here is estimated.

---

## 1. The honest baseline: what the current images are

### 1.1 The frames, read as measurements

### 1.1a Stage 0.5 result — measured, and it is a near-miss

Stage 0.5 shipped three things: region texture inside masks (folds, shade
planes, breakup), curvature/taper-modulated contour ink, and four new shaping
operators (`shear`, `twist`, `halfspace`, `sector`). The same three prompts were
re-rendered and re-measured against their Stage 0 counterparts:

| frame | flat | edge | p95C | σ(L) | target |
|---|---|---|---|---|---|
| portrait, Stage 0 | 0.795 | 0.060 | 24.9 | 23.4 | flat <0.45, edge >0.090 |
| **portrait, Stage 0.5** | **0.781** | **0.0655** | 29.2 | 24.8 | |
| roomface, Stage 0 | 0.816 | 0.0667 | 47.5 | 27.1 | |
| **roomface, Stage 0.5** | **0.717** | **0.0681** | 37.3 | 23.1 | |
| closeup, Stage 0 | 0.871 | 0.0640 | 96.7 | 17.7 | |
| **closeup, Stage 0.5** | **0.860** | **0.0627** | 92.3 | 17.3 | |

**The gate in `K-roadmap.md` was NOT met.** Flat area moved by 1–10 points
against a target of ~30; edge area is still a third of the target. Direction is
consistent across all three (flat ↓, edge ↑) but the magnitude is not close.

**Why, diagnosed from the two visual inspections:**

1. **The texture fills only 5–37% of the sheet.** Fold strands at 0.10–0.22 of
the period cover a fifth of the cloth; a single shade plane covers half of
nothing. The rest of every sheet is still one quantised colour.
2. **A mismatch between the texture's paint and the sheet's paint.** The slab on
the torso rendered as a *lighter* polygon crossed by a dark line (visible in
`s05_roomface.png`): the shade plane's gradient is computed on the texture
field, not the form, so it does not follow the body it is supposed to belong to.
3. **The folds read as rivets.** Three dark capsules on a skirt are not pleats;
a pleat is a value change along the *whole* length with a soft edge, which needs
a directional, curvature-following operator -- not a fixed pattern anchored at
the hip.
4. **The face is untouched.** Skin got two shade planes and three soft blobs;
the jaw is still a symmetric `capsule`, the lids are still ellipses, the eyes are
still two ovals. Defect #1 of §1.2 is exactly where it was.

Honest conclusion: **Stage 0.5 added the organs but not yet the mass.** The next
attempt has to fill the sheet (texture coverage as a property of the mask, not an
accident of strand spacing), and the face needs its own grammar, which is the
larger half of the remaining work.

### 1.1 Produced by `tools/imgstat.py` (numpy only; hand-rolled PNG decode), 640×800:

| frame | flat | edge | cols | meanC | p95C | σ(L) |
|---|---|---|---|---|---|---|
| `portrait.png` full figure, `shot=0.3` | 0.795 | 0.060 | 588 | 10.4 | 24.9 | 23.4 |
| `closeup.png` waist-up, `shot=0.72` | **0.871** | 0.064 | 1379 | 30.9 | 96.7 | 17.7 |
| `roomface.png` bedroom at night | 0.816 | 0.067 | 714 | 32.6 | 47.5 | 27.1 |
| `nightface.png` backlit, silver hair | **0.887** | 0.062 | 432 | 5.9 | 19.2 | 30.5 |
| `street.png` night, rain | 0.363 | 0.211 | 471 | 14.9 | 32.1 | 14.8 |
| `mug.png` still life | **0.970** | 0.008 | 185 | 7.6 | 14.4 | 12.8 |

`flat` = fraction of pixels whose luminance gradient is below 0.5 ΔE/px.
`edge` = fraction above 4 ΔE/px.

**Reading, in one line:** every frame is made mostly of areas of exactly one
colour. The mug is 97% flat; the close-up — the most detailed frame the engine
can produce — is **87% flat and has *fewer* edges than the full figure**, because
scaling the rig up does not add detail, it only enlarges the same few shapes.
That is the numeric form of "AI-like": uniform fields separated by hard edges,
with no intermediate structure. It is a **flag**, not an illustration.

The comparison that matters is internal: `closeup` uses the most aggressive
settings available (`contrast=1.16`, `sat=1.15`, `detail=1.40`) and buys
chroma (p95 96.7) but *loses* flatness (0.871 vs 0.795) and σ(L) (17.7 vs 23.4).
The parameters trade one defect for another because they cannot add structure.

### 1.2 The seven specific defects, with cause

| # | what you see | measured sign | root cause in the code | fixable by |
|---|---|---|---|---|
| 1 | Barbie-like face, mannequin proportions | head too small for a `shot=0.6` face; jaw a symmetric U; eyes 0.045u wide | rig constants in `add_figure`; face built from `ellipse` + `capsule` only | face grammar: asymmetry, inner-lid shape, cheek planes (new operator family) |
| 2 | Dead flat fields | flat area 0.79–0.97 | cel path quantises to 3 bands; grade has one global `contrast` | paint disambiguation: per-region texture, occlusion streaks |
| 3 | Clean vector edges everywhere | edge area 0.06 on a portrait | one contour operator: uniform width, single colour | line-quality operator: pressure, taper, gap, doubling |
| 4 | Tube limbs, no articulation | shoulder ball visible, elbow line across a sleeve | `capsule` joints, `smin` welding at fixed `k` | joint grammar: deltoid, olecranon, wrist taper |
| 5 | Hair as a wig | fringe reads as a comb; symmetric side locks | 5 polygonal locks + a cap | hair grammar: layered clumps along flow lines |
| 6 | Background reads as a backdrop | the studio wall is one ramp; the floor one band | `cover_rect` + one floor ramp + one ellipse shadow | depth cues: scale variation, value falloff, occlusion |
| 7 | V-neck collar cut like armour | wedge to the sternum, hard edge | single `poly`, then `sub` | collar grammar: lapel plane, fold, thickness |

Defects 1, 2 and 4 are the three that make it read as *machine-made*.

### 1.3 What cannot be fixed by parameters

No combination of `shot`, `temp`, `contrast`, `sat`, `detail`, `pal` or `shade`
removes a flat field, because flatness is what the paint model *is* when it has
no more than three bands. Changing the numbers cannot give an operator that does
not exist. That is the honest statement: **the current output is the ceiling of
the current operator vocabulary, not a tuning failure.** Two frames were
re-rendered with aggressive settings during this work (`closeup.png`,
`nightface.png`); both stayed flat. The measurement agreed with the eye.

### 1.4 Reproduce

```sh
# render
/tmp/gen2_render '<description>' out.png 640 800 <seed>

# measure (no dependencies beyond numpy, already in ./.venv)
./.venv/bin/python tools/imgstat.py bench/gen2/*.png
```

Measured output, as committed:

```
frame                              size   flat    edge   cols  meanC   p95C  sigmaL
portrait.png                 640x800    0.795  0.0604    588   10.4   24.9    23.4
street.png                   640x800    0.363  0.2114    471   14.9   32.1    14.8
mug.png                      640x800    0.970  0.0082    185    7.6   14.4    12.8
closeup.png                  640x800    0.871  0.0640   1379   30.9   96.7    17.7
nightface.png                640x800    0.887  0.0618    432    5.9   19.2    30.5
roomface.png                 640x800    0.816  0.0667    714   32.6   47.5    27.1
```

`tools/imgstat.py` is the script that produced §1.1. It decodes PNG without
Pillow (zlib + the five filter types), converts sRGB → linear → CIELAB, and
reports flat area, edge area, quantised colour count, chroma statistics and
luminance spread.

### 1.5 What "good" would look like

Targets for a *competent* illustration of the same subject, stated so they can
be failed:

| metric | current | target | why that number |
|---|---|---|---|
| flat area, deciduous subject (mug) | 0.97 | **< 0.55** | a painted surface plus a lit background is rarely more than half uniform |
| flat area, portrait | 0.79 | **< 0.45** | skin has tonal variation, cloth has folds, the ground is graded |
| edge area, portrait | 0.060 | **> 0.090** | hair, lashes, folds and cloth seams are more edge than a clean silhouette |
| p95 chroma, portrait | 25 | **> 40** | a lit figure has saturated accents (iris, lips, cloth) |
| σ(L), portrait | 23 | **28–45** | value range used deliberately, not clipped by a 3-band quantiser |

These are proxies, not taste. They are chosen because they are *caused* by the
defects in §1.2, so improving the engine must move them, and a change that
improves only the number without improving the picture will be visible as a
different kind of flatness.

---

## 2. The claims under test

| id | claim | falsified if |
|---|---|---|
| C1 | deterministic: same request → same bytes | any byte differs across runs of the same build |
| C2 | resolution-independent: a 2× render downsamples to the 1× render | mean difference > 8/255 at 2×, 12/255 at 4× |
| C3 | structural adherence for in-lexicon prompts | any verified claim violated on a held-out prompt |
| C4 | edit locality | any pixel outside the region changes |
| C5 | CPU-only, sub-second at 640×800 | it is not |
| C6 | quality parity with a trained model | ORIGIN loses on both adherence and preference — or wins on neither |
| C7 | discovery improves held-out fit | held-out fit does not rise over N accepted changes |

## 3. Internal metrics (always available, no model)

```
flat_area, edge_area, colours_q, meanC, p95C, sigmaL     (tools/imgstat.py)
coverage, balance, contrast, edge, colourfulness         (gen2 metrics)
claim_rate      verified claims / total claims
fallback_rate   prompts that hit the generic composition
time_ms, peak RSS, png_sha256
```

## 4. External instruments (chelsonly when configured, always labelled `external`)

The honest instruments for anime, in order of usefulness per unit of effort:

| instrument | what it gives | cost | status here |
|---|---|---|---|
| **PixAI Tagger 1.0** (`huggingface.co/pixai-labs/pixai-tagger-v1.0`) | 30,877-concept tag predictions → concept recall/precision against the prompt | ~1.9 GB download, CPU-feasible | not downloaded |
| **OneIG-Bench** (NeurIPS 2025 DB, arXiv 2506.07977) | 245 **Anime and Stylization** + 244 Portrait prompts, English/Chinese; alignment, text rendering, style, diversity, reasoning | judge model **Qwen3-VL-8B-Instruct** (or Qwen2.5-VL); style encoder `xingpng/OneIG-StyleEncoder`; needs GPU for the judge | not runnable here |
| **TIIF-Bench** | 5,000 prompts with per-attribute yes/no questions, style-control and text-rendering slices | VLM judge | not runnable here |
| **UniGenBench++** | fine-grained taxonomy: attribute (quantity/expression/material/colour/shape/size), action, layout, relationship, reasoning | VLM judge | not runnable here |
| **ViStoryBench** | story/multi-frame character consistency, anime among the styles | VLM judge | not runnable here |
| **MMIG-Bench** | explainable aspect-level metrics for T2I *and* personalised generation (18 models compared) | VLM judge | not runnable here |
| **GenEval / T2I-CompBench** | counting, colour, position with detectors | GPU | not runnable here |
| CLIPScore / ImageReward / HPSv2 | alignment and preference | GPU | not runnable here |

**The one that matters most is the tagger**, because it is the only instrument
that turns a frame into evidence in the same vocabulary the prompt is written
in, and it is the smallest download. The plan: run ORIGIN's frames and a
baseline's frames through the tagger, compute per-concept recall, and report it
alongside the internal metrics. That measurement does not need a GPU to be
*interpreted*, only to be run at speed.

**Every one of these is a pretrained model.** Using them does not violate the
no-pretrained-model rule for *generation*, but the report must say "a pretrained
tagger measured this", every time, or the claim "no pretrained models" becomes a
lie by omission.

## 5. Slices

| slice | size | construction | purpose |
|---|---|---|---|
| S1 lexicon | 60 | every grammar concept, one per prompt | vocabulary coverage |
| S2 composition | 50 | subject + background + prop + light | composition |
| S3 structural stress | 40 | two figures, relations, counts, in-image text | C3; the exact-count/text advantage |
| S4 out-of-lexicon | 30 | deliberately absent concepts | the ceiling — failure is the expected result |
| S5 repeats | 20 × 5 seeds | S1, five seeds | C1, C2, and whether seeds do anything |
| S6 OneIG-anime | 245 | the public Anime & Stylization prompt set, unchanged | comparability with published numbers |

S6 is the one that makes the comparison real: the prompts are public, other
models have published scores on them, and using them removes the "you wrote
prompts your system can draw" objection.

## 6. Protocol

1. Prompts frozen before any run; removals logged.
2. 70/30 split by prompt *family*, not by prompt.
3. Seeds must matter or be documented as cosmetic.
4. Every run reported, including failures and timeouts.
5. Distributions, not best frames.
6. **Two resolutions always** (640×800 and 1280×1600) — C2 is a claim about the
   engine and is cheap to check.

## 7. Comparison with a strong baseline

Tsubaki.3 needs permission and access. Until then, the comparable baseline is an
open SDXL/Illustrious-class model on the same prompts and the same hardware
class. What must be reported together, or not at all:

- quality (human preference, 2AFC, N ≥ 200 per slice, with a "both bad" option);
- adherence (per-concept, via the tagger);
- cost (CPU vs GPU, seconds, memory);
- determinism (ORIGIN: identical; baseline: seed-dependent).

**No parity claim is made anywhere in this repository**, and none can be made
from the numbers in §1.1, which show the opposite.

## 8. What can run today

| | status |
|---|---|
| C1, C2, C5 | measured — `gen2_tests` 31/31 |
| §1.1 frame statistics | measured — `tools/imgstat.py` |
| C3 | partial — four global predicates, no claim compiler |
| S4 fallback rate | measurable now; expected high |
| S6 with published numbers | needs a VLM judge (GPU) |
| C6, C7 | not runnable here, not run |
