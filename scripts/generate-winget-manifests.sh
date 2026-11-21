#!/usr/bin/env bash
# Render the WinGet manifests for a release.
#
# Usage: ./scripts/generate-winget-manifests.sh <version> <installer-sha256>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [[ $# -ne 2 ]]; then
  echo "usage: $0 <version> <installer-sha256>" >&2
  exit 2
fi

version="$1"
sha256="$2"
out="packaging/winget/manifests/t/Tavryne/TavryneCode/$version"
mkdir -p "$out"

for template in packaging/winget/templates/*.yaml.in; do
  name="$(basename "$template" .in)"
  sed -e "s/__VERSION__/$version/g" -e "s/__SHA256__/$sha256/g" \
    "$template" > "$out/$name"
done

echo "==> wrote $out"
