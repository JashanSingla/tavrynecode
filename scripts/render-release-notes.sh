#!/usr/bin/env bash
# Render the GitHub release body for a Tavryne Code release.
#
# Usage:
#   ./scripts/render-release-notes.sh <version> <artifacts-dir> <output-file>
#
# Environment:
#   WINDOWS_SIGNED=1     Authenticode signing was applied to the installer
#   MACOS_SIGNED=1       Developer ID signing was applied to the app bundle
#   MACOS_NOTARIZED=1    Apple notarization and stapling succeeded
#   RELEASE_DATE=...     Override the release date (default: today, UTC)
set -euo pipefail

if [[ $# -ne 3 ]]; then
  echo "usage: $0 <version> <artifacts-dir> <output-file>" >&2
  exit 2
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

version="$1"
artifacts="$(cd "$2" && pwd)"
output="$3"
date="${RELEASE_DATE:-$(date -u +%Y-%m-%d)}"

repo="https://github.com/pjprogrammers/tavrynecode"
download_url="$repo/releases/download/v$version"
checksums="$artifacts/SHA256SUMS.txt"

windows_signed="${WINDOWS_SIGNED:-0}"
macos_signed="${MACOS_SIGNED:-0}"
macos_notarized="${MACOS_NOTARIZED:-0}"

win_setup="TavryneCode-Setup-$version-x64.exe"
win_zip="TavryneCode-$version-Windows-x64.zip"
mac_dmg="TavryneCode-$version-universal.dmg"
mac_zip="TavryneCode-$version-universal.zip"
deb="tavryne-code_${version}_amd64.deb"
appimage="TavryneCode-$version-Linux-x64.AppImage"
tarball="TavryneCode-$version-Linux-x64.tar.gz"

for file in "$win_setup" "$win_zip" "$mac_dmg" "$mac_zip" "$deb" "$appimage" "$tarball"; do
  if [[ ! -f "$artifacts/$file" ]]; then
    echo "error: missing release artifact: $file" >&2
    exit 1
  fi
done

if [[ ! -f "$checksums" ]]; then
  echo "error: missing $checksums" >&2
  exit 1
fi

if [[ ! -f "$artifacts/SHA256SUMS.txt.asc" ]]; then
  echo "error: missing SHA256SUMS.txt.asc" >&2
  exit 1
fi

format_size() {
  local bytes="$1"
  awk -v bytes="$bytes" 'BEGIN {
    split("B KB MB GB", units, " ");
    unit = 1;
    while (bytes >= 1024 && unit < 4) {
      bytes /= 1024;
      unit++;
    }
    if (unit == 1) {
      printf "%d %s", bytes, units[unit];
    } else {
      printf "%.1f %s", bytes, units[unit];
    }
  }'
}

row() {
  local platform="$1"
  local file="$2"
  local note="$3"
  local size
  size="$(format_size "$(stat -c '%s' "$artifacts/$file")")"
  printf '| %s | [`%s`](%s/%s) | %s | %s |\n' \
    "$platform" "$file" "$download_url" "$file" "$size" "$note"
}

changelog_excerpt() {
  local file="$root/CHANGELOG.md"
  if [[ ! -f "$file" ]]; then
    return
  fi
  awk -v heading="## [$version]" '
    index($0, heading) == 1 { found = 1; next }
    found && /^## \[/ { exit }
    found { print }
  ' "$file" | awk 'NF { started = 1 } started { print }' | sed -e :a -e '/^\n*$/{$d;N;ba' -e '}'
}

excerpt="$(changelog_excerpt)"
if [[ -z "$excerpt" ]]; then
  excerpt="See [CHANGELOG.md]($repo/blob/main/CHANGELOG.md) for the full list of changes."
fi

if [[ "$windows_signed" == "1" ]]; then
  windows_status="Signed with Authenticode and timestamped."
else
  windows_status="Not code-signed. Windows SmartScreen may show an unknown publisher."
fi

if [[ "$macos_signed" == "1" && "$macos_notarized" == "1" ]]; then
  macos_status="Signed with a Developer ID and notarized by Apple."
elif [[ "$macos_signed" == "1" ]]; then
  macos_status="Signed with a Developer ID; notarization was not configured for this release."
else
  macos_status="Not code-signed or notarized. Gatekeeper may require Open Anyway."
fi

gpg_status="The checksum file is signed with the Tavryne release GPG key."
gpg_verify="gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt"

{
  cat <<EOF
# Tavryne Code $version

Released $date. Tavryne Code is a lightweight, native, Rust-first code editor
for Windows, macOS and Linux. There is no Electron, Chromium, Node.js or Python
runtime.

## Download

### Primary installers

| Platform | Download | Size | Notes |
| --- | --- | --- | --- |
EOF

  row "Windows 10/11 (x64)" "$win_setup" "Recommended installer"
  row "macOS 11+ (Intel and Apple Silicon)" "$mac_dmg" "Universal disk image"
  row "Debian 12 / Ubuntu 22.04+ (x64)" "$deb" "Recommended package"

  cat <<'EOF'

### Secondary downloads

| Platform | Download | Size | Notes |
| --- | --- | --- | --- |
EOF

  row "Windows 10/11 (x64)" "$win_zip" "Portable archive"
  row "macOS 11+" "$mac_zip" "Universal application ZIP"
  row "Linux x64" "$appimage" "Portable AppImage"
  row "Linux x64" "$tarball" "Portable tarball"

  cat <<EOF

## Install

### Windows

1. Download \`$win_setup\`.
2. Run the installer and choose the current-user install (default) or an
   all-users install.
3. Optionally enable the desktop shortcut, the \`tavrynecode\` command-line
   launcher and the "Open with" entries for source files. The command-line
   launcher is enabled by default and adds itself to PATH.
4. Launch Tavryne Code from the Start menu.

The installer registers an uninstaller and leaves your settings in \`%APPDATA%\`
when you uninstall. On first launch Tavryne Code installs the latest verified
CodeRun release into \`<install>\\bin\` and adds both commands to PATH. Open a
new terminal after installation to use:

\`\`\`powershell
tavrynecode .
coderun main.cpp
\`\`\`

### macOS

1. Download \`$mac_dmg\`.
2. Open the disk image.
3. Drag **Tavryne Code** into **Applications**.
4. Launch it from Launchpad or Spotlight.
5. Optional: double-click **Install Command Line Tool.command** to install
   \`/usr/local/bin/tavrynecode\`.

The universal application contains both \`aarch64-apple-darwin\` and
\`x86_64-apple-darwin\` binaries. The command-line installer can also be run
later from
\`/Applications/Tavryne Code.app/Contents/Resources/install-cli.command\`. If
\`/usr/local/bin\` is not on your PATH, add it to your shell profile. First
launch installs the latest verified CodeRun release and registers \`coderun\`
in \`~/.local/bin\`.

### Debian and Ubuntu

\`\`\`bash
sudo apt install ./$deb
tavrynecode .
\`\`\`

The package installs \`/usr/bin/tavryne\` and the \`/usr/bin/tavrynecode\`
launcher, plus the desktop entry, AppStream metadata, icons, themes and assets.
\`postinst\` downloads the latest verified CodeRun release to
\`/usr/lib/tavryne-code\` and registers \`/usr/bin/coderun\`; a network failure
does not fail the package installation. Remove it with
\`sudo apt remove tavryne-code\`.

The AppImage and tarball are portable Linux builds. For the AppImage:

\`\`\`bash
chmod +x $appimage
./$appimage .
\`\`\`

The tarball extracts into \`TavryneCode-$version-Linux-x64/\`; run
\`./tavryne\` or \`./tavrynecode\` from that folder. Both portable builds include
themes, assets and the CodeRun installer.

Linux releases publish five files: \`$deb\`,
\`$appimage\`, \`$tarball\`, \`SHA256SUMS.txt\` and \`SHA256SUMS.txt.asc\`.
The checksum file covers every platform asset in this release, and the
detached signature proves it was signed by the Tavryne release key.

## CodeRun

Tavryne Code installs the latest published CodeRun release on first use. The
bundled installer selects the archive for your OS and CPU, verifies its
SHA-256 checksum against the release's \`SHA256SUMS\`, and never clones the
repository or runs a remote installation script.

- **▶ Run** in the breadcrumb bar saves the active file and runs
  \`coderun "<absolute path>"\` in the bottom terminal.
- **Run → Install or Update CodeRun…** retries a failed download or updates to
  the latest release.
- **Run → Stop** and \`Shift+F5\` terminate the run.
- \`Ctrl+J\` toggles the bottom terminal panel.

An independent \`coderun\` earlier on PATH is preferred and never overwritten.
Offline first launches fail gracefully and can be retried without affecting
editing, search, formatting or the terminal. See
[\`docs/coderun.md\`]($repo/blob/main/docs/coderun.md).

## Command line

The Windows installer, macOS disk image, Debian package, AppImage and tarball
can provide a dedicated \`tavrynecode\` launcher that forwards its arguments to
the editor. The launcher is optional in the Windows and macOS installers and
enabled by default on Windows.

| Command | Action |
| --- | --- |
| \`tavrynecode\` | Launch the editor |
| \`tavrynecode .\` | Open the current directory |
| \`tavrynecode file.cpp\` | Open a specific file |
| \`tavrynecode folder/\` | Open a specific folder |
| \`tavrynecode --new-window\` | Open a new window |
| \`tavrynecode --version\` | Show the installed version |
| \`tavrynecode --help\` | Show command-line help |
| \`coderun file.cpp\` | Run a file with the installed CodeRun |

\`--new-window\` is accepted for compatibility; each invocation already starts
a new process.

## Verify your download

Every release publishes \`SHA256SUMS.txt\` and its detached signature,
\`SHA256SUMS.txt.asc\`. Import the public key from
[\`packaging/linux/tavryne-release-key.asc\`]($repo/blob/main/packaging/linux/tavryne-release-key.asc),
then verify:

\`\`\`bash
gpg --import tavryne-release-key.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
\`\`\`

On macOS use \`shasum -a 256 -c SHA256SUMS.txt --ignore-missing\`.


On Windows PowerShell:

\`\`\`powershell
Get-FileHash .\\$win_setup -Algorithm SHA256
\`\`\`

EOF

  if [[ -n "$gpg_verify" ]]; then
    cat <<EOF
The checksum file is signed with the release GPG key:

\`\`\`bash
$gpg_verify
\`\`\`

EOF
  fi

  cat <<EOF
## Signing

- **Windows:** $windows_status
- **macOS:** $macos_status
- **Checksums:** $gpg_status

EOF

  if [[ "$windows_signed" != "1" || "$macos_signed" != "1" ]]; then
    cat <<'EOF'
> [!WARNING]
> This release was built without all platform signing credentials. Windows
> SmartScreen or macOS Gatekeeper may warn about an unknown publisher. Verify
> the SHA-256 checksum before running an unsigned build, and do not disable
> Gatekeeper globally.

EOF
  fi

  cat <<EOF
## Supported platforms

- Windows 10 and Windows 11, x64.
- macOS 11 or later, universal (Intel and Apple Silicon).
- Debian 12, Ubuntu 22.04 or later, and compatible distributions, x64.

ARM64 Windows and Linux packages are not published for $version. Build from
source if you need them, and treat them as untested until a release ships them.

EOF

  printf '## Changes\n\n%s\n\n' "$excerpt"

  cat <<EOF
## Known issues

- Windows and macOS builds are unsigned when the release signing credentials
  are not configured. See the signing section above.
- On macOS, the command-line launcher is installed by the optional
  **Install Command Line Tool.command** script because a disk image cannot
  install files outside the application bundle automatically.
- On Windows, open a new terminal after installation so the updated PATH is
  visible.
- The optional \`wgpu\` renderer is not the default and must be benchmarked per
  platform.
- Word wrap is line-based and approximate for very long logical lines.
- There is no debugger, language server, extension marketplace or cloud
  collaboration in this release.

## Package managers

WinGet, Homebrew Cask, the APT repository, RPM and Flatpak are planned for
future releases. Until those channels are published, use the installers above.

## Documentation

- [Installation guide]($repo/blob/main/INSTALL.md)
- [Changelog]($repo/blob/main/CHANGELOG.md)
- [All releases]($repo/releases)
EOF

  if [[ -f "$checksums" ]]; then
    cat <<'EOF'

<details>
<summary>SHA-256 checksums</summary>

```text
EOF
    cat "$checksums"
    cat <<'EOF'
```

</details>
EOF
  fi
} > "$output"

echo "==> wrote $output"
