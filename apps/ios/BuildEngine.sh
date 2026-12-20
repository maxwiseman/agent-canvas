#!/bin/sh
# Xcode builds the same static library for all configurations. Cargo tracks
# Rust source and dependency changes. App debugging stays in Swift.
set -eu
cd "$SRCROOT/../.."
export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
if ! command -v cargo >/dev/null 2>&1; then
    echo "error: Install Rust with rustup and add the iOS targets in README.md." >&2
    exit 1
fi
case "$PLATFORM_NAME" in
    iphoneos) target=aarch64-apple-ios ;;
    iphonesimulator)
        case " $ARCHS " in
            *" arm64 "*) target=aarch64-apple-ios-sim ;;
            *) target=x86_64-apple-ios ;;
        esac ;;
    *) echo "error: Unsupported platform $PLATFORM_NAME" >&2; exit 1 ;;
esac
export CARGO_TARGET_DIR="$PWD/target"
# Xcode sets a mobile SDKROOT that must not leak into host proc-macro builds.
unset SDKROOT CC CXX LD RUSTFLAGS
cargo build -p canvas-ios --target "$target" --locked --release
library="$CARGO_TARGET_DIR/$target/release/libcanvas_ios.a"
mkdir -p "$BUILT_PRODUCTS_DIR"
if ! cmp -s "$library" "$BUILT_PRODUCTS_DIR/libcanvas_ios.a"; then
    cp "$library" "$BUILT_PRODUCTS_DIR/libcanvas_ios.a"
fi
