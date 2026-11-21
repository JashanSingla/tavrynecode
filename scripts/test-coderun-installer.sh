#!/usr/bin/env bash
# Exercise the bundled CodeRun installer without network access.
#
# A fake curl serves archives from a temporary fixture directory, so the test
# covers asset selection, checksum verification, atomic installation, pointer
# files, PATH registration and independent-install protection.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
INSTALLER="$ROOT/packaging/coderun/install-coderun.sh"
WORK="$(mktemp -d "${TMPDIR:-/tmp}/coderun-installer-test.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

fail() {
    printf 'FAIL: %s\n' "$*" >&2
    exit 1
}

assert_file() {
    [[ -f "$1" ]] || fail "expected file: $1"
}

assert_link() {
    [[ -L "$1" ]] || fail "expected symlink: $1"
    [[ "$(readlink "$1")" == "$2" ]] || fail "symlink $1 does not point to $2"
}

read -r OS ARCH ASSET <<< "$("$INSTALLER" --print-asset)"

FIXTURES="$WORK/fixtures"
FAKEBIN="$WORK/bin"
mkdir -p "$FIXTURES" "$FAKEBIN"

# Build a fake runner that satisfies --version and the minimum version.
mkdir -p "$WORK/build"
cat > "$WORK/build/coderun" <<'EOF'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
    echo "coderun 2.4.1"
    exit 0
fi
echo "fake coderun $*"
EOF
chmod 755 "$WORK/build/coderun"
tar -czf "$FIXTURES/$ASSET" -C "$WORK/build" coderun
(
    cd "$FIXTURES"
    sha256sum "$ASSET" > SHA256SUMS
)

cat > "$FAKEBIN/curl" <<'EOF'
#!/usr/bin/env bash
set -euo pipefail
out=""
url=""
while [[ $# -gt 0 ]]; do
    case "$1" in
        -o)
            out="$2"
            shift 2
            ;;
        --retry | --connect-timeout | --max-time)
            shift 2
            ;;
        -fL | --silent | --show-error)
            shift
            ;;
        -*)
            shift
            ;;
        *)
            url="$1"
            shift
            ;;
    esac
done
cp "$FIXTURES/$(basename "$url")" "$out"
EOF
chmod 755 "$FAKEBIN/curl"

run_installer() {
    local home="$1"
    shift
    HOME="$home" \
        SHELL="/bin/bash" \
        PATH="$FAKEBIN:$PATH" \
        FIXTURES="$FIXTURES" \
        XDG_DATA_HOME="$home/.local/share" \
        XDG_BIN_HOME="$home/.local/bin" \
        "$INSTALLER" --mode user "$@"
}

echo "==> first install"
HOME1="$WORK/home-one"
mkdir -p "$HOME1"
run_installer "$HOME1" > "$WORK/first.log" 2>&1 \
    || { cat "$WORK/first.log"; fail "first install failed"; }

MANAGED="$HOME1/.local/share/tavryne-code/coderun"
LINK="$HOME1/.local/bin/coderun"
assert_file "$MANAGED"
[[ -x "$MANAGED" ]] || fail "managed runner is not executable"
assert_link "$LINK" "$MANAGED"
assert_file "$HOME1/.local/share/tavryne-code/coderun.path"
[[ "$(cat "$HOME1/.local/share/tavryne-code/coderun.path")" == "$MANAGED" ]] \
    || fail "pointer file has the wrong path"
grep -qF "# Tavryne Code: CodeRun" "$HOME1/.bashrc" \
    || fail "PATH block was not added to .bashrc"
"$MANAGED" --version | grep -q 'coderun 2.4.1' \
    || fail "managed runner does not run"
echo "    ok"

echo "==> second install replaces the managed runner"
run_installer "$HOME1" > "$WORK/second.log" 2>&1 \
    || { cat "$WORK/second.log"; fail "second install failed"; }
assert_link "$LINK" "$MANAGED"
grep -q 'CODERUN_VERSION=2.4.1' "$WORK/second.log" \
    || fail "second install did not report a version"
echo "    ok"

echo "==> independent coderun is never overwritten"
HOME2="$WORK/home-two"
mkdir -p "$HOME2/.local/bin"
printf '#!/bin/sh\necho independent\n' > "$HOME2/.local/bin/coderun"
chmod 755 "$HOME2/.local/bin/coderun"
run_installer "$HOME2" > "$WORK/independent.log" 2>&1 \
    || { cat "$WORK/independent.log"; fail "install with independent copy failed"; }
grep -q 'independent' "$HOME2/.local/bin/coderun" \
    || fail "independent coderun was overwritten"
assert_file "$HOME2/.local/share/tavryne-code/coderun"
grep -q 'CODERUN_LINK_SKIPPED=1' "$WORK/independent.log" \
    || fail "installer did not report the skipped link"
echo "    ok"

echo "==> checksum mismatch leaves no installation"
HOME3="$WORK/home-three"
mkdir -p "$HOME3"
printf 'corrupt' >> "$FIXTURES/$ASSET"
if run_installer "$HOME3" > "$WORK/checksum.log" 2>&1; then
    cat "$WORK/checksum.log"
    fail "installer accepted a corrupt archive"
fi
grep -qi 'checksum' "$WORK/checksum.log" \
    || fail "checksum failure was not reported"
[[ ! -e "$HOME3/.local/share/tavryne-code/coderun" ]] \
    || fail "corrupt archive left a managed runner behind"
echo "    ok"

echo "All CodeRun installer tests passed."
