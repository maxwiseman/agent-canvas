#!/bin/sh
# Local app bundle for the current Mac. No account or distribution profile needed.
set -eu
cd "$(dirname "$0")/../../.."
bun run runner:build
cargo build --locked --release --package agent-canvas
target="${CARGO_TARGET_DIR:-target}"
contents="$target/Agent Canvas.app/Contents"
iconset="$target/AgentCanvas.iconset"
mkdir -p "$contents/Resources" "$contents/MacOS" "$contents/Helpers"
cargo run --locked --release --package agent-canvas --example iconset -- "$iconset"
iconutil -c icns -o "$contents/Resources/AgentCanvas.icns" "$iconset"
cp apps/desktop/assets/Lucide-LICENSE "$contents/Resources/Lucide-LICENSE"
cp apps/desktop/macos/Info.plist "$contents/Info.plist"
plutil -lint "$contents/Info.plist"
# Replace the file atomically so a running preview keeps its original executable.
cp "$target/release/agent-canvas" "$contents/MacOS/agent-canvas.new"
mv -f "$contents/MacOS/agent-canvas.new" "$contents/MacOS/agent-canvas"
cp "$target/release/canvas-pdf-pages" "$contents/Helpers/canvas-pdf-pages.new"
codesign --force --sign - "$contents/Helpers/canvas-pdf-pages.new"
mv -f "$contents/Helpers/canvas-pdf-pages.new" "$contents/Helpers/canvas-pdf-pages"
cp target/agent-canvas-runner "$contents/Helpers/agent-canvas-runner.new"
codesign --force --sign - --identifier dev.agentcanvas.desktop.runner "$contents/Helpers/agent-canvas-runner.new"
mv -f "$contents/Helpers/agent-canvas-runner.new" "$contents/Helpers/agent-canvas-runner"
codesign --force --sign - "$target/Agent Canvas.app"
codesign --verify --deep --strict "$target/Agent Canvas.app"
printf 'Built %s\n' "$target/Agent Canvas.app"
