#!/bin/sh
# Build the portable document engine used by the API and desktop helper.
set -eu
cd "$(dirname "$0")/.."
# Cargo's encoded form also supports home directories containing spaces.
sep=$(printf '\037')
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/build/home${sep}--remap-path-prefix=$PWD=/build/agent-canvas"
cargo build --locked -p canvas-cloud --release --target wasm32-unknown-unknown
source="${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/canvas_cloud.wasm"
if LC_ALL=C grep -qF "$HOME/" "$source"; then
  echo "Build paths remain in the portable engine" >&2
  exit 1
fi
install -m 644 "$source" apps/web/src/server/canvas.wasm
