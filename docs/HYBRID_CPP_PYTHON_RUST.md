# Hybrid C++ + Python + Rust-on-the-Edge Architecture

## Why the Pivot
- The legacy Rust rasterizer used predetermined shape templates that ignored prompt nuance.
- Moving to a **C++ + Python + Rust-on-the-Edge** split gives each language what it's best at:
  1. **Rust on the Edge (`origin/src/`):** Prompt parsing, `VisualGraph`, `IGR` layout constraints, `RVA` provenance, and web/API serving.
  2. **Python Orchestrator (`scripts/`):** Dynamic prompt-driven scene composition, pose/expression selection, and human-process speedpaint MP4 generation.
  3. **C++20 Core (`cpp/viscera_core.hpp`, `cpp/viscera_core.cpp`):** High-speed supersampled rasterization, Kubelka–Munk pigment optics, cel+soft terminator shading, and ACES filmic post-processing.
