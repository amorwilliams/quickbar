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
    exec "$ROOT/scripts/build-rust-universal.sh"
    ;;
  *)
    echo "usage: $0 [debug|release|universal]" >&2
    exit 1
    ;;
esac
