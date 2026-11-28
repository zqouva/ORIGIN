# ORIGIN — Generation 3 quality audit

Written *before* the corrective work, against the committed baseline
`ef4a6ec` ("checkpoint: generation 3 baseline before quality audit").
Every finding below cites the code that causes it. Renders from the audit are
preserved in `bench/baseline/`.

---

## A. Existing architecture

| layer | file | responsibility |
| --- | --- | --- |
| client | `web/index.html`, `web/app.js`, `web/style.css` | upload, style selection, split compare, metrics, benchmark table |
| framework | `server/rust/src/main.rs` | axum 0.7 router, base64 codec, JSON, 48 MB body limit, embedded assets |
| core | `server/cpp/origin_core.cpp` | decode, colour conversion, filtering, segmentation, palette, edges, synthesis, encoding, metrics |
| ABI | `server/cpp/origin_core.h` | `origin_image`, `origin_metrics`, `origin_stylize`, `origin_expand` |
| build | `server/rust/build.rs` | `g++ -O3 -fno-exceptions -fno-rtti` → `ar` → static link into the Rust binary |
| harness | `tools/bench.cpp` | runs all styles on one photograph and prints numbers |

Rust never touches pixels; C++ never sees HTTP. This split works and is kept.

**What exists and works:** colour pipeline (sRGB↔linear↔CIELAB D65), separable
Gaussian, bilateral filter, SLIC, k-means palette, Jacobi eigen-analysis, Sobel
with NMS, Reinhard and CDF transfer, PNG/JPEG decode and PNG encode, HTTP
transport, split-view client, a 24-frame-independent metrics report.

**What does not exist in this worktree:** any chat component, any timeline, any
Generation 0 COU machinery. The predecessor project lives in another chat's
uncommitted worktree that this chat's user cannot read (permission denied); its
`src/` was never committed. Nothing here can be "restored" from that source.
Section I states what was built instead.

---

## B. Image-generation pipeline (as found)

```
bytes → stbi decode → RGB8 → sRGB→linear → Img
      → [if max_edge: bilinear decimate]           ← D1, D2
      → Lab
      → bilateral smooth
      → SLIC superpixels → replace each pixel with its region mean   ← D3
      → Gaussian unsharp mask (two scales)                           ← D4
      → Sobel on the *stylised* L → NMS → per-pixel disc darkening   ← D5, D6
      → optional Bayer 2 px checker (manga)                          ← D7
      → Lab→linear→sRGB8 → PNG at the *working* size, not the input size
      → metrics computed against the already-decimated "source"      ← D10
```

`stylecopy` inserts Reinhard, then full CDF matching, then a 50 % pull-back
toward the pre-transfer structure, and CDF-matches `a` and `b` independently.

---

## C. Defect reproduction

All reproduced with `tools/bench.cpp bench/refs/photo-1025.jpg … 768`, and in
the browser at `max_edge = 1024`.

| # | symptom | where it is visible |
| --- | --- | --- |
| 1 | plaid blanket reduced to wobbly grey worms | `bench/baseline/painterly.png`, `flat.png` |
| 2 | foliage becomes a field of flat irregular blobs | every stylised render |
| 3 | subject outline wobbles and is grey, not defined | pug silhouette, all styles |
| 4 | dark clumps/smears along edges | `painterly.png` blanket folds |
| 5 | output is 768×512 for a 1200×800 input; browser scales it up | `metrics.width/height` |
| 6 | pink and cyan patches that belong to the reference, not the subject | `bench/baseline/stylecopy.png` |
| 7 | manga screen looks like a 2 px checkerboard | `manga.png` |
| 8 | expanded canvas blends synthesised texture into the original photo | `/api/expand`, 160 px each side |
| 9 | metrics report SSIM 0.878 for a render whose detail is visibly destroyed | `docs/BENCHMARK.md` |

---

## D. Root-cause analysis

### D1 — working resolution is silently the output resolution

`origin_core.cpp:1096-1100` decimates `source` and then `work` is returned
unchanged at line 1272 (`*out = to_rgb8(work)`). A 3000 px photograph returns a
1024 px image. The client then stretches that image into a 1062 px stage. This
is the single largest cause of "unfocused" and "inconsistent detail": two thirds
of the pixels were never rendered.

`max_edge` conflates *compute budget* with *output size*. There is no
reconstruction step after the reduction.

### D2 — decimation without a reconstruction filter

`resample()` samples the four nearest source pixels with bilinear weights at the
destination centre. When the scale factor is 3× that reads 4 of 9 source pixels
and ignores the rest, so spatial frequencies above the new Nyquist limit fold
back into the image. Result: shimmer, moiré, destroyed thin stripes, and the
"pixel blending" feel. Correct decimation integrates the source footprint
(area/box prefilter) or pre-blurs before sampling.

### D3 — segmentation used as the render primitive (blotchiness)

`apply_region_means()` (line 961) replaces **every pixel** with the mean of its
SLIC superpixel, at `S = sqrt(N/K)`. At 768×512 with K=2035, S ≈ 14 px. Every
structure thinner than 14 px is destroyed and replaced by a constant patch whose
boundary is a k-means Voronoi edge, unrelated to the object. The plaid stripes
are 3–6 px: they cannot survive. The "worms" are not hallucinated detail, they
are segmentation boundaries of destroyed stripes.

This is the direct cause of blotchiness. Adding texture on top cannot fix it,
because the structure was deleted, not blurred.

### D4 — detail reconstructed by amplifying the residual (halos, mud)

`detail_boost()` (line 947) does `L += amount·(L − gaussian(L,σ))`. Two problems:

1. The base is not edge-aware, so the residual contains the edges themselves;
   amplifying it overshoots on both sides of every strong edge → halos.
2. It runs *after* D3, so what it amplifies is segmentation error.

This is exactly the "hide it with sharpening" move that must not be used. The
fix is to stop destroying detail before this point, then not need the mask.

### D5 — ink stamped per edge pixel, multiplied

`draw_edges()` (982-1005) loops over a disc for **each** NMS pixel and applies
`L *= (1 − darkness)` (line 1001). Overlapping discs multiply, so a 3 px line
gets darkened 3–7 times while its neighbour is darkened once. That is an
uneven, clumped dark smear, and at working resolution a 1 px line becomes a
grey 2–3 px line after scaling.

### D6 — edges detected after stylisation

Every style computes `sobel_nms(lab.L)` on the already bilateral-filtered,
region-averaged image (lines 1120, 1133, 1141, 1192). The gradients that defined
the subject were removed in D3, so the ink traces segmentation boundaries. The
outline is therefore both misplaced and unstable.

### D7 — ordered dither is not a halftone

`screentone()` (1009) uses a 4×4 Bayer matrix at `cell = 2`, producing a 2 px
checkerboard. At display scale this aliases into moiré. A printing screen is a
rotated clustered-dot grid whose dot area follows tone; it is not a 16-level
threshold matrix.

### D8 — `stylecopy` applies three conflicting tone maps

Line 1177 Reinhard → 1186 full CDF on L → 1201 pull 50 % back toward the
pre-transfer structure. Each map re-monotonises luminance, so the final result
is a compromise between three different exposures: washed and muddy. Worse,
`histogram_match_plane()` is applied to `a` and `b` **independently**
(1184-1185). Channel-independent CDF matching is not a colour transform: it
changes hue. The pink and cyan patches on the blanket are reference chroma
mapped onto the wrong luminance band.

### D9 — canvas expansion writes over final pixels

In `origin_expand()` the paste loop computes
`a = clamp(d/overlap, 0, 1) * 0.5` and then `dp = mix(dp, sp, a)` for **all**
patch pixels, including pixels that were already filled with original
photograph. At patch interior `a = 0.5`, so original pixels are replaced by 50 %
synthesised texture. Combined with 48 random candidate patches and no
minimum-error boundary cut, this is the literal "frame/pixel blending" defect:
two unrelated structures averaged into one.

### D10 — the metric baseline was the decimated image

Line 1213 compares against `source`, which D1 already replaced with the
downscaled image; line 1214 further resamples the output up to that same small
size. So SSIM/PSNR/edge-IoU never see the native-resolution detail loss. This is
why a render that visibly destroys the plaid scores 0.878 and the benchmark was
still described as "horrible": it was measuring the wrong pair of images.

### D11 — no regression suite

`tools/bench.cpp` prints numbers and asserts nothing. There is no controlled
scene, no ground truth, no threshold, so none of D1–D9 could fail a build.

### D12 — the engine cannot invent a scene, and never could

There is no text encoder, no sampler, no weights. "Hallucination" in the sense
of *invented objects* can only come from D9 (patch synthesis). The other
"hallucinations" are destroyed structure (D3) and mis-mapped chroma (D8).

---

## E. Proposed corrections

| defect | correction | why it addresses the cause |
| --- | --- | --- |
| D1 | render at input resolution; `max_edge` becomes a compute budget only, and above the cap reconstruct with **guided upsampling**, never bilinear | output carries native pixel count, so nothing is stretched |
| D2 | area-average decimation (separable box integration, exact footprint) | removes pre-aliasing before any sampling |
| D3 | delete region-mean rendering; keep colour from a **guided-filter base** and keep the residual as **detail** | flat areas come from an edge-aware base, not from arbitrary patches; stripes stay in the residual |
| D4 | residual re-injection `out = base + k·detail` with `k ≤ 1.15`; no Gaussian unsharp | detail is preserved instead of amplified after deletion; no halo term |
| D5 | ink rasterised into a **coverage buffer** with `max()`, composited once, anti-aliased width | overlap no longer multiplies; line weight is stable |
| D6 | edges from the **source** luminance at native resolution, Canny with hysteresis | ink follows object boundaries, not segmentation |
| D7 | rotated 45° clustered-dot halftone, dot area ∝ tone, analytic AA | a real screen; no 2 px checker |
| D8 | one transfer only: chroma CDF on the **base**, luminance mean/std at 0.55·s, detail untouched; no pull-back | no competing tone maps; hue is transferred as a pair `(a,b)`, not per channel |
| D9 | lock mask over the original, exhaustive coherent search, minimum-error **seam cut** (DP), never blend into locked pixels | original pixels are immutable; seams are cut, not averaged |
| D10 | metrics at native resolution against the true source; add sharpness ratio, detail correlation, label coherence | the metric can now see the defect it is meant to catch |
| D11 | `tools/qtest.cpp`: analytic ray-traced scenes with ground truth, thresholds, PASS/FAIL, PNG output | every future regression fails a build |

### What is deliberately *not* done

- No sharpening pass to fake definition.
- No extra texture to cover blotches.
- No claim of text→image. PixAI-grade prompt-to-image needs a trained model;
  ORIGIN has zero parameters and will keep saying so.
- No replacement UI.

---

## F. Mathematical investigation

### F1. Guided filter (He, Sun, Tang 2010) — replaces SLIC means as the base

Locally, output is a linear function of the guide `I`:

```
q_i = a_k·I_i + b_k,   i ∈ ω_k
a_k = cov_k(I,p) / (var_k(I) + ε)
b_k = mean_k(p) − a_k·mean_k(I)
```

with box means over window `r` and regularisation `ε`. Because `a→0` where
variance is below `ε`, flat regions are flattened; where variance is high,
`q` tracks `I`. Cost is O(1) per pixel with running-sum box filters, and the
same coefficients give a principled **upsampler**: compute `a,b` at low
resolution, bilinearly upsample the coefficients, apply to the native guide.
That reconstructs native detail with the stylised colour — no halos, no ringing.

Why it fits ORIGIN: it is closed-form, deterministic, parameter-light, and it
replaces exactly the operation that caused D3/D4.

Limitation: it is a local linear model; it cannot invent texture. That is
acceptable because the task is reconstruction.

### F2. Structure tensor and flow-aligned integration — strokes that follow form

```
J = [[Σwx·Ix², Σwx·Ix·Iy], [Σwx·Ix·Iy, Σwx·Iy²]]
θ = ½·atan2(2Jxy, Jxx − Jyy)      (gradient direction)
tangent t = (−sinθ, cosθ)
anisotropy A = (λ₁ − λ₂)/(λ₁ + λ₂)
```

Integrating along `t` with Gaussian weights is a discrete line-integral
convolution (Cabral & Leedom 1993). Convolving the *base* along the tangent
produces directional marks that follow the plaid, the fur flow, and the
silhouette. This is the difference between "brush strokes" and "random blobs":
the orientation field comes from the image, not from noise.

Limitation: near isotropic regions (foliage) `A→0` and the tangent is unstable;
weight the integration length by `A` and fall back to isotropic smoothing there.

### F3. Canny with hysteresis — edges that survive noise

`‖∇G_σ ∗ I‖` with non-maximum suppression, then two thresholds
`t_low = 0.4·t_high`, `t_high = mean + k·std`, and hysteresis: a weak edge is
kept only if 8-connected to a strong one. This removes the speckle that a single
threshold leaves in foliage while keeping the long blanket contour.

### F4. Rotated clustered-dot halftone

With screen angle `φ = 45°` and cell pitch `c`:

```
u = ( x·cosφ + y·sinφ)/c ,  v = (−x·sinφ + y·cosφ)/c
d = ‖(frac(u)−½, frac(v)−½)‖
r = ½·sqrt(clamp(darkness,0,1))        (dot area ∝ ink)
coverage = clamp((r − d)·c + ½, 0, 1)  (analytic AA)
```

This is the standard amplitude-modulated screen; dot area, not threshold rank,
carries tone.

### F5. Minimum-error boundary cut (Efros & Freeman 2001, simplified)

For a new patch overlapping existing content, the seam is the minimum-cost path
through the overlap:

```
E(x,y) = ‖patch(x,y) − canvas(x,y)‖²
M(x,y) = E(x,y) + min(M(x−1,y−1), M(x−1,y), M(x−1,y+1))
```

with a dynamic-programming pass along the seam direction and a back-trace. The
patch is copied on one side of the cut and the canvas kept on the other. No
averaging of two structures — a cut between them. Combined with a lock mask this
makes it impossible to alter original pixels.

### F6. Two-scale colour transfer

Decompose `L = base + detail`; transfer only the base:

```
base' = CDF_ref⁻¹( CDF_src(base) )        on (a,b) jointly via nearest-neighbour
L'    = (L_base − μ_s)·σ_r/σ_s + μ_r     at 0.55·s
out   = L' + detail
```

Ordering matters: chroma is a 2-vector and must be matched as a pair; luminance
is matched in mean/std only, because full CDF on L destroys contrast (already
observed as the white-clipped blanket).

### F7. Parallel decomposition

Every per-pixel operation here is a pure function of its neighbourhood, so rows
partition without races. Reductions (metrics) accumulate into per-row buffers
and are summed in fixed order, so results are bit-identical across thread
counts. This is what makes native-resolution rendering affordable.

---

## G. Implementation plan

| file | change |
| --- | --- |
| `server/cpp/origin_core.cpp` | new base/detail pipeline, guided filter + upsampler, area resample, structure tensor + flow integration, coverage ink, halftone, single-pass transfer, seam-cut expand, native-res metrics, row parallelism |
| `server/cpp/origin_core.h` | ABI 4, new metric fields, native output contract |
| `server/rust/src/main.rs` | mirror the struct, allow `max_edge = 0` (native), thread count in health |
| `web/*` | resolution control, zoom/pan, job history, keyboard, console, refined type/spacing (same identity) |
| `tools/qtest.cpp` | new analytic ray-traced test suite with PASS/FAIL |
| `tools/bench.cpp` | report the new metrics, native run |
| `docs/ENGINE.md`, `docs/BENCHMARK.md` | rewritten to match what the code now does |
| `docs/AUDIT.md` | this report |

---

## H. Regression tests

Sixteen controlled scenes from a small analytic ray tracer (spheres, boxes,
cylinders, plane, several lights, mirror/refraction/gloss/matte materials),
4×4 supersampled, so the ground truth is exact rather than another filter's
output. For each scene and each style:

1. **edge position error** — mean distance from output NMS edges to the nearest
   ground-truth edge (distance transform), in pixels.
2. **flat-region variance** — variance inside a region the ground truth says is
   constant; catches blotches and dither noise.
3. **ΔE₇₆** against ground truth for the flat/cel styles.
4. **detail correlation** — Pearson correlation of the high-pass bands; catches
   D3/D4 (detail deleted then faked).
5. **sharpness ratio** — `mean|∇L_out| / mean|∇L_src|`, must stay in a band.
6. **temporal isolation** — render frames 1…N of a rotating object and render
   each frame alone; the bytes must be identical (no buffer carry-over, no
   frame blending).
7. **expand lock** — expanded pixels outside the requested margins must be
   bit-identical to the input (no write-over, D9).

Each check prints PASS/FAIL with the measured value and exits non-zero on any
failure.

---

## I. UI preservation plan

Retained: dark teal/aqua identity, mono labels, two-column workspace, style
grid, split compare, metrics strip, benchmark table, single-page architecture.

Improved, not replaced:

- type scale and spacing tokens; less glow, more contrast on labels;
- resolution control that says what it does ("native" by default);
- stage zoom (fit / 100 %) and drag-pan, because judging detail requires 1:1;
- job history rail with thumbnails, so previous renders are not lost;
- keyboard: `1–8` style, `R` run, `B` benchmark, `E` expand, `D` download,
  `Space` toggle split, `0` fit;
- status bar: engine, ABI, source → output pixels, core ms, thread count;
- inline error presentation with the failing HTTP status;
- a **console panel** that executes real engine commands (`stylize painterly 0.8`,
  `expand 120`, `metrics`, `help`) against the same endpoints, with persisted
  history. It is labelled as a command interpreter, not a language model,
  because that is what it is.

Not built: timeline, art studio, brush creation, video. Section 10 of the brief
forbids starting those before the image engine is reliable, and this audit found
the image engine unreliable.

---

## J. Performance plan

- Native 1200×800 render is the target: guided filter and box filters are O(1)
  per pixel; flow integration is O(n·L) with small L.
- Row-parallel workers, capped at 8, with deterministic reductions.
- `max_edge` remains as an explicit ceiling for very large inputs (> 2600 px),
  with guided reconstruction rather than bilinear.
- Measured per render: wall ms, core ms, thread count, output pixels. Peak RSS
  is measured by the harness (`/usr/bin/time -v`) before and after.
- Acceptance: no style slower than 2× the baseline at the same output size,
  and native 1200×800 under 2.5 s single style on this VM.

---

## Verdict

The engine is a filter pipeline, and the defects are not cosmetic. They are:
destructive region averaging used as the render primitive (D3), detail
reconstruction by residual amplification (D4), decimation without a
reconstruction filter (D2), output at compute resolution (D1), multiplied ink
(D5), mis-ordered transfer (D8), and blending into final pixels (D9).

The corrections replace the *representation*: an edge-aware base plus an
untouched detail band at native resolution, oriented by the structure tensor,
with edges and ink taken from the source and composited once. That is the only
way the plaid, the fur, and the silhouette can all survive at the same time.
