#!/usr/bin/env bash
# Build a signed Debian/Ubuntu APT repository from release .deb files.
#
# Usage:
#   ./scripts/build-apt-repo.sh <artifacts-dir> <repo-dir>
#
# Environment:
#   APT_GPG_KEY   GPG key id used to sign InRelease and Release.gpg
#   SUITE         repository suite (default: stable)
#   COMPONENT     repository component (default: main)
#
# The generated tree can be published from GitHub Pages, an object store or
# any static web host. Without APT_GPG_KEY the repository is unsigned and is
# only suitable for local testing.
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "usage: $0 <artifacts-dir> <repo-dir>" >&2
  exit 2
fi

artifacts="$(cd "$1" && pwd)"
repo="$2"
suite="${SUITE:-stable}"
component="${COMPONENT:-main}"
origin="Tavryne"
label="Tavryne Code"
architectures="amd64 arm64"

mkdir -p "$repo/pool/$component/t/tavryne-code"
cp "$artifacts"/*.deb "$repo/pool/$component/t/tavryne-code/"

cd "$repo"
for arch in $architectures; do
  directory="dists/$suite/$component/binary-$arch"
  mkdir -p "$directory"
  dpkg-scanpackages --arch "$arch" --multiversion pool /dev/null \
    > "$directory/Packages"
  gzip -9 -n -c "$directory/Packages" > "$directory/Packages.gz"
done

release="dists/$suite/Release"
{
  echo "Origin: $origin"
  echo "Label: $label"
  echo "Suite: $suite"
  echo "Codename: $suite"
  echo "Architectures: $architectures"
  echo "Components: $component"
  echo "Description: $label APT repository"
  echo "Date: $(date -Ru)"

  echo "MD5Sum:"
  find "dists/$suite" -type f -name 'Packages*' | sort | while read -r file; do
    printf " %s %16s %s\n" "$(md5sum "$file" | cut -d' ' -f1)" \
      "$(stat -c%s "$file")" "${file#dists/$suite/}"
  done

  echo "SHA256:"
  find "dists/$suite" -type f -name 'Packages*' | sort | while read -r file; do
    printf " %s %16s %s\n" "$(sha256sum "$file" | cut -d' ' -f1)" \
      "$(stat -c%s "$file")" "${file#dists/$suite/}"
  done
} > "$release"

if [[ -n "${APT_GPG_KEY:-}" ]]; then
  gpg --batch --yes --local-user "$APT_GPG_KEY" --clearsign \
    -o "dists/$suite/InRelease" "$release"
  gpg --batch --yes --local-user "$APT_GPG_KEY" --armor --detach-sign \
    -o "dists/$suite/Release.gpg" "$release"
  gpg --batch --yes --export "$APT_GPG_KEY" > tavryne.gpg
  echo "==> signed repository with $APT_GPG_KEY"
else
  echo "warning: APT_GPG_KEY is unset; the repository is unsigned" >&2
fi

echo "==> wrote $repo"
