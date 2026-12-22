# ORIGIN L0 robotics WebAssembly

`robotics-l0.wasm` is compiled from this repository's `origin/src/robotics_wasm.rs` and directly includes the unchanged `origin/src/l0/{term,check,eval}.rs`. It runs ORIGIN's typed, fuel-bounded evaluator to calculate the eight-state virtual motion primitive. This is not a neural network, general intelligence, hardware driver, or safety system.

Rebuild with `robotics-studio/scripts/build/build_origin_robotics_wasm.sh` using Rust 1.85.1 and its `wasm32-unknown-unknown` standard library. This copy was built with rustc 1.85.1 (4eb161250, 2025-03-15), using the Rust compiler and standard-library distributions repackaged as `@rustbin/rustc-1.85.1-x86_64-unknown-linux-gnu`, `@rustbin/rust-std-1.85.1-x86_64-unknown-linux-gnu` and `@rustbin/rust-std-1.85.1-wasm32-unknown-unknown` (npm 1.85.1). The binary toolchain packages are used only at build time, not bundled. The Rust standard library's MIT and Apache-2.0 notices are in `robotics-studio/licenses/rust/`.
