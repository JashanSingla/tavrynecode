#!/usr/bin/env bash
# Install or update CodeRun from the latest GitHub release.
#
# This script is bundled with Tavryne Code. It downloads only the prebuilt
# archive for the current OS and CPU architecture, verifies it against the
# release's SHA256SUMS asset, and installs it atomically. It never clones the
# CodeRun repository or runs a downloaded installation script.
#
# Usage:
#   install-coderun.sh [options]
#
# Options:
#   --mode user|system   Install for the current user (default) or system-wide.
#   --bin-dir DIR        Directory for the coderun command.
#   --lib-dir DIR        Directory for the managed runner.
#   --no-path            Do not edit shell startup files.
#   --quiet              Suppress human-readable progress output.
#   --print-asset        Print "os arch asset" and exit.
#   --print-dirs         Print "lib_dir bin_dir" and exit.
#   -h, --help           Show this help.
#
# Environment:
#   CODERUN_REPO         GitHub repository (default: pjprogrammers/coderun).
#   CODERUN_MIN_VERSION  Oldest compatible release (default: 2.4.1).
#
# The script writes a small pointer file so Tavryne Code can find the managed
# runner even when the user's PATH has not been reloaded yet.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"

CODERUN_REPO="${CODERUN_REPO:-pjprogrammers/coderun}"
CODERUN_MIN_VERSION="${CODERUN_MIN_VERSION:-2.4.1}"
CODERUN_DOWNLOAD_TIMEOUT="${CODERUN_DOWNLOAD_TIMEOUT:-180}"

if [[ -f "$SCRIPT_DIR/release.env" ]]; then
    # shellcheck disable=SC1091
    . "$SCRIPT_DIR/release.env"
fi

MODE="user"
BIN_DIR=""
LIB_DIR=""
EDIT_PATH=1
QUIET=0
ACTION="install"

say() {
    if [[ "$QUIET" -eq 0 ]]; then
        printf '%s\n' "$*"
    fi
}

warn() {
    printf 'warning: %s\n' "$*" >&2
}

fail() {
    printf 'error: %s\n' "$*" >&2
    exit 1
}

usage() {
    sed -n '2,34p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --mode)
            [[ $# -ge 2 ]] || fail "--mode requires user or system"
            MODE="$2"
            shift 2
            ;;
        --bin-dir)
            [[ $# -ge 2 ]] || fail "--bin-dir requires a directory"
            BIN_DIR="$2"
            shift 2
            ;;
        --lib-dir)
            [[ $# -ge 2 ]] || fail "--lib-dir requires a directory"
            LIB_DIR="$2"
            shift 2
            ;;
        --no-path)
            EDIT_PATH=0
            shift
            ;;
        --quiet)
            QUIET=1
            shift
            ;;
        --print-asset)
            ACTION="print-asset"
            shift
            ;;
        --print-dirs)
            ACTION="print-dirs"
            shift
            ;;
        -h | --help)
            usage
            exit 0
            ;;
        *)
            fail "unknown option: $1"
            ;;
    esac
done

case "$MODE" in
    user | system) ;;
    *) fail "--mode must be user or system" ;;
esac

detect_platform() {
    local system machine
    system="$(uname -s)"
    machine="$(uname -m)"

    case "$system" in
        Linux) CODERUN_OS="linux" ;;
        Darwin) CODERUN_OS="macos" ;;
        *) fail "unsupported operating system: $system" ;;
    esac

    case "$machine" in
        x86_64 | amd64) CODERUN_ARCH="x64" ;;
        arm64 | aarch64) CODERUN_ARCH="arm64" ;;
        *) fail "unsupported CPU architecture: $machine" ;;
    esac

    CODERUN_ASSET="coderun-$CODERUN_OS-$CODERUN_ARCH.tar.gz"
}

default_directories() {
    local data_home="${XDG_DATA_HOME:-$HOME/.local/share}"

    if [[ "$MODE" == "system" ]]; then
        LIB_DIR="${LIB_DIR:-/usr/lib/tavryne-code}"
        BIN_DIR="${BIN_DIR:-/usr/bin}"
        POINTER="${POINTER:-/usr/lib/tavryne-code/coderun.path}"
        return
    fi

    case "$CODERUN_OS" in
        macos)
            LIB_DIR="${LIB_DIR:-$HOME/Library/Application Support/TavryneCode/tools}"
            POINTER="${POINTER:-$HOME/Library/Application Support/TavryneCode/coderun.path}"
            ;;
        *)
            LIB_DIR="${LIB_DIR:-$data_home/tavryne-code}"
            POINTER="${POINTER:-$data_home/tavryne-code/coderun.path}"
            ;;
    esac
    BIN_DIR="${BIN_DIR:-${XDG_BIN_HOME:-$HOME/.local/bin}}"
}

detect_platform
default_directories

if [[ "$ACTION" == "print-asset" ]]; then
    printf '%s %s %s\n' "$CODERUN_OS" "$CODERUN_ARCH" "$CODERUN_ASSET"
    exit 0
fi

if [[ "$ACTION" == "print-dirs" ]]; then
    printf '%s %s\n' "$LIB_DIR" "$BIN_DIR"
    exit 0
fi

TARGET="$LIB_DIR/coderun"
LINK="$BIN_DIR/coderun"

download() {
    local url="$1"
    local destination="$2"

    if command -v curl >/dev/null 2>&1; then
        curl -fL --silent --show-error \
            --retry 3 --connect-timeout 10 --max-time "$CODERUN_DOWNLOAD_TIMEOUT" \
            -o "$destination" "$url"
    elif command -v wget >/dev/null 2>&1; then
        wget -q --tries=3 --timeout=30 -O "$destination" "$url"
    else
        fail "curl or wget is required to download CodeRun"
    fi
}

hash_file() {
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "$1" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "$1" | awk '{print $1}'
    else
        fail "sha256sum or shasum is required to verify CodeRun"
    fi
}

version_ge() {
    local have="$1"
    local want="$2"
    awk -v have="$have" -v want="$want" 'BEGIN {
        split(have, h, ".")
        split(want, w, ".")
        for (i = 1; i <= 3; i++) {
            if ((h[i] + 0) > (w[i] + 0)) exit 0
            if ((h[i] + 0) < (w[i] + 0)) exit 1
        }
        exit 0
    }'
}

write_pointer() {
    mkdir -p "$(dirname "$POINTER")"
    printf '%s\n' "$TARGET" > "$POINTER.tmp.$$"
    mv -f "$POINTER.tmp.$$" "$POINTER"
}

register_path() {
    local rc=""
    local shell_name
    shell_name="$(basename "${SHELL:-}")"

    case "$CODERUN_OS" in
        macos)
            if [[ "$shell_name" == "zsh" || -f "$HOME/.zshrc" ]]; then
                rc="$HOME/.zshrc"
            else
                rc="$HOME/.profile"
            fi
            ;;
        *)
            if [[ "$shell_name" == "zsh" ]]; then
                rc="$HOME/.zshrc"
            elif [[ "$shell_name" == "bash" ]]; then
                rc="$HOME/.bashrc"
            else
                rc="$HOME/.profile"
            fi
            ;;
    esac

    if [[ -z "$rc" ]]; then
        return
    fi

    local marker="# Tavryne Code: CodeRun"
    if grep -qF "$marker" "$rc" 2>/dev/null; then
        return
    fi

    {
        printf '\n%s\n' "$marker"
        printf 'case ":$PATH:" in *":%s:"*) ;; *) export PATH="%s:$PATH" ;; esac\n' \
            "$BIN_DIR" "$BIN_DIR"
    } >> "$rc"
    say "Added $BIN_DIR to PATH in $rc"
}

TEMP_DIR="${TMPDIR:-/tmp}/coderun-install.$$"
cleanup() {
    rm -rf "$TEMP_DIR"
}
trap cleanup EXIT

mkdir -p "$TEMP_DIR"
BASE_URL="https://github.com/$CODERUN_REPO/releases/latest/download"

say "Installing CodeRun for $CODERUN_OS-$CODERUN_ARCH..."
say "Downloading $BASE_URL/$CODERUN_ASSET"

download "$BASE_URL/$CODERUN_ASSET" "$TEMP_DIR/$CODERUN_ASSET"
download "$BASE_URL/SHA256SUMS" "$TEMP_DIR/SHA256SUMS"

expected="$(awk -v name="$CODERUN_ASSET" '$2 == name { print $1; exit }' \
    "$TEMP_DIR/SHA256SUMS")"
[[ -n "$expected" ]] || fail "SHA256SUMS does not list $CODERUN_ASSET"
actual="$(hash_file "$TEMP_DIR/$CODERUN_ASSET")"
[[ "$actual" == "$expected" ]] || fail "checksum mismatch for $CODERUN_ASSET"

mkdir -p "$TEMP_DIR/extract"
tar -xzf "$TEMP_DIR/$CODERUN_ASSET" -C "$TEMP_DIR/extract"
[[ -f "$TEMP_DIR/extract/coderun" ]] || fail "archive does not contain coderun"

version_output="$("$TEMP_DIR/extract/coderun" --version 2>/dev/null | head -n 1)"
version="${version_output#coderun }"
[[ -n "$version" && "$version" != "$version_output" ]] \
    || fail "downloaded runner did not report a version"
version_ge "$version" "$CODERUN_MIN_VERSION" \
    || fail "CodeRun $version is older than the required $CODERUN_MIN_VERSION"

mkdir -p "$LIB_DIR" "$BIN_DIR"
new_target="$TARGET.new.$$"
install -m755 "$TEMP_DIR/extract/coderun" "$new_target"
mv -f "$new_target" "$TARGET"
write_pointer
say "Installed CodeRun $version to $TARGET"

link_skipped=0
if [[ -L "$LINK" ]]; then
    resolved="$(readlink "$LINK")"
    case "$resolved" in
        "$TARGET" | *"/tavryne-code/"* | *"/TavryneCode/"*)
            ln -sfn "$TARGET" "$LINK"
            ;;
        *)
            warn "leaving existing CodeRun symlink at $LINK untouched"
            link_skipped=1
            ;;
    esac
elif [[ -e "$LINK" ]]; then
    if ! cmp -s "$LINK" "$TARGET"; then
        warn "an independent CodeRun already exists at $LINK; leaving it untouched"
        link_skipped=1
    fi
else
    ln -s "$TARGET" "$LINK"
fi

if [[ "$link_skipped" -eq 0 ]]; then
    say "Linked $LINK -> $TARGET"
else
    say "The managed runner is available at $TARGET"
    say "Tavryne Code will use the existing coderun found on PATH"
fi

if [[ "$MODE" == "user" && "$EDIT_PATH" -eq 1 ]]; then
    case ":$PATH:" in
        *":$BIN_DIR:"*) ;;
        *) register_path ;;
    esac
fi

printf 'CODERUN_VERSION=%s\n' "$version"
printf 'CODERUN_PATH=%s\n' "$TARGET"
printf 'CODERUN_LINK=%s\n' "$LINK"
printf 'CODERUN_LINK_SKIPPED=%s\n' "$link_skipped"

say "Run 'coderun --check' to see which language toolchains are available."
