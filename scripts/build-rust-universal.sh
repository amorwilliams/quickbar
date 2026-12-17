#!/usr/bin/env bash
# Build universal (arm64 + x86_64) Rust binaries for packaging.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MANIFEST="$ROOT/rust/Cargo.toml"
OUT="$ROOT/rust/target/macos-universal"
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
  "$ROOT/rust/target/aarch64-apple-darwin/release/quickbar-daemon" \
  "$ROOT/rust/target/x86_64-apple-darwin/release/quickbar-daemon" \
  -output "$OUT/quickbar-daemon"
lipo -create \
  "$ROOT/rust/target/aarch64-apple-darwin/release/quickbar" \
  "$ROOT/rust/target/x86_64-apple-darwin/release/quickbar" \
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
