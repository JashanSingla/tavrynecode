#!/usr/bin/env bash
# Build Linux artifacts: portable tarball, optional .deb and AppImage.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
machine="$(uname -m)"
case "$machine" in
  x86_64 | amd64) arch="x64"; deb_arch="amd64" ;;
  aarch64 | arm64) arch="arm64"; deb_arch="arm64" ;;
  *) arch="$machine"; deb_arch="$machine" ;;
esac

dist="$root/dist"
stage="$dist/TavryneCode-Linux-$arch"
rm -rf "$stage"
mkdir -p "$stage"

"$root/scripts/build-release.sh"

echo "==> staging portable archive"
install -Dm755 target/release/tavryne "$stage/tavryne"
install -Dm644 README.md "$stage/README.md"
install -Dm644 LICENSE "$stage/LICENSE"
install -Dm644 packaging/linux/tavryne.desktop "$stage/tavryne.desktop"
cp -r themes "$stage/themes"
cp -r assets "$stage/assets"

tar -C "$dist" -czf "$dist/TavryneCode-Linux-$arch.tar.gz" "TavryneCode-Linux-$arch"
echo "==> wrote dist/TavryneCode-Linux-$arch.tar.gz"

if command -v dpkg-deb >/dev/null 2>&1; then
  echo "==> building Debian package"
  deb="$dist/deb"
  rm -rf "$deb"
  mkdir -p "$deb/DEBIAN"
  sed -e "s/@VERSION@/$version/" -e "s/@ARCH@/$deb_arch/" \
    packaging/debian/control.binary > "$deb/DEBIAN/control"
  install -Dm755 target/release/tavryne "$deb/usr/bin/tavryne"
  install -Dm644 packaging/linux/tavryne.desktop \
    "$deb/usr/share/applications/tavryne.desktop"
  install -Dm644 assets/icons/tavryne.svg \
    "$deb/usr/share/icons/hicolor/scalable/apps/tavryne.svg"
  mkdir -p "$deb/usr/share/tavryne-code"
  cp -r themes assets "$deb/usr/share/tavryne-code/"
  install -Dm644 README.md "$deb/usr/share/doc/tavryne-code/README.md"
  install -Dm644 LICENSE "$deb/usr/share/doc/tavryne-code/copyright"
  install -Dm644 packaging/debian/changelog \
    "$deb/usr/share/doc/tavryne-code/changelog"

  dpkg-deb --build --root-owner-group "$deb" \
    "$dist/tavryne-code_${version}_${deb_arch}.deb"
  echo "==> wrote dist/tavryne-code_${version}_${deb_arch}.deb"
else
  echo "note: dpkg-deb not found; skipping .deb"
fi

if command -v appimagetool >/dev/null 2>&1; then
  echo "==> building AppImage"
  appdir="$dist/TavryneCode.AppDir"
  rm -rf "$appdir"
  mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" \
    "$appdir/usr/share/icons/hicolor/scalable/apps" \
    "$appdir/usr/share/tavryne-code"
  install -Dm755 target/release/tavryne "$appdir/usr/bin/tavryne"
  install -Dm644 packaging/linux/tavryne.desktop \
    "$appdir/tavryne.desktop"
  install -Dm644 packaging/linux/tavryne.desktop \
    "$appdir/usr/share/applications/tavryne.desktop"
  install -Dm644 assets/icons/tavryne.svg \
    "$appdir/tavryne.svg"
  install -Dm644 assets/icons/tavryne.svg \
    "$appdir/usr/share/icons/hicolor/scalable/apps/tavryne.svg"
  cp -r themes assets "$appdir/usr/share/tavryne-code/"
  cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/tavryne" "$@"
EOF
  chmod +x "$appdir/AppRun"
  ARCH="$arch" appimagetool "$appdir" "$dist/TavryneCode-Linux-$arch.AppImage"
  echo "==> wrote dist/TavryneCode-Linux-$arch.AppImage"
else
  echo "note: appimagetool not found; skipping AppImage"
fi
