# Installing Tavryne Code

Tavryne Code 1.1.4 is distributed as a native installer on Windows and macOS
and as a Debian package on Linux. Portable archives and AppImage are available
as secondary options.

Download everything from the
[latest GitHub release](https://github.com/pjprogrammers/tavrynecode/releases/latest).
GitHub Releases is the source of truth for binaries, checksums and release
notes.

| Platform | Primary download | Secondary |
| --- | --- | --- |
| Windows 10/11 x64 | `TavryneCode-Setup-1.1.4-x64.exe` | `TavryneCode-1.1.4-Windows-x64.zip` |
| macOS 11+ (Intel and Apple Silicon) | `TavryneCode-1.1.4-universal.dmg` | `TavryneCode-1.1.4-universal.zip` |
| Debian 12 / Ubuntu 22.04+ x64 | `tavryne-code_1.1.4_amd64.deb` | AppImage, `.tar.gz` |

ARM64 Linux and Windows builds are not published for 1.1.4. Build from source
if you need them, and treat them as untested until a release ships them.

## Windows

1. Download `TavryneCode-Setup-1.1.4-x64.exe`.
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

**Portable:** download `TavryneCode-1.1.4-Windows-x64.zip`, extract it and run
`tavryne.exe`. The archive also contains `tavrynecode.cmd`. The included
`portable` folder keeps settings, sessions, themes and logs beside the
executable.

## macOS

1. Download `TavryneCode-1.1.4-universal.dmg`.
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
sudo apt install ./tavryne-code_1.1.4_amd64.deb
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

### AppImage

```bash
chmod +x TavryneCode-1.1.4-Linux-x64.AppImage
./TavryneCode-1.1.4-Linux-x64.AppImage
```

AppImage needs FUSE 2. On Ubuntu 22.04 install `libfuse2`; on Ubuntu 24.04
install `libfuse2t64`. Without FUSE, run:

```bash
APPIMAGE_EXTRACT_AND_RUN=1 ./TavryneCode-1.1.4-Linux-x64.AppImage
```

The AppImage is a single self-contained file and does not install a
`tavrynecode` command on PATH. Use the Debian package for that.

### Portable tarball

```bash
tar -xzf TavryneCode-1.1.4-Linux-x64.tar.gz
./TavryneCode-1.1.4-Linux-x64/tavrynecode .
```

The tarball contains a `tavrynecode` symlink beside `tavryne`. Add the
extracted folder to PATH if you want the command available everywhere. Add
`--portable` to keep settings beside the executable.

## Verify a download

Every release publishes `SHA256SUMS.txt`.

```bash
# Linux
sha256sum -c SHA256SUMS.txt --ignore-missing

# macOS
shasum -a 256 -c SHA256SUMS.txt --ignore-missing

# Windows PowerShell
Get-FileHash .\TavryneCode-Setup-1.1.4-x64.exe -Algorithm SHA256
```

When a release key is configured, the checksum file also has a detached GPG
signature:

```bash
gpg --verify SHA256SUMS.txt.sig SHA256SUMS.txt
```

## Package managers

These channels are planned for the next release, after signing and package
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
- **AppImage refuses to start.** Install FUSE 2 or use
  `APPIMAGE_EXTRACT_AND_RUN=1`.
- **Windows or macOS warns about the publisher.** The build was produced
  without platform signing credentials. Verify the SHA-256 checksum before
  running it.
- **`tavrynecode` is not found.** On Windows, open a new terminal after the
  installer finishes and confirm the command-line task was selected. On macOS,
  run **Install Command Line Tool.command** and make sure `/usr/local/bin` is on
  PATH. On Linux, use the Debian package or add the extracted tarball folder to
  PATH.
- **Settings are in the wrong place.** Pass `--portable` to force a `portable`
  directory beside the executable, or `--no-portable` to force the platform
  configuration directory.
- **CodeRun or an external formatter is missing.** Tavryne Code installs
  CodeRun from its latest verified release; use **Run → Install or Update
  CodeRun…** if the download failed. External formatters such as `rustfmt`,
  `clang-format`, `black` and `prettier` are never bundled: put them on `PATH`
  or configure their paths in settings.
