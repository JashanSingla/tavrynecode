#!/usr/bin/env bash
# Render the Homebrew cask for a release.
#
# Usage: ./scripts/generate-homebrew-cask.sh <version> <dmg-sha256>
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

if [[ $# -ne 2 ]]; then
  echo "usage: $0 <version> <dmg-sha256>" >&2
  exit 2
fi

version="$1"
sha256="$2"
out="packaging/homebrew/Casks/tavryne-code.rb"

sed -e "s/__VERSION__/$version/g" -e "s/__SHA256__/$sha256/g" \
  packaging/homebrew/Casks/tavryne-code.rb.in > "$out"

echo "==> wrote $out"
