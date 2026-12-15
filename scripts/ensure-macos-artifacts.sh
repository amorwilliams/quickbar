#!/usr/bin/env bash
# After `tauri build`: ad-hoc re-sign Quickbar.app, then rebuild DMG + updater
# archive from the signed app (never ship Tauri's unsigned / linker-signed bundle).
#
# Optional env:
#   QUICKBAR_APP_PATH  — path to Quickbar.app (default: release/bundle/macos;
#                        universal builds often use .../universal-apple-darwin/.../Quickbar.app)
#   QUICKBAR_BUNDLE_ARCH — universal | aarch64 | x86_64 | host (affects DMG name;
#                          CI sets universal explicitly on Intel or Apple silicon hosts)
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
MACOS_DEFAULT="$ROOT/src-tauri/target/release/bundle/macos"
APP="${QUICKBAR_APP_PATH:-$MACOS_DEFAULT/Quickbar.app}"
MACOS="$(cd "$(dirname "$APP")" && pwd)"
DMG_DIR="$ROOT/src-tauri/target/release/bundle/dmg"
VERSION="$(node -p "require('$ROOT/package.json').version")"
BUNDLE_ID="com.quickbar.desktop"

test -d "$APP"
test -f "$APP/Contents/MacOS/quickbar-app"
test -f "$APP/Contents/MacOS/quickbar-cli"
mkdir -p "$DMG_DIR"

ARCH_TAG="${QUICKBAR_BUNDLE_ARCH:-host}"
if [[ "$ARCH_TAG" == "host" ]]; then
  if file "$APP/Contents/MacOS/quickbar-app" | grep -qi 'universal\|x86_64.*arm64\|arm64.*x86_64'; then
    ARCH_TAG=universal
  elif file "$APP/Contents/MacOS/quickbar-app" | grep -qi 'x86_64'; then
    ARCH_TAG=x86_64
  else
    ARCH_TAG=aarch64
  fi
fi
DMG_OUT="$DMG_DIR/Quickbar_${VERSION}_${ARCH_TAG}.dmg"
TGZ="$MACOS/Quickbar.app.tar.gz"

echo "ensure-macos-artifacts: ad-hoc codesign $APP (arch=$ARCH_TAG)"
# Strip stale linker-signed / partial signatures, then sign nested bins and bundle.
codesign --force --sign - --identifier "$BUNDLE_ID" \
  "$APP/Contents/MacOS/quickbar-cli"
codesign --force --sign - --identifier "$BUNDLE_ID" \
  "$APP/Contents/MacOS/quickbar-app"
codesign --force --deep --sign - --timestamp=none --identifier "$BUNDLE_ID" \
  "$APP"

echo "ensure-macos-artifacts: verify codesign"
codesign --verify --deep --strict --verbose=2 "$APP"
codesign -dv --verbose=2 "$APP" 2>&1 | tee /tmp/quickbar-codesign-dv.txt
if ! grep -q "Identifier=$BUNDLE_ID" /tmp/quickbar-codesign-dv.txt; then
  echo "ensure-macos-artifacts: expected Identifier=$BUNDLE_ID" >&2
  exit 1
fi
if grep -qi 'code has no resources' /tmp/quickbar-codesign-dv.txt; then
  echo "ensure-macos-artifacts: bundle still has resource signature mismatch" >&2
  exit 1
fi

# Always rebuild DMG from the signed app (discard any pre-sign Tauri DMG).
echo "ensure-macos-artifacts: creating DMG via hdiutil (with Applications link)"
rm -f "$DMG_DIR"/*.dmg "$MACOS"/rw.*.dmg 2>/dev/null || true
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/quickbar-dmg.XXXXXX")"
cleanup_stage() { rm -rf "$STAGE"; }
trap cleanup_stage EXIT
ditto "$APP" "$STAGE/Quickbar.app"
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname Quickbar -srcfolder "$STAGE" -ov -format UDZO "$DMG_OUT"
trap - EXIT
cleanup_stage

# Always rebuild updater archive from the signed app.
echo "ensure-macos-artifacts: creating updater archive"
rm -f "$TGZ" "${TGZ}.sig"
tar -C "$MACOS" -czf "$TGZ" Quickbar.app

if [ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]; then
  echo "ensure-macos-artifacts: skip updater .sig (no TAURI_SIGNING_PRIVATE_KEY)"
else
  echo "ensure-macos-artifacts: tauri signer sign updater archive"
  (cd "$ROOT" && npx tauri signer sign --app-version "$VERSION" "$TGZ")
fi

echo "ensure-macos-artifacts: ok"
ls -lh "$APP/Contents/MacOS" || true
file "$APP/Contents/MacOS/quickbar-app" || true
file "$APP/Contents/MacOS/quickbar-cli" || true
ls -lh "$DMG_DIR"/*.dmg 2>/dev/null || true
ls -lh "$TGZ" "${TGZ}.sig" 2>/dev/null || true
