# Full VISCERA Subtype Audit

## 1. Architectural Separation
- **ORIGIN Core (`l0`–`l4`, `g`, `knowledge`, `visual_graph`, `prompt`):** General constructive computation, RSA, COUs, and memory.
- **VISCERA Subtype (`origin/src/subtypes/viscera.rs`):** Visual Intelligence through Structural Composition, Evaluation, Reconstruction, and Acquisition.

## 2. VISCERA Module Inventory
- `cvr`: SceneGraph, 2.5D materials, lights, camera.
- `rva`: Versioned visual procedures backed by `knowledge::Provenance`.
- `igr`: Constraint solver (`Separated`, `Within`) & diagnostics.
- `pra`: 7-stage speedpaint state & `StyleProfile`.
- `mse`: `OuProcess`, `PigmentKM` (Kubelka–Munk), `beer_lambert`, `WetField`, `BristleBrush`.
- `painter`: `LayerStack`, `BlendMode`, `brush`, `color`, `shading` (SSAO + SSS + edge hierarchy), `post` (ACES), `eyes_and_hair`, `styles`, `math_engine`, `ops100`, `pipeline`.
- `speedpaint`: ibisPaint X-style action playback, `Undo`, `LassoTransform`, timelapse frames.
- `typography`: `PosterText::stroke_segments()` & `FullBodyRig`.
