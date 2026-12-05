# A — Research dossier

Every claim in this dossier carries one of three labels:

- **[established]** — published, replicated, standard. The mathematics is not in
  dispute.
- **[reported]** — a specific organisation's own account of its own system.
  Cited because it is the only public account, not because it was independently
  verified.
- **[proposed]** — an invention of this project. Not validated. Say so when
  quoting it.

If a number is not in one of these categories it does not appear.

---

## 1. Diffusion, flow matching, and transformers

| source | what it demonstrates | relation to ORIGIN | limits |
|---|---|---|---|
| Ho, Jain & Abbeel, *Denoising Diffusion Probabilistic Models*, arXiv:2006.11239 (2020) **[established]** | A generative model can be trained as a sequence of denoising steps; sampling is iterative refinement of noise. | Establishes that **iteration with a learned score** is a sufficient generation mechanism. ORIGIN keeps the iteration and replaces the score with an explicit field + verifier. | Says nothing about architecture, conditioning, or control. Iteration alone does not make images good. |
| Rombach et al., *High-Resolution Image Synthesis with Latent Diffusion Models*, arXiv:2112.10752 (2022) **[established]** | Most perceptual work happens in a compressed latent; diffusion there is cheaper and better than in pixels. | Explains why a pixel-space constructive engine is fighting uphill on *texture* while winning on *structure*. ORIGIN's answer is resolution-independent programs, not a latent. | The compression is itself learned from data. A non-neural engine has no equivalent codec. |
| Peebles & Xie, *Scalable Diffusion Models with Transformers*, arXiv:2212.09748 (2023) **[established]** | Replacing the U-Net with a transformer over image patches scales predictably with depth/width and improves FID at matched compute. | Separates the **functional properties** worth reproducing: global exchange, adaptive conditioning, patch-level tokens. ORIGIN reproduces *global exchange* by construction (a sheet is a function of the whole canvas; a coordinate is globally informed by every field), not by attention. | DiT's advantage is measured **with pretrained-scale data**. Removing the data removes the advantage; the architecture is not the prior. |
| Lipman et al., *Flow Matching for Generative Modeling*, arXiv:2210.02747 (2023); Liu et al., *Rectified Flow*, arXiv:2209.03003 (2022) **[established]** | A straight-path ODE between noise and data is a valid, often cheaper, generative objective. | Confirms that the *sampler* is separable from the *prior*. ORIGIN's refinement loop is a sampler over parameters, not over noise. | Same dependency: the velocity field is learned. |
| Shao et al., *DeepSeekMath* (GRPO), arXiv:2402.03300 (2024) **[established]** | Group-relative policy optimisation removes the critic by normalising rewards within a sampled group. | The mechanism Tsubaki.3 reports using. ORIGIN's analogue is group-relative **program selection**: sample k constructions, score them with the same verifier, keep the above-average ones as reusable assets. | Requires a reward signal. Without one, GRPO is noise. That is why §5 of `J-benchmark.md` matters more than the optimiser. |

**The separation that matters.** DiT's gains come from three things that are
usually conflated: (a) the transformer's global mixing, (b) the diffusion
objective's iterative refinement, (c) the data. ORIGIN can obtain (a) and (b) by
other means. It cannot obtain (c) without either training or borrowing. Every
honest design decision in this dossier follows from that sentence.

---

## 2. Tsubaki.3 — what the primary source says

Source: PixAI, *Tsubaki.3 Technical Report*, `pixai.art/tsubaki-3/report`,
published 2026-09-19 **[reported]**. Tagger 1.0: `huggingface.co/pixai-labs/pixai-tagger-v1.0`
**[reported]**.

What the report states, and what it does **not**:

| claim | status in the source | what it means for ORIGIN |
|---|---|---|
| ~500M anime image–text pairs collected, curated to ~50M | stated | The prior is 10^8-scale. A non-neural engine cannot match texture variety from 10^4 assets; it must win on control, consistency and editability instead, or borrow. |
| Three-stage filtering (metadata / heuristics / in-house classifiers), SSCD + FAISS dedup, dual captioning (tags and natural language), concept balancing | stated | Curation is a *design* activity, not a gradient. Parts of it (concept balancing, dedup) are directly portable to an asset corpus. |
| Progressive resolution 768 → 1024 → 1536; early phases learn composition and anatomy, the last phase learns fine linework, small accessories, lettering | stated | Confirms a **scale-separated** curriculum. ORIGIN's analogue is explicit: layout at low frequency, detail as separate sheets and passes, never as upscaling. |
| One shared backbone forks into text-to-image and reference-conditioned tracks | stated | Reference conditioning is a separate capability, not an emergent one. Gen 3 treats it as attribute-selective construction (`F-generation-3.md` §4). |
| SFT on ~30k auto-selected → ~7k human-curated images, uniform timestep schedule, 0% caption dropout | stated | Human taste is a 7k-item bottleneck, not a 50M-item one. That is encouraging for a system whose assets are also human-scale. |
| Two-stage RL: correctness first (four tracks: anatomy, multi-subject, interaction, text rendering), aesthetics second | stated | The two objectives **conflict**; the report says correctness RL alone collapses style. ORIGIN must keep them as separate verifiers with separate budgets. |
| GRPO-style; k candidates per prompt; CFG = 1.0; no KL term; plateaus in ~100 optimisation steps | stated | Test-time search with a small k is a legitimate substitute for a long training run *when the verifier is good*. |
| Post-training selection: checkpoints evaluated along the accuracy/beauty trade-off, best point shipped | stated | The trade-off is real and has no scalar optimum. ORIGIN exposes it as a parameter rather than hiding it. |
| Model size, parameter count, exact FID / preference numbers | **not stated in the public report** | Do not quote a parameter count or a benchmark number for Tsubaki.3. None is public. |
| Tagger 1.0: ~486M parameters, 1008×1008 input, 30,877 tags in six categories, micro-F1 0.6660 general / 0.9242 character | reported (model card + report) | A tagger is the one component that can be *used* rather than reproduced. It is a measurement instrument for ORIGIN's outputs, and it is what `tagllm/` is trying to approximate at 1/1000 the size. |

**The prompt finding.** PixAI's own guide (`blog.pixai.art/en/tsubaki-3-prompt-guide`,
2026-09-09) states that Tsubaki.3 responds to **prose descriptions**, that a
clause order of subject → action → camera → light → style works, that
prepositions and verbs carry more than adjectives, and that `(tag:1.5)` weighting
"is not a means of emphasis" on this model **[reported]**. This is a direct
conflict with `docs/prompt.md` and `server/rust/src/prompt.rs`, which implement a
weight-vote tag compiler. Both can be true at once: the compiler is a real
control surface for ORIGIN's own engine, and it is *not* the Tsubaki.3 dialect.
`E-generation-2.md` §7 keeps the existing interface and adds the prose path
alongside it rather than silently rewriting either.

---

## 3. Visual representation

| source | demonstrates | relation | limits |
|---|---|---|---|
| Dosovitskiy et al., *An Image is Worth 16×16 Words*, arXiv:2010.11929 (2021) **[established]** | Patch tokens + attention are a sufficient image representation for recognition and generation. | ORIGIN's equivalent token is a **sheet**, not a patch: a patch is a fixed grid cell, a sheet is a semantic object with its own field. | Patches are learned-free but content-blind; sheets need to be *constructed*, which is the hard part. |
| He, Sun & Tang, *Guided Image Filtering*, ECCV 2010 **[established]** | An edge-preserving local linear filter computable in O(1) per pixel. | Already the base of ORIGIN's styliser (`docs/engine.md` §2). Reused unchanged. | It is a filter, not a generator. |
| Burt & Adelson, *The Laplacian Pyramid* (1983) **[established]** | Multi-scale decomposition with band-limited residuals. | Justifies ORIGIN's resolution independence: a program is evaluated at the sampling rate, so "higher resolution" adds samples, not invented detail. | The pyramid does not create detail that the representation lacks. Neither does ORIGIN, and it says so. |
| Distance-transform normal maps (the technique popularised by the *Sprite Lamp* tool, 2014) **[established practice, not a paper]** | A 2D drawing can be lit as if it had volume by reading the distance to its silhouette as a height field and differentiating it. | This is the core of `cel_shade` in `gen2_field.cpp`. It is why a flat sheet reads as a lit form without a 3D model. | It produces plausible *rounding*, not correct anatomy or occlusion. Concave regions and self-shadowing are approximations. |
| Wang et al., *Image Quality Assessment: SSIM*, IEEE TIP 2004 **[established]** | A structural similarity index that correlates with human judgement better than MSE. | Used by the existing `qtest` suite, unchanged. | It penalises intentional stylisation; the suite already scores `lineart`/`manga` against their own intent. |

---

## 4. Program synthesis and constructive intelligence

| source | demonstrates | relation | limits |
|---|---|---|---|
| Ellis et al., *DreamCoder: Bootstrapping Inductive Program Synthesis with Wake-Sleep Library Learning*, arXiv:2006.08381 (2021) **[established]** | A system can grow its own library of abstractions by compressing solved programs, and the larger library makes later problems easier. | The strongest published evidence that **a growing program library substitutes for some of what parameters do**. ORIGIN's operator vocabulary is the same idea at a much smaller scale, applied to fields instead of list functions. | DreamCoder searches a symbolic space with a hand-written DSL and a hand-written recogniser. It does not produce pixels, and its library growth is measured on synthetic tasks. |
| Ellis et al., *Learning to Infer Graphics Programs from Hand-Drawn Images*, arXiv:1707.09627 (2018) **[established]** | Inverse graphics as program induction: recover a structured drawing program from an image. | Direct precedent for `induce()`: fit a target region with the smallest program from the current vocabulary. | Their search is over a fixed primitive set; so is `induce()`. It is not open-ended invention. |
| Lake, Salakhutdinov & Tenenbaum, *Human-Level Concept Learning through Probabilistic Program Induction*, Science 2015 **[established]** | A single example can support concept learning when the hypothesis space is compositional and priors are strong. | Supports the asset-corpus strategy: a handful of hand-built rigs plus strong compositional structure generalises further than the parameter count suggests. | "Hand-level" was on handwritten glyphs, not illustrations. Do not generalise the result. |
| Kulkarni et al., *Picture: A Probabilistic Programming Language for Scene Perception*, CVPR 2015 **[established]** | Scene understanding as inference over a generative graphics program. | The analysis-by-synthesis framing in `E-generation-2.md` §6. | Their renderer is 3D. ORIGIN's is 2D-native by requirement, which changes what "analysis" means. |
| Brunton, Proctor & Kutz, *Discovering Governing Equations from Data by Sparse Identification*, PNAS 2016 **[established]** | Sparse regression over a candidate library recovers compact governing equations from data. | The template for operator discovery by residual decomposition: propose a term from a parametric family, keep it only if it reduces description length. | Works when the truth *is* in the library. Open-ended invention is not solved by SINDy and is not solved here. |
| Rissanen, *Modeling by Shortest Data Description*, Automatica 1978 **[established]** | Description length is a principled selection criterion. | ORIGIN's acceptance rule: a new operator must pay for its own complexity in fit. | MDL needs a coding scheme; ours is a documented heuristic (`I-formalism.md` §5). |

**The honest position on "inventing new operations".** The system can:
(a) compose existing operators into new programs, (b) fit parameters of a
parametric family it was given, (c) *select* which family to add next based on
residual structure. It cannot, today, invent a mathematical operation outside
its family grammar. `G-autonomy.md` §3 states the boundary and what evidence
would move it.

---

## 5. Evaluation, and why most of it does not transfer

| source | demonstrates | relation | limits |
|---|---|---|---|
| Zhang et al., *LPIPS*, arXiv:1801.03924 (2018) **[established]** | Deep features predict human perceptual similarity better than SSIM. | Usable only if a feature network is present. ORIGIN does not ship one; when an external scorer is configured it is labelled external. | The metric *is* a pretrained network. Using it to claim "no pretrained models" would be self-contradictory. |
| Hessel et al., *CLIPScore*, arXiv:2104.08718 (2021) **[established]** | Image–text alignment can be measured without references. | Same caveat: it is CLIP. Reported as an external check, never as ORIGIN's own faculty. | Known to reward prompt-like captions over correct composition. |
| Xu et al., *ImageReward*, arXiv:2304.05977; Wu et al., *HPSv2*, arXiv:2306.09341 **[established]** | Human preference can be modelled as a reward. | The reason Tsubaki.3 can do aesthetics RL at all. ORIGIN's `rubric()` is a hand-built statistic, explicitly not this. | Preference models are biased toward the training distribution's taste; the Tsubaki report independently reports style collapse from exactly this. |
| Ghosh et al., *GenEval*, arXiv:2310.11513; Huang et al., *T2I-CompBench*, arXiv:2307.06350 **[established]** | Object count, attribute binding, spatial relation and colour can be scored automatically with detectors. | The right shape for ORIGIN's *contract* predicates: verifiable, per-claim, not a single scalar. | They require a detector. ORIGIN's internal predicates are geometric and colour-based; they are weaker and must be reported as such. |

---

## 6. Adapters

| source | demonstrates | relation | limits |
|---|---|---|---|
| Hu et al., *LoRA: Low-Rank Adaptation of Large Language Models*, arXiv:2106.09685 (2021) **[established]** | A frozen base plus a low-rank delta reproduces fine-tuning at a fraction of the parameters. | Explains precisely why a LoRA is architecture-bound: the delta is expressed in the base's basis. | Nothing in LoRA says how to move that delta to a different function class. There is no published method for it. |
| Hugging Face, `safetensors` format spec **[established]** | A header-only, zero-copy, non-executable tensor container. | The only safe format to accept from users. `.ckpt`/`.pt` remain refused (pickled code execution on load). | Reading tensors is not understanding them. |
| Ruiz et al., *DreamBooth*, arXiv:2208.12242; Zhang et al., *ControlNet*, arXiv:2302.05543 **[established]** | Identity and structure can be bound to a base model by training or by an auxiliary branch. | The *effect* ORIGIN must reproduce by other means: a persistent identity record, and structural conditioning respectively. | Both require the base model. ORIGIN's versions are parameter records and masks (`F-generation-3.md` §4). |

**Conclusion carried into `H-adapters.md`:** a LoRA cannot be "translated into a
non-neural generator" in general. What can be done honestly is (i) index it,
(ii) fingerprint its statistics, (iii) *distill its observable effect* by running
it against its own base model and fitting ORIGIN's style parameters to the
result. Tier (iii) requires the base model. Without it, the claim stops at (ii).

---

## 7. 2D animation production

Terminology and practice from Japanese commercial animation **[established
practice]**:

- **原画 (gen'ga)** — key animation: the drawings that define the extremes and
  the acting.
- **中割 (naka-wari) / 中間画** — in-between animation: drawings that interpolate
  between keys, usually with **timing charts (タイムシート)** specifying spacing,
  not uniform interpolation.
- **動画検査 (dōga kensa)** — animation checking: verifying line count, volume,
  registration and continuity before photography.

The important structural fact: in-betweens are **drawn in the drawing's own
parameter space** (a head turns through a constructed arc; a sleeve swings on an
arc), and the timing chart makes the spacing non-uniform. Blending two finished
frames produces the "dissolve" artefact that no production uses. This is why
`F-generation-3.md` interpolates the **rig**, not the pixels, and why the
`frame` parameter already moves joint angles rather than cross-fading images.

---

## 8. Claims this dossier does not make

1. That the current engine's output is comparable to Tsubaki.3. It is not; no
   measurement has been run, and the visible gap is large.
2. That any figure in this document is a benchmark of ORIGIN. The only measured
   numbers in this repository are in `docs/BENCHMARK.md`, `docs/tagllm.md`, and
   the 31 invariants under `server/cpp/gen2/`.
3. That operator induction is open-ended invention. It is greedy fitting inside
   a declared family grammar.
4. That a LoRA can be applied to a non-neural generator. See `H-adapters.md`.
5. That "no training" means "no borrowed knowledge". The pixels still come from
   arithmetic someone designed; the question is only *whose* and *how much*.
