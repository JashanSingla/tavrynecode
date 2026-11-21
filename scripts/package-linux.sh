#!/usr/bin/env bash
# Build the Linux release artifacts: portable tarball, Debian package and
# AppImage. Run from anywhere; paths are resolved from this script.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
machine="$(uname -m)"
case "$machine" in
  x86_64 | amd64) arch="x64"; deb_arch="amd64"; appimage_arch="x86_64" ;;
  aarch64 | arm64) arch="arm64"; deb_arch="arm64"; appimage_arch="aarch64" ;;
  *) arch="$machine"; deb_arch="$machine"; appimage_arch="$machine" ;;
esac

dist="$root/dist"
stage="$dist/TavryneCode-$version-Linux-$arch"
rm -rf "$stage"
mkdir -p "$stage"

"$root/scripts/build-release.sh"

echo "==> staging portable archive"
install -Dm755 target/release/tavryne "$stage/tavryne"
install -Dm644 README.md "$stage/README.md"
install -Dm644 LICENSE "$stage/LICENSE"
install -Dm644 packaging/linux/desktop/com.tavryne.tavrynecode.desktop "$stage/com.tavryne.tavrynecode.desktop"
install -Dm644 packaging/linux/icons/hicolor/scalable/apps/tavryne.svg \
  "$stage/tavryne.svg"
cp -r themes "$stage/themes"
cp -r assets "$stage/assets"
find "$stage" -type d -exec chmod 755 {} +
find "$stage" -type f -exec chmod 644 {} +
chmod 755 "$stage/tavryne"
ln -s tavryne "$stage/tavrynecode"

tar -C "$dist" -czf "$dist/TavryneCode-$version-Linux-$arch.tar.gz" \
  "TavryneCode-$version-Linux-$arch"
echo "==> wrote dist/TavryneCode-$version-Linux-$arch.tar.gz"

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate packaging/linux/desktop/com.tavryne.tavrynecode.desktop
fi

if command -v dpkg-deb >/dev/null 2>&1; then
  echo "==> building Debian package"
  deb="$dist/deb"
  rm -rf "$deb"
  mkdir -p "$deb/DEBIAN"
  sed -e "s/@VERSION@/$version/" -e "s/@ARCH@/$deb_arch/" \
    packaging/linux/debian/control.binary > "$deb/DEBIAN/control"
  install -Dm755 target/release/tavryne "$deb/usr/bin/tavryne"
  ln -s tavryne "$deb/usr/bin/tavrynecode"
  install -Dm644 packaging/linux/desktop/com.tavryne.tavrynecode.desktop \
    "$deb/usr/share/applications/com.tavryne.tavrynecode.desktop"
  install -Dm644 packaging/linux/metainfo/com.tavryne.tavrynecode.metainfo.xml \
    "$deb/usr/share/metainfo/com.tavryne.tavrynecode.metainfo.xml"

  for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 \
      "packaging/linux/icons/hicolor/${size}x${size}/apps/tavryne.png" \
      "$deb/usr/share/icons/hicolor/${size}x${size}/apps/tavryne.png"
  done
  install -Dm644 packaging/linux/icons/hicolor/scalable/apps/tavryne.svg \
    "$deb/usr/share/icons/hicolor/scalable/apps/tavryne.svg"

  mkdir -p "$deb/usr/share/tavryne-code"
  cp -r themes assets "$deb/usr/share/tavryne-code/"
  install -Dm644 README.md "$deb/usr/share/doc/tavryne-code/README.md"
  install -Dm644 LICENSE "$deb/usr/share/doc/tavryne-code/copyright"
  install -Dm644 packaging/linux/debian/changelog \
    "$deb/usr/share/doc/tavryne-code/changelog"
  gzip -9 -n "$deb/usr/share/doc/tavryne-code/changelog"

  find "$deb" -type d -exec chmod 755 {} +
  find "$deb" -type f -exec chmod 644 {} +
  chmod 755 "$deb/usr/bin/tavryne"
  installed_size="$(du -sk --exclude=DEBIAN "$deb" | cut -f1)"
  sed -i "/^Description:/i Installed-Size: $installed_size" "$deb/DEBIAN/control"

  dpkg-deb --build --root-owner-group "$deb" \
    "$dist/tavryne-code_${version}_${deb_arch}.deb"
  echo "==> wrote dist/tavryne-code_${version}_${deb_arch}.deb"
else
  echo "note: dpkg-deb not found; skipping .deb"
fi

if command -v appimagetool >/dev/null 2>&1; then
  echo "==> building AppImage"
  appdir="$dist/TavryneCode-$version.AppDir"
  rm -rf "$appdir"
  mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" \
    "$appdir/usr/share/metainfo" \
    "$appdir/usr/share/icons/hicolor/scalable/apps" \
    "$appdir/usr/share/tavryne-code"
  install -Dm755 target/release/tavryne "$appdir/usr/bin/tavryne"
  ln -s tavryne "$appdir/usr/bin/tavrynecode"
  install -Dm644 packaging/linux/desktop/com.tavryne.tavrynecode.desktop \
    "$appdir/com.tavryne.tavrynecode.desktop"
  echo "X-AppImage-Version=$version" >> "$appdir/com.tavryne.tavrynecode.desktop"
  install -Dm644 packaging/linux/desktop/com.tavryne.tavrynecode.desktop \
    "$appdir/usr/share/applications/com.tavryne.tavrynecode.desktop"
  install -Dm644 packaging/linux/metainfo/com.tavryne.tavrynecode.metainfo.xml \
    "$appdir/usr/share/metainfo/com.tavryne.tavrynecode.appdata.xml"
  install -Dm644 packaging/linux/icons/hicolor/256x256/apps/tavryne.png \
    "$appdir/tavryne.png"
  install -Dm644 packaging/linux/icons/hicolor/256x256/apps/tavryne.png \
    "$appdir/.DirIcon"
  install -Dm644 packaging/linux/icons/hicolor/scalable/apps/tavryne.svg \
    "$appdir/usr/share/icons/hicolor/scalable/apps/tavryne.svg"
  for size in 16 24 32 48 64 128 256 512; do
    install -Dm644 \
      "packaging/linux/icons/hicolor/${size}x${size}/apps/tavryne.png" \
      "$appdir/usr/share/icons/hicolor/${size}x${size}/apps/tavryne.png"
  done
  cp -r themes assets "$appdir/usr/share/tavryne-code/"
  cat > "$appdir/AppRun" <<'EOF'
#!/bin/sh
HERE="$(dirname "$(readlink -f "$0")")"
exec "$HERE/usr/bin/tavryne" "$@"
EOF
  chmod +x "$appdir/AppRun"
  find "$appdir" -type d -exec chmod 755 {} +
  find "$appdir" -type f -exec chmod 644 {} +
  chmod 755 "$appdir/AppRun" "$appdir/usr/bin/tavryne"

  ARCH="$appimage_arch" VERSION="$version" appimagetool "$appdir" \
    "$dist/TavryneCode-$version-Linux-$arch.AppImage"
  echo "==> wrote dist/TavryneCode-$version-Linux-$arch.AppImage"
else
  echo "note: appimagetool not found; skipping AppImage"
fi
