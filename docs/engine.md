# ORIGIN engine — the actual mathematics

Everything below is implemented in [`server/cpp/origin_core.cpp`](../server/cpp/origin_core.cpp)
(ABI 4, `ORIGIN core 3.1.0`). Each section names the operation, the formula,
where the method comes from, and — at the end — what is actually original here
and what is a standard technique used as a component.

The engine is a **reconstruction** pipeline, not a generator. It has no
parameters learned from data: given the same bytes and the same style it
produces the same output pixels on any machine.

```
bytes ─ decode ─ sRGB→Lab ─ guided split ─┬─ base  ─ style ops ─┐
                                          └─ detail ───────────┴─ recombine
                                                              │
                       structure tensor ─ flow field ──────────┤
                       Canny edges ────────────────────────────┤
                                                              ▼
                                                    ink / screen / wash
                                                              │
                                                         Lab→sRGB → PNG
```

All work happens at the **source resolution**. `max_edge` is a compute budget
only: the core may filter a smaller copy, but it always reconstructs and
measures at the native size.

## 1. Colour: sRGB → linear → CIELAB

Filtering happens after removing the transfer curve, so "average two colours"
means average light, not average code values:

```
c_lin = c/12.92                         if c ≤ 0.04045
c_lin = ((c + 0.055)/1.055)^2.4         otherwise
```

Linear RGB → XYZ with the D65 matrix, then XYZ → Lab (`f(t)=t^(1/3)` above
0.008856, linear segment below). All gradients, correlations and palette
distances are computed in Lab, where Euclidean distance approximates perceived
difference.

## 2. Guided decomposition — the core of the fix

The Generation 2 engine summarised each SLIC region to a mean colour and
rebuilt the image from those means. That is the direct cause of the blotchy,
muddy output: a region mean is a low-pass filter with a hard boundary, so it
destroys detail inside the region and creates a visible step at its border.

The current representation is a **two-band decomposition with an
edge-preserving base**:

```
base  = guided(I, p=I, r, ε)        detail = I − base
out   = base + k_style · detail
```

`guided` is the guided filter (He, Sun & Tang, 2010). It is a local linear
model `q = a·I + b` fitted in a window of radius `r`, computed from box means:

```
μ_I = boxmean(I)          μ_p = boxmean(p)
cov = boxmean(I·p) − μ_I·μ_p        (this term is the whole filter)
var = boxmean(I·I) − μ_I²
a   = cov / (var + ε)               b = μ_p − a·μ_I
q   = boxmean(a)·I + boxmean(b)
```

`cov` must be the covariance, not `boxmean(I·p)`. During the rebuild the term
was dropped once and `a` reached 477× on textured input; the output was a
weave, not an image. It is the single most important line in the file.

Because `a` is derived from local variance, flat areas are smoothed while
edges keep their slope: the base follows structure instead of cutting across
it. The detail band is kept **unfiltered** and added back with a per-style
weight `k_style`, so definition is preserved rather than re-sharpened.

### Why this removes blotches

A blotch is a region where the representation has less information than the
image needs. Region means discard the detail band entirely and quantise the
base to one value per region. The guided base is continuous in space (it is a
box-mean of local linear fits), so there is no region boundary to step across.
The residual blotch metric in the test suite is **flat-region variance**: the
variance of the output inside regions the source itself renders flat. The old
pipeline scored 4–6 Lab units there; the current one scores 0.03–0.6.

## 3. Structure tensor and flow

Strokes must follow form, not scanlines. The local orientation comes from the
structure tensor of the luminance:

```
J = [ Σ Ix²   Σ IxIy ]
    [ Σ IxIy  Σ Iy²  ]
```

`Ix, Iy` are Sobel derivatives; the sums are Gaussian-weighted over a radius
that sets the scale at which "a stroke" is defined. Eigen-decomposition gives

```
λ1,2 = (Jxx+Jyy)/2 ± √( ((Jxx−Jyy)/2)² + Jxy² )
tangent = eigenvector of λ2          coherence = ((λ1−λ2)/(λ1+λ2))²
```

`coherence → 1` on an edge (one dominant direction), `→ 0` in textureless
areas. `flow_smear` walks along the tangent with a reach proportional to
`aniso · coherence`, which is why painterly strokes elongate around the pug's
silhouette and stay short in the flat sky. The same field drives the
watercolour wet edge and the flat-style line direction.

## 4. Structural edges

`structural_edges` is a Canny detector (Sobel magnitude, hysteresis with a low
and high threshold derived from the magnitude histogram, non-maximum
suppression) followed by a **component-length prune**: connected edge
components shorter than a fraction of the long edge are deleted.

The prune is what separates a drawn line from noise. Without it, fur and grain
become thousands of short scribbles and the ink pass looks like dirt. With it,
`lineart` keeps long contours and loses stubble — a deliberate, documented
choice, not a smoothing filter.

## 5. Ink as coverage, not multiplication

Generation 2 multiplied the ink layer into the colour, so a line over a dark
region went to black and a line over a light region barely showed. Ink is now
composited by coverage:

```
out = (1 − α·coverage) · colour + (α·coverage) · ink
```

with `coverage` antialiased from the distance to the edge component and `α`
per style. Ink therefore has a fixed optical density, keeps its width over any
background, and cannot darken a region it does not cover.

## 6. Halftone with calibrated area

Manga tone is a rotated (45°) clustered-dot screen. For a cell of size `c` and
local darkness `d ∈ [0,1]`, the dot radius must satisfy *area = tone*:

```
a_dot = π r² / c²  = d      ⇒   r = c · √(d/π)
```

A dot of radius `0.5c` covers `π/4 = 0.785` of the cell, so radius is scaled by
`√(d/0.785)`. Getting this wrong (the first version used `r = 0.5√d`) printed
every tone ~21 % too light. Coverage is antialiased per pixel:

```
cov = clamp((r − dist_to_centre)·c + 0.5, 0, 1)
```

**Tone comes from the smooth plane, not the image.** The screen reads a local
mean of L (box radius `2·cell`), so dots follow illumination and form. Feeding
the screened image's own textured luminance into the screen re-screens fur and
foliage as noise, and any per-pixel modulation of dot size (an earlier
"structure guard") turns that noise into grey clouds. Structure is carried by
the ink pass on top, which is exactly how a manga page is built: flat tone,
then line.

The cell is resolution-relative, `clamp(long_edge/150, 4.5, 9)`, so the ruling
reads the same on a thumbnail and on a 1200 px render.

## 7. Style operators

| style | base/detail | additional operator |
| --- | --- | --- |
| `photoreal` | guided, `k≈1` | none — this is the reconstruction control |
| `painterly` | `k=0.14` | flow smear along tangent, canvas grain 0.3–0.6 L |
| `flat` | quantised palette | ink pass, flat fill by palette label |
| `manga` | quantised palette | calibrated screen + ink |
| `watercolor` | `k≈0.4` | wash diffusion, wet edge at coherence peaks, paper fibre |
| `lineart` | discarded | structural edges only, ink on paper |
| `pixel` | block quantise | palette of 20, no AA |
| `stylecopy` | guided | single polar chroma transfer from reference |

`stylecopy` transfers chroma once, in polar Lab (hue + chroma), keeping the
source luminance. Generation 2 applied tone transfer three times in sequence,
which is why the palette drifted into pink and cyan blotches.

## 8. Canvas expansion

`/api/expand` synthesises new canvas by **seam-cut quilting**: the image is
extended patch by patch, each patch chosen to minimise the squared difference
over an overlap band with the already-written pixels, with the cut running
through the minimum-error path (the same dynamic programme as seam carving,
applied to the overlap). A lock mask makes the original footprint immutable.

Locking is verified in the test suite by round-tripping the source pixels
through an expansion and comparing every channel: 0 channels differ.

## 9. Metrics (measured at native resolution)

| metric | definition |
| --- | --- |
| `ssim` | mean SSIM, 8×8 windows, on L |
| `psnr` | 20·log10(100/√MSE) over Lab |
| `edge_iou` | IoU of Canny edge sets, source vs output |
| `delta_e` | mean palette ΔE (CIE76) |
| `sharpness` | mean‖∇L_out‖ / mean‖∇L_src‖ |
| `detail_corr` | Pearson correlation of high-pass bands |
| `coherence` | 3×3 majority agreement of palette labels |
| `eigen` | eigenvalues of the Lab covariance |

Generation 2 measured SSIM against the already-downscaled working image, so a
render that had thrown away half its detail could still score 0.98. Measuring
against the native source is what made the detail loss visible: the same
`painterly` render that scored 0.525 before now scores 0.989 at the same
working size, and 0.970 at native where the metric can see the strokes.

`sharpness` is the anti-fake-sharpening guard: 1.0 means the output has the
same mean gradient as the source. A style that needs unsharp masking to look
defined will exceed it, and the test suite fails.

## 10. What is original, and what is not

**Established components, used as published:** guided filter, Sobel/Scharr
derivatives, structure tensor, Canny with hysteresis, k-means palette
quantisation, seam-carving dynamic programme, CIELAB, SSIM.

**The contribution here** is the composition and the constraints on it:

1. A **native-resolution two-band representation** where the base is
   edge-preserving and the detail band is never re-filtered, with per-style
   detail weights instead of global sharpening.
2. **Tone-plane screening**: dot area is calibrated to tone and the screen
   reads a smoothed tone field with a resolution-relative ruling, so the
   carrier follows form instead of re-screening texture as noise.
3. **Coverage compositing** for ink, which makes line density independent of
   the underlying colour.
4. **Deterministic, parameter-free style operators**: eight fixed pipelines
   sharing one decomposition, measurable against the source with metrics that
   can detect detail loss and fake sharpening.

None of this is a new mathematical primitive, and the documentation does not
claim otherwise. It is engineering: the primitives are standard, the
representation and the guards around it are the work.
