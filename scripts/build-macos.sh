#!/usr/bin/env bash
# Run tauri build, then always ad-hoc re-sign and rebuild DMG/updater from the app.
# If Tauri fails only while packaging DMG (Finder timeout), we still package when .app exists.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/src-tauri/target/release/bundle/macos/Quickbar.app"

set +e
(cd "$ROOT" && npx tauri build)
TAURI_STATUS=$?
set -e

if [ ! -d "$APP" ]; then
  echo "build-macos: Quickbar.app missing (tauri exit $TAURI_STATUS)" >&2
  exit "$TAURI_STATUS"
fi

bash "$ROOT/scripts/ensure-macos-artifacts.sh"

if [ "$TAURI_STATUS" -ne 0 ]; then
  echo "build-macos: tauri exited $TAURI_STATUS but .app was packaged successfully"
fi
exit 0
