#!/usr/bin/env bash
# Bump Quickbar version from a single source of truth.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VERSION="${1:-}"

if [[ -z "$VERSION" ]]; then
  echo "usage: $0 <x.y.z>" >&2
  exit 1
fi

if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "invalid semver (expected x.y.z): $VERSION" >&2
  exit 1
fi

echo "$VERSION" > "$ROOT/VERSION"

# Workspace package version
python3 - "$ROOT/rust/Cargo.toml" "$VERSION" <<'PY'
import pathlib, re, sys
path = pathlib.Path(sys.argv[1])
version = sys.argv[2]
text = path.read_text()
text2, n = re.subn(
    r'(?m)^(\[workspace\.package\]\n(?:.*\n)*?version\s*=\s*)"[^"]*"',
    rf'\1"{version}"',
    text,
    count=1,
)
if n != 1:
    # Fallback: replace first bare version under workspace.package section
    text2, n = re.subn(
        r'(version\s*=\s*)"[0-9]+\.[0-9]+\.[0-9]+"',
        rf'\1"{version}"',
        text,
        count=1,
    )
if n != 1:
    raise SystemExit(f"failed to update workspace version in {path}")
path.write_text(text2)
PY

# Ensure crates inherit workspace version
for crate in quickbar-core quickbar-daemon quickbar-cli; do
  toml="$ROOT/rust/$crate/Cargo.toml"
  if grep -qE '^version\s*=\s*"' "$toml"; then
    sed -i.bak -E 's/^version\s*=\s*"[^"]+"/version.workspace = true/' "$toml"
    rm -f "$toml.bak"
  elif ! grep -q 'version.workspace = true' "$toml"; then
    # Insert after name =
    python3 - "$toml" <<'PY'
import pathlib, sys
path = pathlib.Path(sys.argv[1])
lines = path.read_text().splitlines(keepends=True)
out = []
inserted = False
for line in lines:
    out.append(line)
    if not inserted and line.startswith("name ="):
        out.append("version.workspace = true\n")
        inserted = True
path.write_text("".join(out))
PY
  fi
done

# Info.plist
PLIST="$ROOT/macos/Resources/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $VERSION" "$PLIST"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $VERSION" "$PLIST"
plutil -lint "$PLIST" >/dev/null

# Refresh Cargo.lock local package versions
cargo metadata --manifest-path "$ROOT/rust/Cargo.toml" --format-version 1 >/dev/null

echo "Bumped to $VERSION"
echo
echo "Checklist (optional docs anchors):"
echo "  - README.md version line"
echo "  - docs/SWIFT_DEV.md"
echo "  - docs/ARCHITECTURE.md"
echo "  - CHANGELOG.md (add ## $VERSION)"
echo "  - docs/NATIVE_MACOS_PLAN.md note"
echo
echo "Verify:"
echo "  cat VERSION"
echo "  grep -n 'version' rust/Cargo.toml rust/*/Cargo.toml | head"
echo "  /usr/libexec/PlistBuddy -c 'Print :CFBundleShortVersionString' macos/Resources/Info.plist"
