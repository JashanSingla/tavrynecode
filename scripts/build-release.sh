#!/usr/bin/env bash
# Build an optimised Tavryne Code binary.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

features="${TAVRYNE_FEATURES:-}"
args=(build --release)
if [[ -n "$features" ]]; then
  args+=(--features "$features")
fi

echo "==> cargo ${args[*]}"
cargo "${args[@]}"

binary="target/release/tavryne"
if [[ ! -x "$binary" ]]; then
  echo "error: expected $binary" >&2
  exit 1
fi
echo "==> built $binary"
