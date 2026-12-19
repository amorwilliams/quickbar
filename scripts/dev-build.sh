#!/usr/bin/env bash
# Local compile with a machine-wide shared cache (not used by CI).
# Concurrent cargo / SwiftPM builds that share this cache wait on the build lock.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE_ROOT="${QUICKBAR_BUILD_CACHE:-$HOME/.cache/quickbar}"
MODE="all"

usage() {
  cat <<'EOF'
usage: scripts/dev-build.sh [--rust-only | --swift-only | --all]
  --rust-only   cargo build --release --bins into the shared Cargo target dir
  --swift-only  swift build -c release into the shared SwiftPM scratch path
  --all         both (default)

Shared cache (override with QUICKBAR_BUILD_CACHE):
  Rust   CARGO_TARGET_DIR=$CACHE/cargo-target
  Swift  --scratch-path $CACHE/swift-build
Caller-set CARGO_TARGET_DIR / SWIFT_SCRATCH are honored.

A second build that shares this cache waits on the cargo / SwiftPM lock; that is expected.
EOF
}

for arg in "$@"; do
  case "$arg" in
    --rust-only) MODE="rust" ;;
    --swift-only) MODE="swift" ;;
    --all) MODE="all" ;;
    -h|--help)
      usage
      exit 0
      ;;
    *)
      echo "unknown arg: $arg" >&2
      usage >&2
      exit 1
      ;;
  esac
done

abs_dir() {
  local p="$1"
  case "$p" in
    /*) printf '%s\n' "$p" ;;
    *) printf '%s\n' "$PWD/$p" ;;
  esac
}

CARGO_TARGET_DIR="$(abs_dir "${CARGO_TARGET_DIR:-$CACHE_ROOT/cargo-target}")"
SWIFT_SCRATCH="$(abs_dir "${SWIFT_SCRATCH:-$CACHE_ROOT/swift-build}")"
mkdir -p "$CARGO_TARGET_DIR" "$SWIFT_SCRATCH"
export CARGO_TARGET_DIR

HOST_ARCH="$(uname -m)"
case "$HOST_ARCH" in
  arm64|x86_64) ;;
  *)
    echo "unsupported host arch: $HOST_ARCH (need arm64 or x86_64)" >&2
    exit 1
    ;;
esac

echo "shared cache: $CACHE_ROOT"
echo "CARGO_TARGET_DIR=$CARGO_TARGET_DIR"
echo "SWIFT_SCRATCH=$SWIFT_SCRATCH"
echo "note: a concurrent cargo/SwiftPM build using this cache will wait on the build lock"

build_rust() {
  cargo build --manifest-path "$ROOT/rust/Cargo.toml" --release --bins
  echo "rust bins: $CARGO_TARGET_DIR/release/{quickbar-daemon,quickbar}"
}

build_swift() {
  swift build -c release --package-path "$ROOT/macos" --scratch-path "$SWIFT_SCRATCH" --arch "$HOST_ARCH"
  local bin_path
  bin_path="$(swift build -c release --package-path "$ROOT/macos" --scratch-path "$SWIFT_SCRATCH" --arch "$HOST_ARCH" --show-bin-path)"
  echo "swift bin: $bin_path/Quickbar"
}

case "$MODE" in
  rust) build_rust ;;
  swift) build_swift ;;
  all)
    build_rust
    build_swift
    ;;
esac

echo
echo "to pack with this cache:"
echo "  CARGO_TARGET_DIR=$CARGO_TARGET_DIR SWIFT_SCRATCH=$SWIFT_SCRATCH $ROOT/scripts/package-macos.sh --local"
