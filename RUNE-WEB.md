# Rune web editor

The web app serves the checked-in runtime from `apps/web/public/rune`. Use `bun run dev:web` and open [the demo](http://127.0.0.1:4301/demo). Check for `canvas#rune-art` with opacity 1 in DevTools. Rune tries WebGPU and then WebGL2. If neither works or the module fails to load, Retry remounts the canvas while the project stays open. A missing image or fabric texture raises a warning and leaves the editor running.

## Rebuild

Rebuild and commit the runtime after changing `packages/canvas-rune`, its shared Rust dependencies or the Rune revision. Changes to `canvas-core` also require `bun run engine:build` for the separate headless engine. The build uses Bun, Rust, Python 3 and the wasm-bindgen CLI version pinned in Cargo.lock.

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked --root target/tools
bun run rune:build
```

## What is shared

Desktop, iOS and web compile the same viewport, camera and gesture code in `packages/canvas-rune/src/surface`. Rune binds event handlers to the concrete application state. The desktop includes that module by path so it can operate on its existing Studio. Web and native iOS share a smaller Studio in `embedded.rs`. The iOS bridge in `embedded/ios.rs` returns a native Rune view and sends completed edits to Swift through the existing static library. Both use the same painter, garment shader, hover and selection overlays, resize and rotation handles, pen and vector tools, guides, and inline text input.

React mounts the island and supplies the toolbar, side panels, comments, file import, chats and shortcuts. The web shell passes page, selection, tool, aspect lock, fit requests and display settings into Rune. A drag stays in Rust until the transaction finishes. Committed changes join the same undo history, local save and cloud notification path as inspector edits. The shell ignores replies for superseded documents. Incoming document changes cancel in-progress drag previews.

Chat references use a second, fitted Rune surface. Small logo and component thumbnails use the existing Rust SVG preview operation as they enter view. SVG export still comes from canvas-core. The browser rasterizes it for PNG, JPEG and WebP. Exports contain flat print artwork. The current shader loads garment textures on demand. A future version could use vector silhouettes, seams and print regions with procedural folds anchored to garment coordinates.

## Verification

With Chrome installed and the demo running, run these checks from the repository root. Set PLAYWRIGHT_CORE to the absolute path of its index.mjs if it is outside the module search path.

```sh
bun run test:web
bun run --filter web check-types
cargo test --locked -p agent-canvas tests::
PORT=4301 node apps/web/tests/rune.mjs
PORT=4301 node apps/web/tests/rune.mjs --webgl
```

The browser test covers hover outlines, resize, undo, inline text editing, drawing and deleting a rectangle, zoom and chat navigation. It also blocks the module, compares the SVG export against the normal export byte for byte, retries without reloading, and disables both graphics backends to check the error message.

## Tradeoffs

Refresh the browser after a rebuild to discard the previous WASM interface. The web shell and Rune hold separate document copies. Each committed canvas edit sends the complete document back to JS. Each external edit sends one into Rust. Image uploads copy RGBA into WASM. Large documents, touch devices, Safari and live multi-user conflicts need more testing.
