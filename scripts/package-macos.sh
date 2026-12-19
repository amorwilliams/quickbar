#!/usr/bin/env bash
# Assemble Quickbar.app, sign ad-hoc, and emit release assets under dist/.
# Use --local for a host-arch-only fast pack that skips dist/ publish assets.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SKIP_BUILD=0
REQUIRE_SIGNING=0
LOCAL=0

for arg in "$@"; do
  case "$arg" in
    --skip-build) SKIP_BUILD=1 ;;
    --require-signing) REQUIRE_SIGNING=1 ;;
    --local) LOCAL=1 ;;
    -h|--help)
      echo "usage: $0 [--local] [--skip-build] [--require-signing]"
      echo "  --local            host-arch only; skip dist/ publish assets"
      echo "  --skip-build       reuse existing build products"
      echo "  --require-signing  require update signing keys (universal/CI only)"
      exit 0
      ;;
    *)
      echo "unknown arg: $arg" >&2
      exit 1
      ;;
  esac
done

if [[ "$LOCAL" -eq 1 && "$REQUIRE_SIGNING" -eq 1 ]]; then
  echo "--local and --require-signing are mutually exclusive" >&2
  exit 1
fi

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
# Default rust/target; honor caller-set CARGO_TARGET_DIR for universal lookup too.
rust_uni_root="${CARGO_TARGET_DIR:-$ROOT/rust/target}"
case "$rust_uni_root" in
  /*) ;;
  *) rust_uni_root="$PWD/$rust_uni_root" ;;
esac
RUST_UNI="$rust_uni_root/macos-universal"
SWIFT_UNI="$ROOT/build/universal"

HOST_ARCH=""
RUST_DAEMON=""
RUST_CLI=""
SWIFT_BIN=""
SWIFT_BUNDLE=""

if [[ "$LOCAL" -eq 1 ]]; then
  HOST_ARCH="$(uname -m)"
  case "$HOST_ARCH" in
    arm64|x86_64) ;;
    *)
      echo "unsupported host arch for --local: $HOST_ARCH (need arm64 or x86_64)" >&2
      exit 1
      ;;
  esac

  # Defaults stay rust/target and macos/.build (CI unchanged). Honor caller env only.
  rust_target="${CARGO_TARGET_DIR:-$ROOT/rust/target}"
  case "$rust_target" in
    /*) ;;
    *) rust_target="$PWD/$rust_target" ;;
  esac
  RUST_DAEMON="$rust_target/release/quickbar-daemon"
  RUST_CLI="$rust_target/release/quickbar"
  if [[ -n "${SWIFT_SCRATCH:-}" ]]; then
    case "$SWIFT_SCRATCH" in
      /*) ;;
      *) SWIFT_SCRATCH="$PWD/$SWIFT_SCRATCH" ;;
    esac
  else
    SWIFT_SCRATCH="$ROOT/macos/.build/local-$HOST_ARCH"
  fi

  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    cargo build --manifest-path "$ROOT/rust/Cargo.toml" --release --bins
    mkdir -p "$SWIFT_SCRATCH"
    swift build -c release --package-path "$ROOT/macos" --scratch-path "$SWIFT_SCRATCH" --arch "$HOST_ARCH"
  else
    echo "skipping build (--skip-build)"
  fi

  SWIFT_BIN_PATH="$(swift build -c release --package-path "$ROOT/macos" --scratch-path "$SWIFT_SCRATCH" --arch "$HOST_ARCH" --show-bin-path)"
  SWIFT_BIN="$SWIFT_BIN_PATH/Quickbar"
  SWIFT_BUNDLE="$SWIFT_BIN_PATH/Quickbar_Quickbar.bundle"

  for f in "$RUST_DAEMON" "$RUST_CLI" "$SWIFT_BIN"; do
    if [[ ! -x "$f" ]]; then
      echo "missing build product: $f" >&2
      exit 1
    fi
  done
  if [[ ! -d "$SWIFT_BUNDLE" ]]; then
    echo "missing Quickbar_Quickbar.bundle" >&2
    exit 1
  fi
else
  if [[ "$SKIP_BUILD" -eq 0 ]]; then
    "$ROOT/scripts/build-rust-universal.sh"
    "$ROOT/scripts/build-swift-universal.sh"
  else
    echo "skipping build (--skip-build)"
  fi

  RUST_DAEMON="$RUST_UNI/quickbar-daemon"
  RUST_CLI="$RUST_UNI/quickbar-cli"
  SWIFT_BIN="$SWIFT_UNI/Quickbar"
  SWIFT_BUNDLE="$SWIFT_UNI/Quickbar_Quickbar.bundle"

  for f in "$RUST_DAEMON" "$RUST_CLI" "$SWIFT_BIN"; do
    if [[ ! -x "$f" ]]; then
      echo "missing build product: $f" >&2
      exit 1
    fi
  done
  if [[ ! -d "$SWIFT_BUNDLE" ]]; then
    echo "missing Quickbar_Quickbar.bundle" >&2
    exit 1
  fi
fi

rm -rf "$APP"
mkdir -p "$MACOS_DIR" "$RES"

# Binaries
cp "$SWIFT_BIN" "$MACOS_DIR/Quickbar"
cp "$RUST_DAEMON" "$MACOS_DIR/quickbar-daemon"
cp "$RUST_CLI" "$MACOS_DIR/quickbar-cli"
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
cp -R "$SWIFT_BUNDLE" "$RES/"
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
  if [[ "$LOCAL" -eq 1 ]]; then
    if [[ "$archs" != "$HOST_ARCH" ]]; then
      echo "expected single-arch $HOST_ARCH: $b ($archs)" >&2
      exit 1
    fi
  else
    if [[ "$archs" != *arm64* || "$archs" != *x86_64* ]]; then
      echo "not universal: $b ($archs)" >&2
      exit 1
    fi
  fi
done

if [[ "$LOCAL" -eq 1 ]]; then
  echo
  echo "Packaged Quickbar $VERSION (local $HOST_ARCH) -> $APP"
  echo "(skipped dist/ publish assets)"
  exit 0
fi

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
