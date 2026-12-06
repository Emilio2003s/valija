#!/usr/bin/env bash
# Builds the WebAssembly core used by the app and the browser extension.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --locked -p valija-clean-wasm --target wasm32-unknown-unknown --release
WASM=${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/valija_clean_wasm.wasm
wasm-bindgen --target web --out-dir extension/wasm "$WASM"
echo "wasm ok: $(du -h extension/wasm/valija_clean_wasm_bg.wasm | cut -f1)"
