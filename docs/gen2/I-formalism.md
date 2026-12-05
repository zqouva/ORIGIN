# I — Mathematical and computational specification

Notation, the field algebra, the algorithms as pseudocode, complexity, memory,
numerical behaviour, determinism, and the failure modes of each.

---

## 1. Notation

```
Ω ⊂ R²              the canvas plane, sampled at (W,H)
p ∈ Ω               a sample point, pixel centres at (x+½, y+½)
d : Ω → R           a signed distance in pixels; d < 0 inside
∇d                  the distance gradient (unit-length away from the boundary)
M                   a mask program tree
P                   a paint model
S = (M,P,β,α,w,κ)   a sheet
F = ⟨S₁…Sₙ⟩         a frame, composited in order
```

## 2. The field algebra

A mask is a term of the grammar

```
M ::= disk(c,r) | ellipse(c,rx,ry) | box(c,h,k) | capsule(a,b,r₀,r₁)
    | polygon(pts) | halfplane(a,b) | const(v)
    | union(M,M) | inter(M,M) | diff(M,M) | smin(M,M,k)
    | offset(M,r) | translate(M,δ) | warp(M,amp,f,φ) | mirror(M,x₀)
```

with the evaluation semantics in `E` §3. Denotationally, each node is a
function `Ω → R`; the tree is a straight-line program of `n` nodes evaluated in
`O(n)` per sample.

Three properties the algebra relies on:

1. **Lipschitz continuity.** `|d(p) − d(q)| ≤ |p−q|` for the exact primitives.
   `smin`, `offset` and `translate` preserve it; `warp` multiplies it by
   `(1 + amp·f)`. This is what makes the coverage estimate in §3 correct: a
   distance in pixels is a distance in pixels.
2. **Approximation is bounded for ellipses.** The ellipse expression is
   `(‖q‖−1)·min(rx,ry)` with `q = (p−c)/r`. It is exact on the axes and
   underestimates distance near the diagonal by at most a few percent for
   `rx/ry < 2`. It is used only for the coverage test and the normal, both of
   which tolerate that error. Documented, not hidden.
3. **`smin` is C¹.** `smin(a,b,k) = mix(b,a,h) − k·h(1−h)`, `h = clamp(½+½(b−a)/k)`.
   Continuous first derivative, which is why a welded joint has no visible crease
   in the shading.

## 3. The rasteriser

```
for each sheet S in paint order:
    (lo,hi) ← S.M.bounds()                      conservative AABB
    if unbounded: (lo,hi) ← Ω
    B ← clip(expand(lo,hi, pad = w/2 + feather + 2), Ω)
    if B empty: continue
    D[x,y] ← S.M.sdf(p)                          for (x,y) ∈ B
    for (x,y) ∈ B:
        d ← D[x,y]
        cov ← clamp(½ − d/δ, 0, 1)               δ = max(0.75, 1 + feather/2)
        if S.w > 0:
            ink ← 1 − smoothstep(w/2, w/2+1, |d|)
            C ← blend(C, inkCol, 0.92·α·ink)
        if cov = 0: continue
        g ← (D[x+1,y]−D[x−1,y], D[x,y+1]−D[x,y−1])
        col ← P(p, d, g, κ, L)
        C ← blend(C, col, α·cov, β)
```

`blend` is normal / multiply / screen / add, each with the same alpha
convention: `out = mix(dst, f(dst,src), a)`.

**Why the gradient is a finite difference.** The analytic gradient of a tree is
available but costs a second traversal. The buffer difference is one extra read
and is the field *at this sampling rate* — which is the field the coverage test
already uses, so shading and coverage agree. The cost is a slight flattening of
the normal at high curvature; it is visible only on features under ~3 px.

## 4. The cel normal, derived

```
t  = clamp(−d/κ, 0, 1)
h  = √(1−(1−t)²)
h' = (1−t)/max(h, 0.16)
n  = normalize( g·h'·0.85, 1 )        with g = ∇d/‖∇d‖
λ  = max(0, n·L̂),  L̂ = normalize(L.x, L.y, 0.8)
```

`κ` is the sheet's `inflate`: the radius, in pixels, over which the sheet is
treated as round. Small `κ` → flat and graphic; large `κ` → soft and volumetric.
It is the single most expressive parameter in the paint model.

The approximation is worth stating exactly: `h(t)` describes a **half-round
cross-section**, so it models a sheet as if it were a rod of radius `κ` along its
silhouette. That is correct for limbs and locks and wrong for large flat regions
and concavities. It is the reason the figure reads as rounded *forms* but not as
a *body with a ribcage*.

## 5. Complexity

Let `nᵢ` be nodes in sheet `i`, `bᵢ` its clipped bbox area, `q` paint cost
(`q = 1` for flat, `q ≈ 5` for cel with the buffer reads).

```
time   = O( Σᵢ bᵢ·(nᵢ + q) )
memory = O( maxᵢ bᵢ + W·H )            (distance buffer + linear frame)
```

For the implemented figure: 32 sheets, 154 nodes, 640×800, ~0.35 s without the
refinement search. Bounding boxes are what make this linear in the *drawn* area
rather than the canvas.

`refine` adds `k` low-resolution renders:

```
time_refine = O( k · Σᵢ bᵢ^low ·(nᵢ+q) ),  k = 13
```

At 240 px on the long edge that is ~0.5 s for the portrait.

`induce(n, terms)` is `O(terms · C · n²)` for `C` candidates (`C ≈ 10⁴` for the
ellipse grid, `n` the target grid size), plus `O(4·3·2·n²)` for the polishing.

## 6. Determinism

Claim: the same `(description, width, height, seed, frame, frame_count)` yields
byte-identical output on the same build.

The argument is structural, not statistical:

1. No RNG with hidden state: the only randomness is a seeded xorshift used in
   scene construction, and its call order is fixed by the code path.
2. No reads of uninitialised memory: every buffer is value-initialised before
   use (`f.lin` filled, `d` fully written over its bbox).
3. Single-threaded rasterisation, so no reduction order to depend on.
4. No floating-point accumulation across pixels; each pixel is independent, so
   vectorisation or threading cannot change a result (only the order of writes,
   and writes are disjoint).
5. The refinement search is deterministic coordinate descent with a fixed
   candidate order and a strict `>` comparison.

The invariant test checks byte equality. What it does **not** check is cross-
compiler or cross-architecture equality: `-ffast-math` or FMA contraction can
change the last bit. The build uses neither, but the claim is scoped to a build.

## 7. Numerical failure modes

| mode | where | effect | status |
|---|---|---|---|
| ellipse distance underestimate | diagonal of ellipses | shading slightly off-axis on very eccentric shapes | accepted, bounded |
| `smin` over-weld | `k` too large | parts merge into a blob | `k` is authored per joint |
| gradient flattening | features < 3 px | flat shading on thin locks | visible; mitigated by larger `κ` |
| coverage double-count | adjacent sheets overlapping | darker seam | alpha is per sheet; overlap is intended for shadows only |
| `t` clamp at 0 | exactly on the silhouette | normal undefined → `g` falls back to zero | guarded (`‖g‖ < 1e-5`) |
| f32 precision at 4K | coordinates up to 4096 | distance error ~1e-3 px | negligible |
| unbounded mask | half-planes | full-canvas evaluation | bounded by the frame, not a bug |

## 8. The MDL acceptance rule (specified, not built)

When `discover()` proposes an operator:

```
accept  ⇔  Δfit / fit₀  >  λ · (nodes_added / nodes₀)
```

with `λ = 0.05` proposed. The rule is a *coding heuristic*, not a true description
length: it compares relative fit gain to relative complexity growth. It is stated
as a heuristic because no bit-level code length is defined for a paint model.
That distinction matters and is the sort of thing that is usually glossed over.

## 9. Hardware

- **Gen 2 as implemented:** one CPU core, no GPU, no BLAS. `-O3`. A 640×800
  frame in under a second; 4K in a few seconds and ~100 MB.
- **Where a GPU would help:** the rasteriser is embarrassingly parallel over
  pixels and over sheets (with per-sheet buffers). A GPU port is mechanical, not
  a redesign, and would take a 4K frame to milliseconds.
- **Where it would not help:** construction and refinement are sequential and
  cheap; the bottleneck is and should remain the *decision* about what to draw.

## 10. Formal statement of the invariant set

The 31 checks in `gen2_tests.cpp` assert:

```
(i)    distance sign and value on primitives and composites
(ii)   bounds contain the support
(iii)  parse round-trips the prompt grammar
(iv)   byte determinism for equal requests
(v)    cross-resolution agreement: mean |down2× − 1×| < 18/255
(vi)   a composed frame has > 8 sheets, coverage ∈ (0.02, 0.95),
       edge > 0.05, contrast > 0.05, variance > 40
(vii)  refined score > 0.30 and steps > 0
(viii) pose frames differ (> 1% channels) but are not unrelated (< 60%)
(ix)   induction recovers a two-disc target with IoU > 0.80
```

These are necessary conditions, not evidence of quality. Quality is `J`.
