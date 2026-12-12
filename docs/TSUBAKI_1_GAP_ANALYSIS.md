# Tsubaki 1 Quality Gap Analysis & Roadmap

## 1. Honest Current State
- **Why current previews look primitive:** Every preview PNG/MP4 generated in this sandbox was a Python `PIL.ImageDraw` approximation because `cargo`/`rustc` is not installed here.
- **Rust integration gap:** `painter/` (`brush.rs`, `shading.rs`, `color.rs`, `post.rs`, `eyes_and_hair.rs`, `styles.rs`) and `speedpaint/mod.rs` exist as modules, but `origin/src/construct/render.rs` is not yet wired to execute the full 7-stage `LayerStack` + `Surface25D` + `ink_contour_stroke` pipeline end-to-end.

## 2. What Tsubaki 1 Quality Actually Requires
1. **Continuous $C^2$ Silhouettes (Zero Polygon Facets):**
   - All anatomy, hair locks, and clothing must be evaluated as adaptive sub-pixel cubic Beziers ($\Delta s \le 0.5\text{ px}$) at $2\times$ or $4\times$ supersampling.
2. **Line-Weight & Edge Hierarchy:**
   - Outer silhouettes & shadow-side contours: `2.5–3.5 px` G-pen strokes.
   - Interior folds & facial features: `0.8–1.5 px` tapered strokes.
   - Lit edges: broken/lost edges instead of closed black outlines.
3. **2.5D Form, SSAO & Subsurface Scattering:**
   - `Surface25D::compute_ao` for neck, collar, and hair-lock occlusion.
   - `subsurface_skin` warm red/orange band along the shadow terminator.
   - Cool violet/blue shadow hue-shifting (`shift_shadow`) + warm cream highlights (`shift_highlight`).
4. **Focal-Point Detail:**
   - Multi-layer eyes (sclera, eyelid shadow, vertical iris gradient, pupil, dual catchlights, upper/lower lashes).
   - Anisotropic hair-ribbon highlights and cloth tension folds.

## 3. Quality Testing Protocol (Requires Rust Toolchain)
1. Run `cargo test --test benchmark -- --nocapture` to generate real Rust PNGs.
2. Inspect each render for: (a) zero polygon facets, (b) readable 3/4 anatomy, (c) clean cel+soft terminator separation, (d) expressive eyes & hands.
3. Reject any render that relies on Python mirrors as verification.
