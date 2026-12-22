#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../../.."
# Rust 1.85.1 with wasm32-unknown-unknown installed; no Cargo dependencies.
rustc --edition=2021 --target wasm32-unknown-unknown --crate-type cdylib \
  -C opt-level=z -C panic=abort -C strip=symbols \
  origin/src/robotics_wasm.rs -o robotics-studio/public/origin-core/robotics-l0.wasm
