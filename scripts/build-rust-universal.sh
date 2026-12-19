#!/usr/bin/env bash
# Build universal (arm64 + x86_64) Rust binaries for packaging.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MANIFEST="$ROOT/rust/Cargo.toml"
# Default stays rust/target (CI unchanged). Honor caller-set CARGO_TARGET_DIR.
TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/rust/target}"
case "$TARGET_DIR" in
  /*) ;;
  *) TARGET_DIR="$PWD/$TARGET_DIR" ;;
esac
OUT="$TARGET_DIR/macos-universal"
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin)

for t in "${TARGETS[@]}"; do
  if ! rustup target list --installed | grep -qx "$t"; then
    echo "missing target $t: rustup target add $t" >&2
    exit 1
  fi
  cargo build --manifest-path "$MANIFEST" --release --target "$t" --bins
done

mkdir -p "$OUT"
lipo -create \
  "$TARGET_DIR/aarch64-apple-darwin/release/quickbar-daemon" \
  "$TARGET_DIR/x86_64-apple-darwin/release/quickbar-daemon" \
  -output "$OUT/quickbar-daemon"
lipo -create \
  "$TARGET_DIR/aarch64-apple-darwin/release/quickbar" \
  "$TARGET_DIR/x86_64-apple-darwin/release/quickbar" \
  -output "$OUT/quickbar-cli"

for b in quickbar-daemon quickbar-cli; do
  archs="$(lipo -archs "$OUT/$b")"
  if [[ "$archs" != *arm64* || "$archs" != *x86_64* ]]; then
    echo "not universal: $b ($archs)" >&2
    exit 1
  fi
  chmod +x "$OUT/$b"
  echo "$b: $archs"
done

echo "Wrote $OUT/{quickbar-daemon,quickbar-cli}"
