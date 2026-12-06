# VISCERA — Representation Research (Stage D)

Status key used throughout: **[verified]** = implemented in this repo and
measured · **[hypothesis]** = reasoned, not yet implemented · **[rejected]** =
considered and not chosen, with reason. No citations are fabricated; methods
are named by their standard names and the mathematical facts used are stated
inline so they can be checked without a library.

## 0. The actual problem

Produce, from a natural-language description, a 2-D image whose *silhouette*
already reads as the requested subject before any shading (directive §11):
a person must look like a person, a tiger like a tiger. The previous engine
failed this not because its shading was weak but because its representation
of a limb was "a ribbon of linearly decreasing width" and of a creature was
"the biped function". Representation first, appearance second (§7).

## 1. Candidate representations

### 1.1 Boundary representation — closed cubic contours **[verified, retained with repair]**

A shape is a closed cubic Bézier/Catmull-Rom path in pixel space; rendering
is non-zero-winding scanline fill (already in `construct/curve.rs` +
`render.rs`).

- *Solves:* exact silhouette control (jawline, hem, negative space between
  arm and torso, pointed hair tip); local revision (move one lock's landmarks,
  nothing else changes); O(boundary) storage.
- *Math:* Catmull-Rom spline through landmarks, converted to cubics
  (`c1 = p1 + (p2−p0)·t/6`); flattening error bounded by subdivision count.
- *Cost:* fill is O(surface bbox pixels) at supersample² — the dominant cost
  of the whole engine, unchanged by representation choice.
- *Limits:* no inherent "inside" volume or surface normal field — shading
  must be authored per surface (gradient direction, highlight ribbons) rather
  than derived. Occlusion is painter's order, not depth.
- *Why retained:* for stylised 2-D illustration targets (anime, vector,
  painterly shapes) the silhouette *is* the content. The previous failure was
  authored landmark choices (linear-taper ribbons, ellipse hands), not the
  boundary representation itself. Repair = better landmark generation
  (§2), which is what this session implements.

### 1.2 Continuous implicit fields (SDF / scalar field + level set) **[rejected as primary]**

Shape = zero level set of a scalar field, e.g. smooth-min union of capsules.

- *Solves:* smooth blending at joints automatically; easy CSG.
- *Math:* `smin(a,b,k)` polynomial smooth minimum; marching squares extraction.
- *Cost:* field evaluation per pixel per primitive — at 640×480×SS3 ≈ 2.8M
  samples × primitives; extraction adds a pass. More expensive than fill.
- *Limits (fatal for this target):* the level set of a union of convex-ish
  solids cannot express concave authored detail (jaw notch, cloth hem corner,
  strand tip, negative space *inside* a silhouette concavity) without adding
  more primitives — which is exactly the failure mode of the pre-reconstruction
  engine described in the README ("silhouettes were unions of tubes"). Sharp
  features require non-smooth fields, losing the blending benefit.
- *Verdict:* useful inside a limb cross-section model (§2 uses profile
  widths, the 2-D analogue), wrong as the global representation.

### 1.3 Constructive geometry / shape grammars **[partially verified]**

Fixed grammars per noun category (the old `biped` preset) **[rejected]**:
semantics could scale but never restructure, and every new subject needs a new
hand-written grammar — directive §5 forbids this as the general mechanism.

Seeded rewriting (L-system-like branching for trees, repeated window grids
for buildings) **[verified, retained]**: repetition with variation is the
right tool for *repeated* structure, and it is already parameterised by seed
rather than enumerated instances.

### 1.4 Parametric anatomical model (skeleton + width profiles) **[verified this session]**

A body plan is a skeleton (joint positions from proportions + pose angles)
plus, per segment, a *width profile* `w(t)`, `t∈[0,1]`, sampled at landmarks.
The contour is the offset curve `spine(t) ± n(t)·w(t)/2` closed at the ends
and smoothed. This is the 2-D boundary analogue of a generalised cylinder
with a *nonlinear* radius function.

- *Solves D2:* deltoid bulge, forearm taper, calf bulge are properties of
  `w(t)`, shared by arms/legs/quadruped legs/tails with different profiles —
  one mechanism, many body plans. Changing pose changes the spine; changing
  species changes profiles + skeleton proportions; neither touches paint.
- *Math:* spine = polyline through joints (with mid-joints inserted at profile
  extrema); normals from averaged tangents; Catmull-Rom through offset points.
  Profile defined by control widths at fixed t-knots, interpolated by
  Catmull-Rom in 1-D — same spline machinery as contours, reused.
- *Cost:* O(samples) per limb; negligible vs fill.
- *Limits:* still a "tube with shaped radius" per limb — cannot express
  pectoral/deltoid *separation* lines or finger individuation. Those are
  surface-detail marks (seam strokes), honestly labelled as such.
- *Interaction:* appearance (§3) reads the same spine/profile: highlight
  ribbon offset toward the light side by a fraction of `w(t)`.

### 1.5 Image-space reconstruction / analysis-by-synthesis **[hypothesis, future]**

Optimise landmarks so the raster matches a target (reference image or
evaluator predicates). The current `revise` loop is a 1-D special case
(coordinate ascent over named controls). Full landmark optimisation is the
credible path to *acquired* anatomy (§14 of directive): fit skeleton/profile
parameters to reference silhouettes extracted by edge/contour tracing, record
the fitted parameters + residual as an experiment in `knowledge`. Not
attempted this session — needs a reference corpus and a contour extractor;
stated as the next research step, not claimed.

### 1.6 Neural / diffusion generation **[rejected by directive §17]**

Out of scope as foundation. Also note the honest capability gap: no
non-neural method known to us reaches trained-image-model quality on open
prompts. The milestones here are structural coherence and semantic fidelity
at stylised-illustration level, measured by independent structural checks
not by a beauty score.

## 2. Anatomy model adopted (Stage E/F)

Skeleton first (proportions in head-heights for biped; in body-length units
for quadruped), then:

- **Limb contour** — one closed path per limb segment-chain from profile
  offsets (§1.4). Elbow/knee continuity by overlapping the next segment's
  first ring above the joint with identical paint.
- **Hand** — closed contour in the hand frame: wrist → palm sides → finger
  taper with rounded tip; thumb as a wedge bump on the medial side. One
  path, not an ellipse + digits.
- **Foot/shoe** — closed contour: heel → sole → pointed/rounded toe → instep.
- **Head** — skull contour from cranial/jaw landmarks; features placed by
  anatomical fractions of head height (eye line ≈ 0.52–0.58 for anime style,
  brow ≈ 0.08 above eye line, nose tip ≈ 0.75, mouth ≈ 0.85), eye = almond
  sclera + iris clipped visually by painter order (iris drawn inside sclera
  bounds, touching upper lash), thick tapered upper lash.
- **Hair** — mass contour (scalp region) + strand locks as profile ribbons
  (width bulge→point) rooted at scalp ports; growth direction = lock spine;
  highlight = thin ribbon offset along the light side of each lock spine.
  Ponytail = locks gathered at tie port: spines share root, diverge by drift,
  converge to tips; separation lines = thin dark ribbons between locks.
- **Garment** — shell contour = torso contour offset outward by looseness,
  hem position and sleeve width selected by garment noun (shirt: hip hem,
  short sleeve; robe/coat/dress/kimono: below-knee hem, wide/flared sleeve,
  waist sash, deeper neckline). Folds = paired shadow/highlight ribbons
  rooted at structural anchors (shoulder, waist, hem), length ∝ garment length.
- **Quadruped** — spine with withers/back/croup, neck, head with muzzle +
  species ears, 4 legs (front: shoulder→knee→fetlock; hind: hip→thigh→hock→
  fetlock with thigh profile), tail as profile ribbon. Species = parameter
  set (proportions, ear shape, tail profile, mane presence, markings):
  tiger stripes = tapered ribbons laid across the flank following body
  curvature, endpoints inside the body contour.

## 3. Appearance model adopted (Stage G)

Structure/appearance separation is enforced by construction: `Paint` hangs on
a `Surface`; changing paint never rebuilds geometry (existing test
`style_words_do_not_change_the_anatomy` guards this). This session adds
*structure-aware* appearance, still without touching identity:

- Limb form shading: gradient direction across the limb (perpendicular to
  spine) instead of global vertical — reads as cylindrical form.
- Hair highlights follow strand spines (offset ribbons, alpha-blended).
- Cloth folds are shadow+highlight ribbon pairs (light direction consistent).
- Umbrella translucency: canopy paint alpha ≈ 0.5 — background and figure
  remain visible through it; ribs drawn opaque above. Translucency is
  *measured* by the evaluator from paint alpha + coverage, not asserted.

Explicitly not implemented: light transport, cast shadows between parts
(contact shadow only), subsurface scattering, brush-stroke synthesis.
Painterly/photographic objectives remain **[not implemented]**.

## 4. Evaluation stance (directive §13, §25)

Requirements are geometric/raster measurements with evidence strings
(existing design, strengthened this session: hands/feet, quadruped anatomy,
garment cut, umbrella). They can verify *that* a requested ponytail/tail/
robe/umbrella exists, is attached, and is the right size/colour. They cannot
verify beauty or painterly quality, and no such score is invented. Human
visual inspection of benchmark renders remains necessary and is the honest
gate for quality claims.

## 5. Acquisition stance (directive §14)

`knowledge` store already records attempts (knobs, violations, outcome).
What it cannot yet do is *derive* new profiles from images. The credible
non-neural route is §1.5 (fit §2 parameters to traced reference contours,
store fitted parameters + residuals as versioned abstractions). Until that
exists, all anatomy parameters are **developer-authored priors**, labelled
with provenance (`figure.anatomy/1`, `creature.quadruped/1`) in traces.
Nothing this session was "learned".
