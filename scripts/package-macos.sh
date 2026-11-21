#!/usr/bin/env bash
# Build a macOS .app bundle and, when available, a DMG.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
dist="$root/dist"
app="$dist/Tavryne Code.app"

"$root/scripts/build-release.sh"

echo "==> staging app bundle"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
install -m755 target/release/tavryne "$app/Contents/MacOS/tavryne"
install -m644 packaging/macos/Info.plist "$app/Contents/Info.plist"
install -m644 README.md "$app/Contents/Resources/README.md"
install -m644 LICENSE "$app/Contents/Resources/LICENSE"
cp -r themes "$app/Contents/Resources/themes"
cp -r assets "$app/Contents/Resources/assets"

if [[ -f assets/icons/tavryne.icns ]]; then
  install -m644 assets/icons/tavryne.icns "$app/Contents/Resources/tavryne.icns"
else
  echo "note: assets/icons/tavryne.icns not found; using the default app icon"
fi

if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
  echo "==> signing with $CODESIGN_IDENTITY"
  codesign --force --deep --options runtime \
    --sign "$CODESIGN_IDENTITY" "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
else
  echo "note: CODESIGN_IDENTITY is unset; the bundle is unsigned"
fi

if command -v hdiutil >/dev/null 2>&1; then
  dmg="$dist/TavryneCode-macOS-$version.dmg"
  rm -f "$dmg"
  hdiutil create -volname "Tavryne Code" -srcfolder "$app" \
    -ov -format UDZO "$dmg"
  echo "==> wrote $dmg"
else
  echo "note: hdiutil not found; skipping DMG"
fi
