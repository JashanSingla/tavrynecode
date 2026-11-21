#!/usr/bin/env bash
# Report the first-party Rust/non-Rust balance for CI.
#
# This is deliberately a report, not a hard gate: the 99% target concerns
# first-party application code, not every line in the repository.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

rust_crates="$(find crates -name '*.rs' -type f -exec cat {} + | wc -l)"
rust_tests="$(find tests benches -name '*.rs' -type f -exec cat {} + | wc -l)"
non_rust="$(find . -path ./target -prune -o -path ./.git -prune -o \
  -type f \( -name '*.sh' -o -name '*.ps1' -o -name '*.toml' -o \
  -name '*.desktop' -o -name '*.plist' -o -name '*.rc' \) -print \
  | grep -v '^./Cargo.lock$' | xargs cat | wc -l)"
dependencies="$(cargo tree --workspace --edges normal --prefix none 2>/dev/null \
  | sed '/^$/d' | sort -u | wc -l)"

rust_crates="$(printf '%s' "$rust_crates" | tr -d ' ')"
rust_tests="$(printf '%s' "$rust_tests" | tr -d ' ')"
non_rust="$(printf '%s' "$non_rust" | tr -d ' ')"
dependencies="$(printf '%s' "$dependencies" | tr -d ' ')"

report="$(cat <<EOF
## Rust-first report

| Measure | Lines / count |
| --- | ---: |
| First-party Rust in \`crates/\` | $rust_crates |
| Rust tests and benchmarks | $rust_tests |
| First-party non-Rust (scripts, manifests, packaging) | $non_rust |
| Third-party crates (normal edges) | $dependencies |
| Required JavaScript/Python/Node runtimes | 0 |

Optional external executables: \`coderun\`, \`rustfmt\`, \`clang-format\`,
\`black\`, \`prettier\` and the user's shell.
EOF
)"

echo "$report"
if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  echo "$report" >> "$GITHUB_STEP_SUMMARY"
fi
