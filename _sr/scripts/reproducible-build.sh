#!/usr/bin/env bash
# Builds the command-line tool, the WebAssembly core and the browser extension in a way
# that anyone can repeat byte for byte: pinned toolchain (rust-toolchain.toml), pinned
# dependencies (Cargo.lock, --locked), no absolute paths in the output, fixed timestamps.
# Prints SHA-256 sums; compare them with the ones published next to each release.
set -euo pipefail
cd "$(dirname "$0")/.."
ROOT="$PWD"
export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct 2>/dev/null || echo 315532800)}"
export CARGO_INCREMENTAL=0
export RUSTFLAGS="--remap-path-prefix=$ROOT=/sinrastro --remap-path-prefix=${CARGO_HOME:-$HOME/.cargo}=/cargo ${RUSTFLAGS:-}"
OUT="${1:-dist}"
mkdir -p "$OUT"
OUT="$(cd "$OUT" && pwd)"   # absolute, so a relative or absolute argument both work

cargo build --locked --release -p sinrastro-cli
cp "${CARGO_TARGET_DIR:-target}/release/sinrastro$( [ "${OS:-}" = Windows_NT ] && echo .exe )" "$OUT/"

scripts/build-wasm.sh >/dev/null
cp app/src/wasm/sinrastro_wasm_bg.wasm "$OUT/"

# Extension zip: sorted entries, fixed dates, no extra attributes.
STAGE="$(mktemp -d)"
(cd extension && find . -path ./test -prune -o -type f ! -name README.md -print | sort | while read -r f; do mkdir -p "$STAGE/$(dirname "$f")"; cp "$f" "$STAGE/$f"; done)
find "$STAGE" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} + 2>/dev/null || find "$STAGE" -exec touch -t 198001010000 {} +
(cd "$STAGE" && find . -type f | sort | sed 's|^\./||' | TZ=UTC zip -X -q -@ "$OUT/sinrastro-extension.zip")
rm -rf "$STAGE"

(cd "$OUT" && for f in *; do [ "$f" = SHA256SUMS ] && continue; shasum -a 256 "$f" 2>/dev/null || sha256sum "$f"; done) | tee "$OUT/SHA256SUMS"
