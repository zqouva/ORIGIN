# D — The invention: ORIGAMI

**ORIGAMI** — *stratified 2D fields under verification-guided construction.*

One sentence: **a picture is a stack of flat programs over the canvas plane, and
its quality is whatever survives explicit verification.**

The name is not the invention. The following pages are the mechanism: what is
represented, how a frame is produced, where quality comes from when there are no
gradients, and exactly where the approach fails.

---

## 1. The problem, stated exactly

A diffusion model is a learned prior over image statistics plus an iterative
sampler. Remove the prior, keep the sampler, and you get noise. Remove the
sampler, keep the prior, and you get a one-step blur. Neither half is the
product; the product is the pair.

ORIGIN has no 10^8-image prior and will not train one. So it must supply the
same *functional* ingredients from somewhere else:

| ingredient the prior supplies | where ORIGAMI gets it |
|---|---|
| a distribution over plausible configurations | an explicit **structure grammar**: proportions in head units, composition rules, lighting rigs, a lexicon of constructions |
| dense appearance statistics (texture, material, brushwork) | **reusable assets**: authored or induced sheet programs, never a learned texture model |
| the ability to correct its own output | **verification predicates** plus search, not a score network |
| adaptation to a user's taste | **parameter records** (palette, line weight, rig) that can be edited directly |

That substitution is the whole bet. It trades *range* for *control* and
*repeatability*. It is a real trade, not a free lunch, and §10 says when it loses.

---

## 2. Representation: the sheet stack

The canvas is a continuous rectangle Ω ⊂ R², sampled at output resolution. A
frame is not an image first; it is a finite ordered list of **sheets**

```
F = ⟨S₁, S₂, …, Sₙ⟩ ,   Sᵢ = (Mᵢ, Pᵢ, βᵢ, αᵢ, wᵢ, κᵢ)
```

| field | meaning |
|---|---|
| `Mᵢ : Ω → R` | **mask**: a signed distance field. Negative inside. Built from a program tree (§3). |
| `Pᵢ : Ω × R × R² → RGB` | **paint**: how the sheet is coloured at a point, given its distance and distance gradient. |
| `βᵢ` | **blend**: normal, multiply, screen, add. |
| `αᵢ` | **opacity**. |
| `wᵢ` | **contour width** — the sheet's own ink line, drawn on both sides of its silhouette. |
| `κᵢ` | **inflate**: the pixel scale at which the sheet is treated as a rounded volume (§4). |

Compositing is the painter's algorithm, in list order:

```
C₀(p) = ground
Cᵢ(p) = blend(Cᵢ₋₁(p), Pᵢ(p), aᵢ(p)·αᵢ, βᵢ)
aᵢ(p) = clamp(½ − Mᵢ(p)/δ, 0, 1)          δ = pixel width (+ feather)
```

**Why a stack and not a canvas.** A canvas has no parts. A stack does: every
pixel knows which sheet drew it, which is what makes an edit local, a report
truthful, and a re-render deterministic. The stack is also the medium's own
structure — cel animation, screentone manga, and digital painting are all
layer stacks; the representation is not an analogy, it is the artefact.

**Not a 3D scene.** There is no camera, no z-buffer, no ray, and no world space.
Sheets have paint order, not depth. `shot` is a scale and a crop; `light` is a
2D rig applied to per-sheet normals. The moment a sheet needs a world position,
the engine has stopped being 2D and this design no longer applies.

**Not noise.** There is no noise field driving content. Deterministic value
noise appears in exactly two places: paper grain and surface breakup, both
post-multiplied at low amplitude. The content is placed, not sampled.

---

## 3. Field algebra: masks are programs

A mask is a postfix tree over a small typed vocabulary:

```
primitive  : disk(c,r) | ellipse(c,rx,ry) | box(c,h,k) | capsule(a,b,r₀,r₁)
           | polygon(pts) | halfplane(a,b) | const(v)
combine    : union | intersection | difference | smooth-union(k)
transform  : offset(r) | translate(d) | warp(amp,freq,φ) | mirror(x₀)
```

Evaluation returns a signed distance in pixels. The tree is the unit of reuse,
inspection, and search. `smin` welds parts so a shoulder is one surface rather
than two capsules announcing their seam; `warp` is what makes hair and cloth
move without re-authoring the shape; `mirror` costs one node instead of two.

**The vocabulary is not fixed.** §8 describes how new nodes are proposed and
accepted. What is fixed is the *shape* of a node: a local, continuous,
differentiable-ish function of position with a bounded parameter set. That
restriction is deliberate — it is what keeps evaluation O(nodes) per sample and
keeps every frame reproducible.

---

## 4. The mechanism that makes flat art read as form

This is the most important twenty lines in the engine.

A flat cut-out has no volume, so lighting it directly produces a sticker. What a
2D illustrator actually does is *draw* the terminator: the shadow boundary is
placed by hand where a rounded form would turn away from the light. ORIGAMI
computes that boundary instead of drawing it, from the sheet's own distance
field:

```
t(p)  = clamp(−M(p) / κ, 0, 1)             0 at the silhouette, 1 deep inside
h(t)  = √(1 − (1−t)²)                      a quarter-round cross-section
h'(t) = (1−t) / max(h, ε)                  slope, unbounded at the rim
n(p)  = normalize( (∇M(p) · h'(t) · s, 1) ) a surface normal from a flat drawing
λ(p)  = max(0, n · L)                       Lambert against the rig's key
```

`λ` is then quantised into two or three bands for cel work, or used smoothly for
`cg`/`photo`. Three consequences:

1. **Roundness without geometry.** A capsule arm gets a cylindrical falloff; a
   large torso gets a broad one; a thin lock gets almost none. `κ` is per sheet,
   so the artist controls how "thick" each part reads.
2. **The rim is free.** `n.z → 0` at the silhouette, so a rim term
   `(1−n.z)^k` separates the sheet from the ground exactly where a real key light
   would. This is why the figure does not merge into the background.
3. **It is still 2D.** No depth is stored or inferred. The "volume" is a
   one-dimensional function of distance-to-edge, which is why concave regions and
   self-shadowing are approximations — stated plainly in `I` §7.

This technique is standard in sprite tooling (distance-transform normal maps);
what ORIGAMI adds is applying it *per layer of a constructed stack*, with `κ` as
an authored parameter and ink drawn from the same field.

---

## 5. The generation process

```
generate(request):
  1. parse      request → tokens + art direction        (unchanged grammar)
  2. compile    tokens + directions → contract          (§7, spec)
  3. compose    contract → sheet stack                  (§6)
  4. refine     search over composition knobs, scored    (§9)
  5. raster     one pass per sheet, bbox-clipped         (§2)
  6. grade      palette, contrast, saturation, fog, grain
  7. verify     predicates on the finished frame         (§7)
  8. report     sheets, nodes, coverage, balance, score
```

Steps 1, 3, 4, 5, 6, 8 are implemented. Step 2 exists only as the current
tag→parameter compiler; the claim-bearing contract is specified and not built
(`E` §7). Step 7 implements four global predicates; per-claim predicates are
specified.

**Nothing in the loop is stochastic.** Given the same request the same sheets are
built, the same raster is produced, and the same predicate values are measured.
`refine` is a deterministic coordinate descent, not a random search. This is a
deliberate property, not an accident: it is what allows a verified frame to be
cached, diffed, and re-used as an asset.

---

## 6. Composition: how a prompt becomes a stack

Composition is a **grammar**, not a lookup table of scenes. The current grammar
(full detail in `E` §6) has four productions:

```
frame    : background  subject?  prop*  effect*
subject  : figure | still-life
figure   : rig     ← proportions in head units, pose from joint angles
           body    ← welded union of torso/limbs/hands/feet
           clothing← top, skirt, sleeves, boots as separate sheets
           head    ← skull + jaw + ears, one contour
           face    ← eyes, lashes, brows, nose, mouth, blush (no ink)
           hair    ← skull cap, fringe locks, side locks, sheen
background: value structure + horizon + two or three placed props
effect   : rain | snow | light shaft | glow | contact shadow
```

Each production is a function from tokens to sheets. `shot` scales the rig and
crops; `temp` selects the key tint and shadow hue; `shade` selects the paint
model; `expr` moves the rig's facial parameters; `frame` advances the pose phase.

**The important property is that the grammar is parametric, not enumerative.**
There is no "girl in a street at night" template. There is a rig, a set of
proportions, a lighting rig, a background grammar, and tokens that select among
them. That is what makes 10^3 combinations reachable from 10^2 decisions — and
what makes the ceiling visible: combinations outside the grammar do not exist.

---

## 7. Semantic conditioning: the contract

The current compiler turns `(mug:1.4), night` into seven numbers. That is
*control*, not *meaning*. The specified replacement keeps the numbers and adds
claims:

```
Contract := ⟨claim₁ … claimₘ⟩
claim    := { role,     // subject | attribute | relation | camera | light | style
              text,     // the user's words, preserved verbatim
              pred,     // a predicate over the rendered frame or the stack
              salience }// 0..1; how much a violation costs
```

Predicate families:

| family | example | evaluated on |
|---|---|---|
| `has(sheet)` | "a mug exists" | the stack |
| `count(sheet, n)` | "two characters" | the stack |
| `rel(a, b, above/left/behind/inside)` | "the cat is on the desk" | stack geometry |
| `attr(sheet, hue/width/coverage, range)` | "blue hair", "thick line" | stack + frame |
| `frame(coverage/balance/contrast, range)` | "subject fills the frame" | the raster |
| `absent(x)` | negative prompts | the stack |
| `ocr(text)` | in-image lettering | glyph sheets (exact, by construction) |

A claim that cannot be given a predicate is **reported as unverified**, never
silently dropped. That is the same honesty rule the current compiler follows for
unknown tags ("nothing is silently rewritten").

This is where ORIGIN can genuinely beat a diffusion model on a narrow axis:
`count` and `ocr` are *exact*, because the stack knows how many figures it built
and glyphs are polygons, not samples.

---

## 8. Where quality comes from without gradients

Five sources, in descending order of how much they actually contribute:

**Q1 — Structure.** Proportions, containment, and z-order are explicit. A head
cannot be 40% of the body because the rig says so. A hand cannot have six
fingers because it is authored with five. This is the largest and least
glamorous win: most "bad AI anatomy" is a structural violation that a rig makes
impossible.

**Q2 — Coherence.** All sheets share one coordinate system and one light rig.
There is no seam between the character and the ground because the contact shadow
and the character are placed by the same function.

**Q3 — Repetition.** Because the engine is deterministic and parametric, a frame
that passes verification is an *asset*. The 200th frame costs the same as the
first, and it cannot drift. Consistency is a property of the representation, not
of a sampler's luck.

**Q4 — Search.** Test-time compute against a verifier replaces some of what a
prior does. `refine` tries 13 compositions and keeps the best measured one. That
is small; the same loop with a better verifier is where most of the remaining
headroom is.

**Q5 — Borrowed knowledge.** Authored assets, user references, or an optional
external pixel backend. This is where texture and painterly finish must come
from if they are needed, and the docs label it every time (`E` §10, `H` §4).
Pretending otherwise would be the one dishonest move available.

**What is missing on purpose:** no learned texture prior, no style manifold, no
semantic embedding. Their absence is the reason the engine is inspectable, and
the reason its output looks like vector illustration rather than a painting.

---

## 9. Visual memory: the prior substitute

The store is not weights. It is a versioned corpus of four record types:

```
Operator   { name, family, params, cost, introduced_by, accepted_by, residual }
Program    { mask_tree, paint, tags, author, score_history, hash }
Rig        { name, proportions, joints, expression_set, identity }
Style      { name, paint_params, palette, line_weight, κ defaults }
```

Every record carries: a content hash, the verifier scores it achieved, the
benchmark slice it was evaluated on, and the evidence that justified adding it.
Records are **exported as text**, diffed like code, and rolled back by hash.

This is the substitution that makes the whole design coherent. A diffusion model
compresses 10^9 images into 10^9 weights and cannot tell you why. ORIGAMI
accumulates 10^4–10^6 *programs* and can print every one of them. It is a much
lower-entropy prior, which is precisely why it needs no GPU cluster and precisely
why it cannot match a model's texture range.

---

## 10. Failure modes, stated before they are found

| failure | cause | symptom | mitigation |
|---|---|---|---|
| **Vector look** | operators are smooth fields | everything reads as flat vector art | authored texture assets; limited brush operators; do not claim otherwise |
| **Lexicon ceiling** | grammar only composes what it knows | unusual prompts fall back to a generic composition | induction (§8 of `G`); report the fallback |
| **Anatomy by numbers** | rig proportions are averages | correct but stiff; no contrapposto beyond authored poses | pose library, spine curve, weight-shift parameters |
| **Occlusion errors** | no depth | a hand can pass "through" a sleeve | explicit z-order per limb; sheet-level occlusion masks |
| **Search overfit** | refine optimises global statistics | it can satisfy coverage by shrinking the subject into a corner | per-claim predicates; the rubric is a floor, not an objective |
| **Asset drift** | edited rigs diverge | "same character" slowly changes | content hashes; identity is a record, not a redraw |
| **Cost blow-up** | per-sheet evaluation | 10⁴ nodes × 10⁷ pixels | bbox clipping (implemented); node budget per frame |
| **Self-deception** | the verifier is the author's own | it passes its own tests | external baselines, held-out prompts, human spot checks (`J`) |

The last one is the one that kills projects like this. A system that grades its
own homework will always improve. `J-benchmark.md` exists to make that hard.

---

## 11. What ORIGAMI is not

- **Not a new mathematical primitive.** Distance fields, smin, normal-from-height
  and greedy set cover are all published. The contribution is the composition and
  the claim being tested.
- **Not a diffusion model in disguise.** There is no learned parameter anywhere
  in `server/cpp/gen2/`; every number is authored or searched, and the search is
  deterministic.
- **Not a 3D renderer.** No camera, no ray, no world space.
- **Not a procedural texture engine.** Content is placed by a grammar; the two
  noise calls are post-effects.
- **Not a claim of parity.** See `B` §3 and `J` §5.

---

## 12. Formal statement of the claim under test

> Let `C` be a contract over a prompt whose concepts are inside the lexicon.
> ORIGAMI produces a frame `F` with `pred(F, c) = true` for every verifiable
> `c ∈ C`, deterministically, in time `O(pixels · sheets · nodes)`, with zero
> learned parameters. It loses to a trained illustration model on texture
> fidelity and style range, and it wins on structural adherence, repeatability,
> edit locality, and cost.

Each clause is measurable. `J-benchmark.md` gives the measurement. The clause
that has *not* been measured is the win; the clause that has been measured is
the determinism and the resolution behaviour (31 invariants,
2.56/255 cross-resolution difference).
