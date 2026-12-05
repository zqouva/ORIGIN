# K — Implementation roadmap

Constraints that shape the order:

1. **Do not destabilise Gen 0 / Gen 1.** `aai.rs` and its tests are the
   architecture; visual work is one capability project. Nothing here edits the
   COU/quotient code until stage 5, and then only additively.
2. **Every stage ends at a gate that can fail.** A stage that cannot fail is not
   a stage.
3. **No dependency is added for convenience.** The whole engine is C++20 +
   the already-vendored stb. That stays true.

---

## Stage 0 — done

- Native 2D engine (`gen2`): sheet stack, field algebra, 8 paint models,
  compositor, contour ink, cel normals.
- Composition grammar: 3 backgrounds, figure rig, still life, effects.
- Refinement: 4 predicates, 13-step deterministic search.
- Induction: greedy mask cover + coordinate descent.
- 31 invariants, CLI renderer, C ABI, build integration.
- **Raumarcher deleted.** The ABI, routes, client and prompt grammar unchanged.
- **Gate passed:** `gen2_tests` 31/31; `qtest` PASS (stylise/expand unaffected);
  `origin_generate` exported; deterministic and cross-resolution invariants hold.

## Stage 0.5 — the structure that is actually missing (do this first)

The measurement in `J` §1 says where the quality goes: the frames are 79–97%
flat area with a uniform contour and no intermediate structure. Three of the
seven defects cannot be reached by any parameter, because the operator does not
exist. In order of how much they would change the picture:

1. **Region texture** — a paint operator that composes an authored micro-program
   *inside* a sheet's mask (fabric folds, skin tonal planes, surface breakup) at a
   scale relative to the sheet, not the canvas. This is the single change that
   moves `flat_area` for the first time.
2. **Line quality** — contour width that varies with curvature and pressure,
   with taper, gaps and doubling at corners, replacing the one uniform `ink`
   width. This is most of what reads as "hand-drawn".
3. **Face and joint grammar** — inner-lid shape, cheek planes, asymmetrical jaw,
   deltoid/olecranon/wrist shaping instead of capsule ends. This is most of what
   reads as "not a mannequin".

**Gate:** on the same six frames, `flat_area` must fall below the §1.5 targets
*and* `edge_area` rise, **and** a human looking at the frames must rank them
better in a 2AFC against the Stage 0 renders (N ≥ 40). A change that moves the
numbers without winning the preference is a failure, not a success.

## Stage 1 — contract compiler (the missing half of conditioning)

Build the claim/predicate layer of `D` §7 and `E` §7.

```
prompt → {claims[]} → predicate set → composed scene → verify → repair
```

Work items:

1. Claim parser for the prose dialect **in addition to** the tag compiler.
   Prose is what Tsubaki.3 responds to (`A` §2); tags remain ORIGIN's control
   surface. Neither replaces the other.
2. Predicate evaluators: `has`, `count`, `rel`, `attr`, `frame`, `absent`,
   `ocr`.
3. Salience-weighted violation report (not a single score).
4. A repair table: violation class → permitted edits, with a cost.

**Gate:** on a 50-prompt set, `claim_rate ≥ 0.9` for in-lexicon prompts, and
every violation names the claim and the sheet. If `claim_rate` is not better
than the current tag compiler's implicit behaviour, the layer is not earning its
place and is removed.

## Stage 2 — real verifier

The rubric is four global statistics. Replace it with a per-claim verifier and
keep the global one as a floor.

1. Per-claim predicates drive search (not one scalar).
2. A holdout split inside `refine` so the search cannot tune to its own cases.
3. Report `fit` and `holdout` side by side.

**Gate:** C7 of `J` — held-out fit must improve over 20 accepted changes, or the
acceptance rule is wrong and gets rewritten.

## Stage 3 — memory

`VisualMemory` (`D` §9): records, content hashes, evidence, export as text.

1. Operator / Program / Rig / Style records.
2. Content-addressed store on disk (SQLite is already in the stack).
3. Export/import as human-readable files; diff and revert.
4. Identity records wired to `charhair/skin/outfit` so `F` §4 is real.

**Gate:** export → edit → reimport reproduces a frame byte-identically; revert by
hash works after 100 records.

## Stage 4 — animation (Gen 3 begins)

1. Key store and channel interpolation (Catmull-Rom, per-channel tension).
2. Timing-chart evaluator (on twos/threes, holds, snaps).
3. Pose → `Request` lowering (the prototype already uses a phase; replace it).
4. 動画検査 checks (`F` §6): registration, volume, line count, identity,
   silhouette, prop continuity.

**Gate:** a 24-frame shot with no registration jump > ε and no volume jump; a
human flip-through passes. If flip-through fails, the rig is the problem, not
the interpolator.

## Stage 5 — COU integration (the architecture, additively)

Add `Ty::Field` and `Ty::Colour` to `aai.rs` with `Cou`s that wrap the gen2
operators. Then RSA search composes programs over the *same* type system that
already exists, and EQM's evidence accounting applies to visual discoveries.

**Gate:** `acquisition_finds_a_two_unit_program_and_generalises` still passes,
plus one new test where a visual program is acquired and reused. No existing
test may be weakened.

## Stage 6 — analysis and adapters

1. `analyse(ref)` (`F` §4): palette, line weight, value structure, proportions.
2. Reference-guided construction.
3. LoRA tier 1 fingerprint, then tier 2 distillation (`H` §3–4).
4. Style records become first-class assets.

**Gate:** a tier-2 distillation reproduces a held-out adapter's signature better
than the un-adapted engine, with the provenance recorded. If it does not, tier 2
is reported as failed, not softened.

## Stage 7 — discovery (the long one)

1. Residual classifier and family table (`G` §3).
2. MDL acceptance with a logged λ.
3. The full loop with holdout and rollback.
4. Re-run Stage 2's gate with the enlarged vocabulary.

**Gate:** C7 again, on a vocabulary that grew. This is the only stage that
directly tests the brief's central question.

---

## Risks, in order of how likely they are to kill the project

| risk | likelihood | mitigation |
|---|---|---|
| "Vector look" ceiling is lower than expected | **confirmed by measurement** | Stage 0.5; do not claim parity; measure honestly |
| Adding structure makes render times explode | medium | texture is bbox-local and cached per sheet; keep the node budget |
| The face never stops looking like a mannequin | medium | treat the face as its own grammar with its own operator set, not as a body part |
| Lexicon growth is manual and slow | high | induction + residual classification; accept that this is the real work |
| The verifier is too weak to guide search | high | per-claim predicates; external scorers labelled external |
| Rigidity reads as "not art" | medium | pose library, spine curve, line-quality parameters |
| Stage 5 integration destabilises Gen 0 | low | additive types only; existing tests are the gate |
| Scope creep into a 3D renderer | low | the representation forbids it: no camera, no depth |

## What is explicitly not on the roadmap

- Training a diffusion model. That is the dependency this architecture exists to
  avoid, and `pipeline/` already documents it as a separate path.
- A general-purpose image editor with layers and filters. The studio edits
  *sheets*, not pixels.
- Matching Tsubaki.3 on texture. The architecture cannot, and pretending
  otherwise would waste the only resource that matters here: credibility.
