#!/usr/bin/env bash
# Build a universal macOS application bundle, DMG and ZIP.
#
# The DMG includes an optional installer for /usr/local/bin/tavrynecode.
#
# Signing and notarization activate when the corresponding environment
# variables are present:
#   CODESIGN_IDENTITY       Developer ID Application identity
#   APPLE_ID                Apple account for notarytool
#   APPLE_TEAM_ID           Apple team identifier
#   APPLE_APP_PASSWORD      App-specific password for notarytool
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
dist="$root/dist"
app="$dist/Tavryne Code.app"
dmg="$dist/TavryneCode-$version-universal.dmg"
zip="$dist/TavryneCode-$version-universal.zip"

export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"

echo "==> building universal binary"
rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null
cargo build --release --target aarch64-apple-darwin
cargo build --release --target x86_64-apple-darwin

rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
lipo -create \
  target/aarch64-apple-darwin/release/tavryne \
  target/x86_64-apple-darwin/release/tavryne \
  -output "$app/Contents/MacOS/tavryne"
chmod +x "$app/Contents/MacOS/tavryne"
lipo -info "$app/Contents/MacOS/tavryne"

echo "==> staging app bundle"
install -m644 packaging/macos/Info.plist "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleShortVersionString $version" \
  "$app/Contents/Info.plist"
/usr/libexec/PlistBuddy -c "Set :CFBundleVersion $version" \
  "$app/Contents/Info.plist"
install -m644 packaging/macos/icon.icns "$app/Contents/Resources/icon.icns"
install -m644 README.md "$app/Contents/Resources/README.md"
install -m644 LICENSE "$app/Contents/Resources/LICENSE"
install -m755 packaging/macos/install-cli.command \
  "$app/Contents/Resources/install-cli.command"
install -m755 packaging/coderun/install-coderun.sh \
  "$app/Contents/Resources/install-coderun.sh"
install -m644 packaging/coderun/release.env \
  "$app/Contents/Resources/release.env"
install -m644 packaging/macos/README-DMG.txt \
  "$app/Contents/Resources/README-DMG.txt"
cp -r themes "$app/Contents/Resources/themes"
cp -r assets "$app/Contents/Resources/assets"
printf 'APPL????' > "$app/Contents/PkgInfo"

if [[ -n "${CODESIGN_IDENTITY:-}" ]]; then
  echo "==> signing with $CODESIGN_IDENTITY"
  codesign --force --options runtime --timestamp \
    --entitlements packaging/macos/entitlements.plist \
    --sign "$CODESIGN_IDENTITY" "$app"
  codesign --verify --deep --strict --verbose=2 "$app"
else
  echo "note: CODESIGN_IDENTITY is unset; the bundle is unsigned"
fi

if [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  if [[ -z "${CODESIGN_IDENTITY:-}" ]]; then
    echo "error: notarization requires a signed bundle" >&2
    exit 1
  fi

  echo "==> notarizing the application"
  notarize_zip="$dist/TavryneCode-$version-notarize.zip"
  ditto -c -k --sequesterRsrc --keepParent "$app" "$notarize_zip"
  xcrun notarytool submit "$notarize_zip" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait
  xcrun stapler staple "$app"
  xcrun stapler validate "$app"
  rm -f "$notarize_zip"
else
  echo "note: notarization credentials are unset; the app is not notarized"
fi

echo "==> creating universal ZIP"
rm -f "$zip"
ditto -c -k --sequesterRsrc --keepParent "$app" "$zip"

echo "==> creating universal DMG"
dmg_stage="$dist/dmg"
rm -rf "$dmg_stage"
mkdir -p "$dmg_stage"
cp -R "$app" "$dmg_stage/"
ln -s /Applications "$dmg_stage/Applications"
install -m755 packaging/macos/install-cli.command \
  "$dmg_stage/Install Command Line Tool.command"
install -m644 packaging/macos/README-DMG.txt "$dmg_stage/README.txt"
rm -f "$dmg"
hdiutil create -volname "Tavryne Code" -srcfolder "$dmg_stage" \
  -ov -format UDZO "$dmg"

if [[ -n "${APPLE_ID:-}" && -n "${APPLE_TEAM_ID:-}" && -n "${APPLE_APP_PASSWORD:-}" ]]; then
  echo "==> notarizing the disk image"
  xcrun notarytool submit "$dmg" \
    --apple-id "$APPLE_ID" \
    --team-id "$APPLE_TEAM_ID" \
    --password "$APPLE_APP_PASSWORD" \
    --wait
  xcrun stapler staple "$dmg"
  xcrun stapler validate "$dmg"
  spctl -a -vv -t install "$dmg"
fi

echo "==> wrote $dmg"
echo "==> wrote $zip"
