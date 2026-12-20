#!/bin/sh
# Builds the interactive web editor separately from the headless API engine.
set -eu
cd "$(dirname "$0")/.."
export PATH="$PWD/target/tools/bin:$PATH"
version=$(awk '/^name = "wasm-bindgen"$/{getline;gsub(/"/,"",$3);print $3;exit}' Cargo.lock)
if [ "$(wasm-bindgen --version 2>/dev/null || true)" != "wasm-bindgen $version" ]; then
  echo "Run cargo install wasm-bindgen-cli --version $version --locked first." >&2
  exit 1
fi
sep=$(printf '\037')
export CARGO_ENCODED_RUSTFLAGS="--remap-path-prefix=$HOME=/home${sep}--remap-path-prefix=$PWD=/workspace"
export CARGO_PROFILE_RELEASE_OPT_LEVEL=s CARGO_PROFILE_RELEASE_LTO=thin CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1
cargo build --locked --release --target wasm32-unknown-unknown -p canvas-rune
# Bundle the JS snippets so the public directory never accumulates obsolete versions.
out=apps/web/public/rune
bindings="${CARGO_TARGET_DIR:-target}/rune-bindings"
mkdir -p "$bindings" "$out"
wasm-bindgen --target web --remove-name-section --no-typescript --out-name board --out-dir "$bindings" \
  "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/canvas_rune.wasm"
bun build "$bindings/board.js" --target browser --format esm --minify --outfile "$bindings/runtime.js"
if LC_ALL=C grep -qF "$HOME/" "$bindings/board_bg.wasm" "$bindings/runtime.js"; then
  echo "Build paths remain in the browser editor" >&2
  exit 1
fi
install -m 644 "$bindings/runtime.js" "$out/board.js"
install -m 644 "$bindings/board_bg.wasm" "$out/"
assets=$(cargo metadata --locked --format-version 1 --filter-platform wasm32-unknown-unknown | python3 -c '
import json, pathlib, sys
print(next(pathlib.Path(p["manifest_path"]).parent / "assets"
           for p in json.load(sys.stdin)["packages"] if p["name"] == "rune"))
')
for face in Regular Medium SemiBold; do
  install -m 644 "$assets/web/Inter-$face.ttf" "$out/"
done
for license in "$assets/"*-LICENSE.txt; do
  LC_ALL=C sed 's/[[:space:]]*$//' "$license" > "$out/$(basename "$license")"
done
install -m 644 "$assets/../../../LICENSE" "$out/Rune-LICENSE.txt"
