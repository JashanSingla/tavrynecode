# Installing Tavryne Code

Tavryne Code 1.3.1 is distributed as a native installer on Windows and macOS
and as a Debian package plus portable AppImage and tarball on Linux. Portable
archives are available for every platform. Linux releases publish five files:
`tavryne-code_1.3.1_amd64.deb`, `TavryneCode-1.3.1-Linux-x64.AppImage`,
`TavryneCode-1.3.1-Linux-x64.tar.gz`, `SHA256SUMS.txt` and
`SHA256SUMS.txt.asc`.

Download everything from the
[latest GitHub release](https://github.com/pjprogrammers/tavrynecode/releases/latest).
GitHub Releases is the source of truth for binaries, checksums and release
notes.

| Platform | Primary download | Secondary |
| --- | --- | --- |
| Windows 10/11 x64 | `TavryneCode-Setup-1.3.1-x64.exe` | `TavryneCode-1.3.1-Windows-x64.zip` |
| macOS 11+ (Intel and Apple Silicon) | `TavryneCode-1.3.1-universal.dmg` | `TavryneCode-1.3.1-universal.zip` |
| Debian 12 / Ubuntu 22.04+ x64 | `tavryne-code_1.3.1_amd64.deb` | `TavryneCode-1.3.1-Linux-x64.AppImage`, `TavryneCode-1.3.1-Linux-x64.tar.gz` |
| All platforms | `SHA256SUMS.txt` | `SHA256SUMS.txt.asc` |

ARM64 Linux and Windows builds are not published for 1.3.1. Build from source
if you need them, and treat them as untested until a release ships them.

## Windows

1. Download `TavryneCode-Setup-1.3.1-x64.exe`.
2. Run the installer.
3. Choose the current-user install (default) or an all-users install.
4. Optionally enable the desktop shortcut, the `tavrynecode` command-line
   launcher (enabled by default) and the "Open with" menu entries for source
   files.
5. Launch Tavryne Code from the Start menu or the final installer page.

The installer writes an uninstaller and preserves your settings in
`%APPDATA%` when you uninstall. It does not change file associations without
your consent.

**CodeRun:** on first launch Tavryne Code downloads the latest verified CodeRun
release into `<install>\bin` and registers `coderun` on PATH. Use **Run →
Install or Update CodeRun…** to retry or update. An independent `coderun`
earlier on PATH is left untouched.

**SmartScreen:** builds are not code-signed until the release signing
credentials are configured. Windows may show "Unknown publisher". Verify the
SHA-256 checksum before choosing **More info → Run anyway**.

**`tavrynecode` command:** the installer's command-line task is enabled by
default. It installs `tavrynecode.cmd` in the application's `bin` folder and
adds that folder to PATH. Open a new terminal after installation, then run:

```powershell
tavrynecode .
tavrynecode src\main.rs
```

Uncheck the task to skip the launcher and the PATH change.

**Portable:** download `TavryneCode-1.3.1-Windows-x64.zip`, extract it and run
`tavryne.exe`. The archive also contains `tavrynecode.cmd`. The included
`portable` folder keeps settings, sessions, themes and logs beside the
executable.

## macOS

1. Download `TavryneCode-1.3.1-universal.dmg`.
2. Open the DMG.
3. Drag **Tavryne Code** into **Applications**.
4. Optional: double-click **Install Command Line Tool.command**.
5. Launch it from Launchpad or Spotlight.

The universal DMG contains both `aarch64-apple-darwin` and
`x86_64-apple-darwin` binaries and runs on macOS 11 or later. A universal ZIP
is available as an alternative.

**`tavrynecode` command:** after dragging the app into Applications,
double-click **Install Command Line Tool.command** in the disk image. It
installs `/usr/local/bin/tavrynecode`, which forwards arguments to
`Tavryne Code.app/Contents/MacOS/tavryne`. The same script is available later
at `/Applications/Tavryne Code.app/Contents/Resources/install-cli.command`.
`/usr/local/bin` is normally on the default macOS PATH; if it is not, add it to
`~/.zshrc`:

```bash
export PATH="/usr/local/bin:$PATH"
```

**CodeRun:** the command-line installer and the editor's first launch install
the latest verified CodeRun release in user mode and register `coderun` in
`~/.local/bin`. Retry or update from **Run → Install or Update CodeRun…**.

**Gatekeeper:** builds are signed with a Developer ID and notarized only when
the release signing credentials are configured. If macOS reports an
unidentified developer, verify the checksum and use **System Settings →
Privacy & Security → Open Anyway** for that copy. Do not disable Gatekeeper
globally.

## Debian and Ubuntu

Install the package with `apt` so runtime dependencies are resolved:

```bash
sudo apt install ./tavryne-code_1.3.1_amd64.deb
tavrynecode .
```

The package installs `/usr/bin/tavryne`, the `/usr/bin/tavrynecode` launcher,
the desktop entry, AppStream metadata, hicolor icons, themes and assets.
`postinst` also downloads the latest verified CodeRun release to
`/usr/lib/tavryne-code` and registers `/usr/bin/coderun`. A failed download
does not fail the package installation; retry from **Run → Install or Update
CodeRun…**. Removing the package deletes only the managed CodeRun copy, never
an independent installation.
Remove it with:

```bash
sudo apt remove tavryne-code
```

User settings in the platform configuration directory are left in place.

### Portable AppImage and tarball

The AppImage runs without installation:

```bash
chmod +x TavryneCode-1.3.1-Linux-x64.AppImage
./TavryneCode-1.3.1-Linux-x64.AppImage .
```

The tarball extracts into `TavryneCode-1.3.1-Linux-x64/`:

```bash
tar -xzf TavryneCode-1.3.1-Linux-x64.tar.gz
cd TavryneCode-1.3.1-Linux-x64
./tavryne .
```

Both portable builds include themes, assets and the CodeRun installer.

Linux releases publish five files: `tavryne-code_1.3.1_amd64.deb`,
`TavryneCode-1.3.1-Linux-x64.AppImage`,
`TavryneCode-1.3.1-Linux-x64.tar.gz`, `SHA256SUMS.txt` and
`SHA256SUMS.txt.asc`. The checksum file covers every asset in the release, and
the detached signature proves it was signed by the Tavryne release key.

## Verify a download

Every release publishes `SHA256SUMS.txt` and its detached signature,
`SHA256SUMS.txt.asc`. Import the public key from
[`packaging/linux/tavryne-release-key.asc`](packaging/linux/tavryne-release-key.asc),
then verify:

```bash
gpg --import tavryne-release-key.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
```

On macOS use `shasum -a 256 -c SHA256SUMS.txt --ignore-missing`. On Windows
PowerShell, compare `Get-FileHash` with the matching line in `SHA256SUMS.txt`:

```powershell
Get-FileHash .\TavryneCode-Setup-1.3.1-x64.exe -Algorithm SHA256
```

## Package managers

These channels are planned for future releases, after signing and package
reliability are established:

| Platform | Command |
| --- | --- |
| Windows | `winget install Tavryne.TavryneCode` |
| macOS | `brew install --cask tavryne-code` |
| Debian / Ubuntu | `sudo apt install tavryne-code` |

The WinGet manifests, Homebrew cask and APT repository builder live in
[`packaging/`](packaging/) and [`scripts/`](scripts/).

## Build from source

See the [README](README.md#build-from-source). Rust 1.85 or newer is required.

## Troubleshooting

- **The window does not open on Linux.** Install the X11, Wayland and OpenGL
  runtime libraries listed in the Debian package dependencies. The binary loads
  them dynamically, so a headless or minimal install may not provide them.
- **Windows or macOS warns about the publisher.** The build was produced
  without platform signing credentials. Verify the SHA-256 checksum before
  running it.
- **`tavrynecode` is not found.** On Windows, open a new terminal after the
  installer finishes and confirm the command-line task was selected. On macOS,
  run **Install Command Line Tool.command** and make sure `/usr/local/bin` is on
  PATH. On Linux, install the Debian package to get `/usr/bin/tavrynecode`, or
  use the `tavrynecode` symlink in the portable tarball or AppImage.
- **Settings are in the wrong place.** Pass `--portable` to force a `portable`
  directory beside the executable, or `--no-portable` to force the platform
  configuration directory.
- **CodeRun or an external formatter is missing.** Tavryne Code installs
  CodeRun from its latest verified release; use **Run → Install or Update
  CodeRun…** if the download failed. External formatters such as `rustfmt`,
  `clang-format`, `black` and `prettier` are never bundled: put them on `PATH`
  or configure their paths in settings.
