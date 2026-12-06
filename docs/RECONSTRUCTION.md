# ORIGIN + VISCERA — Reconstruction Report (Stages E–H)

Date: 2026-12-06 · Branch: `arena/6a64a9ea-origin` · Base: `49e16de`
Companions: `docs/AUDIT.md` (Stage A), `docs/VISCERA-RESEARCH.md` (Stage D).

**Verification status for everything below:** there is **no Rust toolchain in
this sandbox** (`cargo`/`rustc` not found; rustup distribution unreachable),
so **`cargo test` was not run**. Rust changes were validated by code reading,
grep verification, brace-balance checks, and an independent Python mirror
render of the same landmark math (Pillow). Mirror images in
`renders/reconstruction/` are **Python mirror renders, not cargo-built Rust
output**. Every Rust capability below is therefore marked
*Implemented but not independently verified* unless stated otherwise.

## 1. What changed

- **New parametric anatomy module** (`construct/anatomy.rs`): limbs are now
  skeleton spines plus 1-D width profiles `w(t)` (Catmull-Rom over
  `(t, half_width)` knots), offset contours `spine ± n·w/2`, plus closed
  hand/foot outlines. Replaces linear-taper ribbons + ellipse hands/shoes.
- **New quadruped abstraction** (`construct/creature.rs`): one skeleton
  (spine/neck/skull/4 legs/tail) parameterised by species (ear shape, mane,
  antlers, tail profile, stripes, heaviness), with a sitting-pose variant.
  Fixes audit D1 (creatures drawn as bipeds).
- **Biped figure repair** (`construct/figure.rs`): profile arms, contour
  hands/shoes, anatomically placed face (eye line 0.58, almond sclera, larger
  iris, thick upper lash, brows 0.44–0.465, blush, repositioned nose/mouth),
  hair highlights/seams, 5-lock bangs, garment cut selected by noun
  (shirt = hip shell; robe/kimono/coat/cloak/dress = below-knee shell + sash
  + wide profile sleeves + deeper neckline), umbrella accessory with
  scalloped canopy, ribs, and translucency in paint alpha.
- **Solve routing** (`construct/solve.rs`): `Category::Creature` → quadruped
  builder; others → biped. Creature sizing from `units_wide/tall`, size-word
  multiplier, wider contact shadow.
- **Evaluator strengthening** (`construct/evaluate.rs`): quadruped anatomy
  branch (4 legs, head-forward, species markings), biped hands/feet check,
  `garment.shell` lookup (legacy `garment.shirt` fallback retained),
  umbrella presence + translucency measured from emitted paint alpha.
- **Street repair** (`construct/environment.rs`): bilinear window quads on
  near walls (`wall.window`), two off-centre lane marks converging on the
  vanishing point, lamp glow shells reduced 0.13·h → 0.055·h.
- **Lexicon** (`prompt/tags.rs`, `construct/paint.rs`): creature nouns
  tiger/lion/horse/deer/bear/rabbit (own nouns, not collapsed to "creature"),
  `robe` garment noun, `translucent/transparent/sheer` material attrs,
  `turquoise`/`cyan` colours (tag + hue + paint).
- **Tests**: new unit tests (anatomy 6, creature 3, figure 3) and integration
  tests (creature-not-biped, translucent-umbrella, robe-vs-shirt); benchmark
  gains tiger/robe_girl/umbrella_girl cases.

## 2. Why

Audit D1–D8 (see `AUDIT.md`): creatures were bipeds, limbs were sticks, faces
misplaced, hair flat, every garment the same shirt, street walls blank with
oversized glow discs, evaluator biped-hardcoded, lexicon missing the
directive's own reference nouns. The representation could not express the
requested subjects, so semantic changes (robe vs shirt, translucent vs opaque
umbrella, tiger vs girl) did not change structure.

## 3. Architectural requirement satisfied

- §11 (silhouette before shading): profile limbs + quadruped skeleton make
  the silhouette read as the intended body plan.
- §7 (structure precedes appearance): paint hangs on surfaces; style/colour
  changes do not rebuild geometry; ponytail↔loose and robe↔shirt change
  geometry, not just colour.
- §24 (structural generalisation): robe/shirt, translucent/opaque umbrella,
  tiger/girl, standing/sitting now propagate through the correct
  representations (garment cut, paint alpha, body plan, pose skeleton).
- §13/§25 (honest evaluation): new requirements measure constructed geometry
  and emitted paint, with evidence; no beauty score invented.
- §17 (non-neural): no neural dependency added; all construction is
  deterministic authored priors, labelled with provenance.

## 4. Files created

- `origin/src/construct/anatomy.rs` — profile sampling, limb/hand/foot outlines.
- `origin/src/construct/creature.rs` — quadruped abstraction + species params.
- `docs/AUDIT.md`, `docs/VISCERA-RESEARCH.md`, `docs/RECONSTRUCTION.md` (this).
- `renders/reconstruction/*.png` — **Python mirror renders** (see §12), not Rust output.

## 5. Files modified

`origin/src/construct/{figure,solve,evaluate,environment,mod,paint}.rs`,
`origin/src/prompt/tags.rs`, `origin/tests/{benchmark,requirements}.rs`.

## 6. Files removed

None. The redundant editor-side raster stack (`render/`+`raster/`+`image/`)
was left untouched (audit D10).

## 7. Algorithms implemented

- `profile_at`: 1-D Catmull-Rom over width knots, clamped ends.
- `limb_outline` / `profiled_limb`: offset-curve limb from spine + half-widths.
- `hand_outline`: single closed contour (wrist, palm, fingertip, thumb wedge).
- `foot_outline`: heel→sole→pointed toe→instep contour.
- `species_for` + `Critter::build`: species parameter set → skeleton → surfaces.
- Garment cut selection by noun; umbrella construction (shaft, scalloped
  canopy, 5 ribs, ferrule, `id/umbrella` port).
- Solve routing by category; evaluator quadruped branch; street windows/lanes/glow.

## 8. Mathematical representations

- Catmull-Rom → cubic (`c1 = p1 + (p2−p0)·t/6`); profile interpolation in 1-D.
- Offset contours `spine(t) ± n(t)·w(t)/2` with averaged-tangent normals.
- Bilinear interpolation on wall quads for perspective windows.
- Perspective lane offset `w·(0.025 + t·0.135)` converging on vanishing point.
- Alpha compositing (painter's order, supersampled scanline fill — pre-existing).

## 9. Memory and computational complexity

- Anatomy/creature: O(samples) per limb, one `Vec` per contour; negligible
  vs fill. No new large buffers.
- Render (pre-existing): O(surfaces × covered px) at supersample²; raster is
  `w·h·3` bytes. `to_rgb` clones the raster (pre-existing, unchanged).
- Evaluate coverage sampling: O(steps²) per garment check (steps 10–14).
- No unbounded recursion (tree rewriting is pre-existing, depth-bounded).

## 10. Tests executed

- `cargo test`: **not run** (no toolchain). New tests exist but are unverified:
  anatomy (6), creature (3), figure robe/umbrella/hands (3), requirements
  creature/umbrella/robe (3), benchmark tiger/robe_girl/umbrella_girl (3 cases).
- Executed instead: brace/paren/bracket balance checks on all 10 touched Rust
  files (all 0); grep verification of routing, role names, lexicon entries;
  Python mirror render of 4 scenes (robe+umbrella girl, shirt girl, tiger,
  sitting cat) — silhouettes read as intended body plans; robe hem below
  shirt hem; umbrella canopy translucent; tiger quadruped with stripes.

## 11. Benchmark results

Not run (no cargo). Benchmark now has 13 cases (was 10) with structural role
assertions for tiger/robe/umbrella. The >0.80 aggregate assert is unchanged
and remains **self-graded** (audit D9): it measures self-consistency, not
visual quality. Human visual inspection of Rust renders is still required.

## 12. Actual image outputs

- `renders/reconstruction/girl-robe-umbrella-mirror.png`,
  `girl-shirt-mirror.png`, `tiger-mirror.png`, `cat-sitting-mirror.png` —
  **Python (Pillow) mirror renders** of the new landmark math. They show the
  intended silhouettes (long robe + sash vs hip shirt; translucent umbrella;
  striped quadruped; sitting cat) but are **not** output of the Rust engine.
- `renders/bench/*` and `renders/construct/*` are pre-repair Rust renders
  (tube limbs, humanoid cat) and were **not** regenerated — no toolchain.

## 13. Known limitations

Stylised vector construction only. No photorealism, painterly brushwork,
fur/hair-strand simulation, cloth simulation, cast shadows, or light
transport. Occlusion is painter's order. Multi-subject interaction (girl
beside tiger in one frame) is placed by framing, not true spatial reasoning,
and has no benchmark case yet. Anatomy parameters are developer-authored
priors, not learned. Duplicated raster stacks remain (D10).

## 14. Unresolved problems

- No `cargo test` / Rust render verification in this session.
- Reference-quality gap (directive §15) remains large; this session improves
  structural coherence, not painterly/photographic quality.
- No visual acquisition (directive §14): `knowledge` records attempts but
  cannot derive profiles from images. Analysis-by-synthesis fitting is a
  research hypothesis (`VISCERA-RESEARCH.md` §1.5).
- Gen 0 COU/RSA naming still unmapped (L0 substrate preserved, not renamed);
  Gen 1 acquisition not wired to VISCERA; Gen 2/Gen 3 not implemented.
- LoRA/safetensors: inspection only, unchanged; no execution claim.

## 15. What must happen next

1. Obtain a Rust toolchain; run `cargo test`; regenerate `renders/bench` and
   `renders/construct` from Rust; human visual inspection.
2. Add a multi-subject benchmark case (girl + tiger + umbrella, the
   directive's reference scene) and verify relative scale/placement.
3. Stage I: fur/hair-strand organisation, cloth folds as paired ribbons,
   painterly appearance independent of structure.
4. Stage J: wire `knowledge` attempt records to VISCERA revision history;
   prototype contour-fitting acquisition (§1.5 hypothesis) before claiming
   any learned anatomy.

## Capability marks

| Capability | Mark |
|---|---|
| Parametric limb profiles (anatomy.rs) | Implemented but not independently verified |
| Quadruped abstraction + species params | Implemented but not independently verified |
| Biped face/hair/garment/umbrella repair | Implemented but not independently verified |
| Creature routing in solve | Implemented but not independently verified |
| Quadruped/hands/umbrella evaluator checks | Implemented but not independently verified |
| Street windows/lanes/glow repair | Implemented but not independently verified |
| Lexicon (tiger/robe/translucent/turquoise/cyan) | Implemented but not independently verified |
| Python mirror renders (4 scenes) | Implemented and verified (as mirror, not Rust) |
| `cargo test` / Rust renders | Not implemented (no toolchain) |
| Photorealism / painterly rendering | Not implemented |
| Learned anatomy / visual acquisition | Research hypothesis |
| Gen 2 autonomous capability / Gen 3 transfer | Not implemented |
| LoRA execution on non-neural architecture | Known failure (correctly not claimed; inspection only) |
