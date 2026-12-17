#!/usr/bin/env bash
# Build universal (arm64 + x86_64) Swift Quickbar binary + resource bundle.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/build/universal"
mkdir -p "$OUT"

BIN_ARM64=""
BIN_X86_64=""

for arch in arm64 x86_64; do
  scratch="$ROOT/macos/.build/universal-$arch"
  mkdir -p "$scratch"
  swift build -c release --package-path "$ROOT/macos" --scratch-path "$scratch" --arch "$arch"
  bin_path="$(swift build -c release --package-path "$ROOT/macos" --scratch-path "$scratch" --arch "$arch" --show-bin-path)"
  if [[ ! -x "$bin_path/Quickbar" ]]; then
    echo "missing Quickbar binary at $bin_path/Quickbar" >&2
    exit 1
  fi
  echo "built $arch -> $bin_path"
  if [[ "$arch" == "arm64" ]]; then
    BIN_ARM64="$bin_path"
  else
    BIN_X86_64="$bin_path"
  fi
done

lipo -create \
  "$BIN_ARM64/Quickbar" \
  "$BIN_X86_64/Quickbar" \
  -output "$OUT/Quickbar"
chmod +x "$OUT/Quickbar"

rm -rf "$OUT/Quickbar_Quickbar.bundle"
cp -R "$BIN_ARM64/Quickbar_Quickbar.bundle" "$OUT/"

archs="$(lipo -archs "$OUT/Quickbar")"
case " $archs " in
  *" arm64 "*|*"arm64 "*|*" arm64"*) ;;
  *) echo "not universal: Quickbar ($archs)" >&2; exit 1 ;;
esac
case " $archs " in
  *" x86_64 "*|*"x86_64 "*|*" x86_64"*) ;;
  *)
    # lipo -archs prints "x86_64 arm64" or "arm64 x86_64"
    if [[ "$archs" != *x86_64* ]]; then
      echo "not universal: Quickbar ($archs)" >&2
      exit 1
    fi
    ;;
esac
if [[ "$archs" != *arm64* || "$archs" != *x86_64* ]]; then
  echo "not universal: Quickbar ($archs)" >&2
  exit 1
fi

echo "Quickbar: $archs"
echo "Wrote $OUT/Quickbar and Quickbar_Quickbar.bundle"
