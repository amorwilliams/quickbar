#!/usr/bin/env bash
# Assemble Quickbar.app, sign ad-hoc, and emit release assets under dist/.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SKIP_BUILD=0
REQUIRE_SIGNING=0

for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --require-signing) REQUIRE_SIGNING=1 ;;
    -h|--help)
      echo "usage: $0 [--skip-build] [--require-signing]"
      exit 0
      ;;
    *)
      echo "unknown arg: $arg" >&2
      exit 1
      ;;
  esac
done

VERSION="$(tr -d '[:space:]' < "$ROOT/VERSION")"
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "invalid VERSION: $VERSION" >&2
  exit 1
fi

APP="$ROOT/build/macos/Quickbar.app"
CONTENTS="$APP/Contents"
MACOS_DIR="$CONTENTS/MacOS"
RES="$CONTENTS/Resources"
DIST="$ROOT/dist"
RUST_UNI="$ROOT/rust/target/macos-universal"
SWIFT_UNI="$ROOT/build/universal"

if [[ "$SKIP_BUILD" -eq 0 ]]; then
  "$ROOT/scripts/build-rust-universal.sh"
  "$ROOT/scripts/build-swift-universal.sh"
else
  echo "skipping build (--skip-build)"
fi

for f in "$RUST_UNI/quickbar-daemon" "$RUST_UNI/quickbar-cli" "$SWIFT_UNI/Quickbar"; do
  if [[ ! -x "$f" ]]; then
    echo "missing build product: $f" >&2
    exit 1
  fi
done
if [[ ! -d "$SWIFT_UNI/Quickbar_Quickbar.bundle" ]]; then
  echo "missing Quickbar_Quickbar.bundle" >&2
  exit 1
fi

rm -rf "$APP"
mkdir -p "$MACOS_DIR" "$RES"

# Binaries
cp "$SWIFT_UNI/Quickbar" "$MACOS_DIR/Quickbar"
cp "$RUST_UNI/quickbar-daemon" "$MACOS_DIR/quickbar-daemon"
cp "$RUST_UNI/quickbar-cli" "$MACOS_DIR/quickbar-cli"
chmod 755 "$MACOS_DIR/Quickbar" "$MACOS_DIR/quickbar-daemon" "$MACOS_DIR/quickbar-cli"

# Compatibility shim for old Tauri path Contents/MacOS/quickbar-app
cat > "$MACOS_DIR/quickbar-app" <<'SH'
#!/bin/sh
exec "$(dirname "$0")/Quickbar" "$@"
SH
chmod 755 "$MACOS_DIR/quickbar-app"

# Info.plist + PkgInfo
cp "$ROOT/macos/Resources/Info.plist" "$CONTENTS/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" "$CONTENTS/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VERSION" "$CONTENTS/Info.plist"
if ! /usr/libexec/PlistBuddy -c "Print :CFBundleIconFile" "$CONTENTS/Info.plist" >/dev/null 2>&1; then
  /usr/libexec/PlistBuddy -c "Add :CFBundleIconFile string icon.icns" "$CONTENTS/Info.plist"
fi
plutil -lint "$CONTENTS/Info.plist" >/dev/null
printf 'APPL????' > "$CONTENTS/PkgInfo"

# Resources
cp "$ROOT/macos/Resources/icon.icns" "$RES/icon.icns"
cp "$ROOT/macos/Sources/Quickbar/Resources/tray-template.png" "$RES/tray-template.png"
cp "$ROOT/macos/Sources/Quickbar/Resources/tray-template@2x.png" "$RES/tray-template@2x.png"
rm -rf "$RES/Quickbar_Quickbar.bundle"
cp -R "$SWIFT_UNI/Quickbar_Quickbar.bundle" "$RES/"
rm -rf "$RES/tools" "$RES/prompts" "$RES/skills"
cp -R "$ROOT/tools" "$RES/tools"
cp -R "$ROOT/prompts" "$RES/prompts"
mkdir -p "$RES/skills/quickbar-tool-maker"
cp "$ROOT/skills/quickbar-tool-maker/SKILL.md" "$RES/skills/quickbar-tool-maker/SKILL.md"

# Ad-hoc codesign inside-out
IDENT="com.quickbar.desktop"
for b in quickbar-daemon quickbar-cli quickbar-app Quickbar; do
  codesign --force --sign - --timestamp=none --identifier "$IDENT" "$MACOS_DIR/$b"
done
codesign --force --sign - --timestamp=none --identifier "$IDENT" "$APP"
codesign --verify --deep --strict --verbose=2 "$APP"
codesign_info="$(codesign -dv --verbose=2 "$APP" 2>&1 || true)"
echo "$codesign_info" | grep -q "Identifier=$IDENT"

for b in Quickbar quickbar-daemon quickbar-cli; do
  archs="$(lipo -archs "$MACOS_DIR/$b")"
  if [[ "$archs" != *arm64* || "$archs" != *x86_64* ]]; then
    echo "not universal: $b ($archs)" >&2
    exit 1
  fi
done

# Dist assets
mkdir -p "$DIST"
rm -f "$DIST"/Quickbar-macos-universal.app.zip \
  "$DIST"/Quickbar.app.tar.gz \
  "$DIST"/Quickbar.app.tar.gz.sig \
  "$DIST"/Quickbar.app.tar.gz.ed25519 \
  "$DIST"/Quickbar-macos-universal.dmg \
  "$DIST"/quickbar-cli-macos-universal \
  "$DIST"/quickbar-cli-macos-universal.zip \
  "$DIST"/latest.json

ditto -c -k --keepParent "$APP" "$DIST/Quickbar-macos-universal.app.zip"
COPYFILE_DISABLE=1 tar -C "$ROOT/build/macos" -czf "$DIST/Quickbar.app.tar.gz" Quickbar.app
tar_top="$(tar -tzf "$DIST/Quickbar.app.tar.gz" | head -n 1 || true)"
if [[ "$tar_top" != "Quickbar.app/" ]]; then
  echo "tar top entry must be Quickbar.app/, got: $tar_top" >&2
  exit 1
fi

cp "$MACOS_DIR/quickbar-cli" "$DIST/quickbar-cli-macos-universal"
chmod +x "$DIST/quickbar-cli-macos-universal"
(
  cd "$DIST"
  rm -f quickbar-cli-macos-universal.zip
  zip -q -X quickbar-cli-macos-universal.zip quickbar-cli-macos-universal
)

DMG_STAGE="$(mktemp -d /tmp/quickbar-dmg-XXXXXX)"
cleanup_dmg() { rm -rf "$DMG_STAGE"; }
trap cleanup_dmg EXIT
ditto "$APP" "$DMG_STAGE/Quickbar.app"
ln -s /Applications "$DMG_STAGE/Applications"
hdiutil create -volname Quickbar -srcfolder "$DMG_STAGE" -ov -format UDZO \
  "$DIST/Quickbar-macos-universal.dmg" >/dev/null
trap - EXIT
cleanup_dmg

# Signing (optional locally; required with --require-signing)
have_update_key=0
have_tauri_key=0

resolve_update_key() {
  local v="${QUICKBAR_UPDATE_SIGNING_KEY:-}"
  if [[ -z "$v" ]]; then
    return 1
  fi
  if [[ -f "$v" ]]; then
    export QUICKBAR_UPDATE_SIGNING_KEY="$(tr -d '[:space:]' < "$v")"
  fi
  [[ -n "${QUICKBAR_UPDATE_SIGNING_KEY:-}" ]]
}

resolve_tauri_key_env() {
  local v="${TAURI_SIGNING_PRIVATE_KEY:-}"
  if [[ -z "$v" ]]; then
    return 1
  fi
  if [[ -f "$v" ]]; then
    export TAURI_SIGNING_PRIVATE_KEY_PATH="$v"
    unset TAURI_SIGNING_PRIVATE_KEY
  fi
  [[ -n "${TAURI_SIGNING_PRIVATE_KEY:-}${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" ]]
}

if resolve_update_key; then
  have_update_key=1
fi
if resolve_tauri_key_env; then
  have_tauri_key=1
fi

if [[ "$REQUIRE_SIGNING" -eq 1 ]]; then
  if [[ "$have_update_key" -ne 1 ]]; then
    echo "missing QUICKBAR_UPDATE_SIGNING_KEY (required)" >&2
    exit 1
  fi
  if [[ "$have_tauri_key" -ne 1 ]]; then
    echo "missing TAURI_SIGNING_PRIVATE_KEY (required)" >&2
    exit 1
  fi
fi

if [[ "$have_update_key" -eq 1 ]]; then
  swift "$ROOT/scripts/update-signer.swift" sign \
    --file "$DIST/Quickbar.app.tar.gz" \
    --out "$DIST/Quickbar.app.tar.gz.ed25519"
else
  echo "warning: skipping Ed25519 signature (no QUICKBAR_UPDATE_SIGNING_KEY)" >&2
fi

if [[ "$have_tauri_key" -eq 1 ]]; then
  export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
  # npx signer expects literal key in TAURI_SIGNING_PRIVATE_KEY, or -f / PATH.
  if [[ -n "${TAURI_SIGNING_PRIVATE_KEY_PATH:-}" && -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ]]; then
    npx --yes @tauri-apps/cli@2.13.1 signer sign \
      --app-version "$VERSION" \
      -f "$TAURI_SIGNING_PRIVATE_KEY_PATH" \
      "$DIST/Quickbar.app.tar.gz"
  else
    npx --yes @tauri-apps/cli@2.13.1 signer sign \
      --app-version "$VERSION" \
      "$DIST/Quickbar.app.tar.gz"
  fi
  if [[ ! -s "$DIST/Quickbar.app.tar.gz.sig" ]]; then
    echo "expected dist/Quickbar.app.tar.gz.sig after tauri signer" >&2
    exit 1
  fi
else
  echo "warning: skipping legacy minisign (.sig) (no TAURI_SIGNING_PRIVATE_KEY)" >&2
fi

REPO="${GITHUB_REPOSITORY:-amorwilliams/quickbar}"
TAG_NAME="${GITHUB_REF_NAME:-v$VERSION}"
if [[ "$TAG_NAME" != v* ]]; then
  TAG_NAME="v$TAG_NAME"
fi
DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${TAG_NAME}/Quickbar.app.tar.gz"

if [[ -s "$DIST/Quickbar.app.tar.gz.sig" && -s "$DIST/Quickbar.app.tar.gz.ed25519" ]]; then
  python3 "$ROOT/scripts/generate-latest-json.py" \
    --version "$VERSION" \
    --notes "Quickbar v${VERSION} (macOS universal)" \
    --url "$DOWNLOAD_URL" \
    --file "$DIST/Quickbar.app.tar.gz" \
    --legacy-signature-file "$DIST/Quickbar.app.tar.gz.sig" \
    --ed25519-signature-file "$DIST/Quickbar.app.tar.gz.ed25519" \
    --out "$DIST/latest.json"
else
  echo "warning: skipping latest.json (need both .sig and .ed25519)" >&2
fi

echo
echo "Packaged Quickbar $VERSION -> $APP"
echo "dist:"
ls -la "$DIST"
