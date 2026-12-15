#!/usr/bin/env bash
# Run tauri build, then always ad-hoc re-sign and rebuild DMG/updater from the app.
# If Tauri fails only while packaging DMG (Finder timeout), we still package when .app exists.
#
# Usage:
#   bash scripts/build-macos.sh              # host arch (arm64 or x86_64)
#   bash scripts/build-macos.sh --universal  # arm64 + x86_64 lipo (needs both rustup targets)
# CI uses macos-15-intel + QUICKBAR_UNIVERSAL=1; APP lands under
# target/universal-apple-darwin/... with QUICKBAR_BUNDLE_ARCH=universal.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
UNIVERSAL=0
if [[ "${1:-}" == "--universal" ]] || [[ "${QUICKBAR_UNIVERSAL:-}" == "1" ]]; then
  UNIVERSAL=1
  export QUICKBAR_UNIVERSAL=1
fi

if [[ "$UNIVERSAL" == "1" ]]; then
  APP="$ROOT/src-tauri/target/universal-apple-darwin/release/bundle/macos/Quickbar.app"
  export QUICKBAR_BUNDLE_ARCH=universal
else
  APP="$ROOT/src-tauri/target/release/bundle/macos/Quickbar.app"
  export QUICKBAR_BUNDLE_ARCH=host
fi

# Avoid bash 3.2 `set -u` unbound-variable on empty "${TAURI_ARGS[@]}".
set +e
if [[ "$UNIVERSAL" == "1" ]]; then
  (cd "$ROOT" && npx tauri build --target universal-apple-darwin)
else
  (cd "$ROOT" && npx tauri build)
fi
TAURI_STATUS=$?
set -e

if [ ! -d "$APP" ]; then
  # Fallback: some Tauri versions still emit under release/ for universal.
  ALT="$ROOT/src-tauri/target/release/bundle/macos/Quickbar.app"
  if [[ "$UNIVERSAL" == "1" && -d "$ALT" ]]; then
    APP="$ALT"
  else
    echo "build-macos: Quickbar.app missing (tauri exit $TAURI_STATUS)" >&2
    exit "$TAURI_STATUS"
  fi
fi

export QUICKBAR_APP_PATH="$APP"
bash "$ROOT/scripts/ensure-macos-artifacts.sh"

if [ "$TAURI_STATUS" -ne 0 ]; then
  echo "build-macos: tauri exited $TAURI_STATUS but .app was packaged successfully"
fi
exit 0
