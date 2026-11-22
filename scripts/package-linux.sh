#!/usr/bin/env bash
# Build the Linux release artifact: the Debian package.
# Run from anywhere; paths are resolved from this script.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
machine="$(uname -m)"
case "$machine" in
  x86_64 | amd64) deb_arch="amd64" ;;
  aarch64 | arm64) deb_arch="arm64" ;;
  *) deb_arch="$machine" ;;
esac

dist="$root/dist"
mkdir -p "$dist"

"$root/scripts/build-release.sh"

if command -v desktop-file-validate >/dev/null 2>&1; then
  desktop-file-validate packaging/linux/desktop/com.tavryne.tavrynecode.desktop
fi

if ! command -v dpkg-deb >/dev/null 2>&1; then
  echo "error: dpkg-deb is required to build the Debian package" >&2
  exit 1
fi

echo "==> building Debian package"
deb="$dist/deb"
rm -rf "$deb"
mkdir -p "$deb/DEBIAN"
sed -e "s/@VERSION@/$version/" -e "s/@ARCH@/$deb_arch/" \
  packaging/linux/debian/control.binary > "$deb/DEBIAN/control"
install -Dm755 target/release/tavryne "$deb/usr/bin/tavryne"
ln -s tavryne "$deb/usr/bin/tavrynecode"
install -Dm755 packaging/coderun/install-coderun.sh \
  "$deb/usr/lib/tavryne-code/install-coderun.sh"
install -Dm644 packaging/coderun/release.env \
  "$deb/usr/lib/tavryne-code/release.env"
install -Dm755 packaging/linux/debian/postinst "$deb/DEBIAN/postinst"
install -Dm755 packaging/linux/debian/prerm "$deb/DEBIAN/prerm"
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
chmod 755 "$deb/usr/bin/tavryne" \
  "$deb/usr/lib/tavryne-code/install-coderun.sh" \
  "$deb/DEBIAN/postinst" \
  "$deb/DEBIAN/prerm"
installed_size="$(du -sk --exclude=DEBIAN "$deb" | cut -f1)"
sed -i "/^Description:/i Installed-Size: $installed_size" "$deb/DEBIAN/control"

output="$dist/tavryne-code_${version}_${deb_arch}.deb"
dpkg-deb --build --root-owner-group "$deb" "$output"
echo "==> wrote $output"
