#!/usr/bin/env bash
# Build quickbar-daemon + quickbar CLI from the rust/ workspace.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MODE="${1:-release}"
MANIFEST="$ROOT/rust/Cargo.toml"

case "$MODE" in
  debug)
    cargo build --manifest-path "$MANIFEST" --bins
    ;;
  release)
    cargo build --manifest-path "$MANIFEST" --release --bins
    ;;
  universal)
    # Placeholder: build release for host; Phase 5 can lipo multi-arch.
    echo "build-rust.sh: universal placeholder — building host release bins" >&2
    cargo build --manifest-path "$MANIFEST" --release --bins
    ;;
  *)
    echo "usage: $0 [debug|release|universal]" >&2
    exit 1
    ;;
esac
