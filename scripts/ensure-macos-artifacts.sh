#!/usr/bin/env bash
# Ensure DMG + updater (.tar.gz/.sig) exist after `tauri build`.
# Falls back to hdiutil / tauri signer when Finder-based DMG packaging fails
# (common in headless / automation environments).
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MACOS="$ROOT/src-tauri/target/release/bundle/macos"
DMG_DIR="$ROOT/src-tauri/target/release/bundle/dmg"
APP="$MACOS/Quickbar.app"
VERSION="$(node -p "require('$ROOT/package.json').version")"
DMG_OUT="$DMG_DIR/Quickbar_${VERSION}_aarch64.dmg"
TGZ="$MACOS/Quickbar.app.tar.gz"

test -d "$APP"
mkdir -p "$DMG_DIR"

if ! ls "$DMG_DIR"/*.dmg >/dev/null 2>&1; then
  echo "ensure-macos-artifacts: creating DMG via hdiutil"
  rm -f "$MACOS"/rw.*.dmg 2>/dev/null || true
  hdiutil create -volname Quickbar -srcfolder "$APP" -ov -format UDZO "$DMG_OUT"
fi

if [ ! -f "$TGZ" ]; then
  echo "ensure-macos-artifacts: creating $TGZ"
  tar -C "$MACOS" -czf "$TGZ" Quickbar.app
fi

if [ ! -f "${TGZ}.sig" ]; then
  if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]; then
    echo "ensure-macos-artifacts: skip signing (no TAURI_SIGNING_PRIVATE_KEY)"
  else
    echo "ensure-macos-artifacts: signing updater archive"
    (cd "$ROOT" && npx tauri signer sign --app-version "$VERSION" "$TGZ")
  fi
fi

echo "ensure-macos-artifacts: ok"
ls -lh "$APP/Contents/MacOS" || true
ls -lh "$DMG_DIR"/*.dmg 2>/dev/null || true
ls -lh "$TGZ" "${TGZ}.sig" 2>/dev/null || true
