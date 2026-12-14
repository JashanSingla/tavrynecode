#!/bin/sh
# Pack a FluxCode binary into an AppImage:
#   sh packaging/linux/appimage.sh <fluxcode binary> <out.AppImage> <appimagetool> <runtime>
#
# appimagetool and its runtime are passed in (not fetched here) so the release job
# can pin them and check their SHA-256 first. Without --runtime-file, appimagetool
# downloads the newest runtime on its own.
set -eu

bin=$1 out=$2 tool=$3 runtime=$4
here=$(cd "$(dirname "$0")" && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
app="$dir/FluxCode.AppDir"

mkdir -p "$app/usr/bin"
install -m 755 "$bin" "$app/usr/bin/fluxcode"
install -m 644 "$here/fluxcode.desktop" "$app/fluxcode.desktop"
install -m 644 "$here/../../assets/icon.png" "$app/fluxcode.png"
ln -s usr/bin/fluxcode "$app/AppRun"

# Extract-and-run: CI runners have no FUSE to mount appimagetool itself.
ARCH=${ARCH:-$(uname -m)} "$tool" --appimage-extract-and-run --no-appstream \
  --runtime-file "$runtime" "$app" "$out"
