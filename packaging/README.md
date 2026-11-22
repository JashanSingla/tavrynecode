# Packaging

Platform metadata and build inputs for the native Tavryne Code installers.
Binaries are published on GitHub Releases; this directory contains no download
site.

## Layout

| Directory | Contents |
| --- | --- |
| `windows/installer/` | Inno Setup definition for the `.exe` installer |
| `windows/tavrynecode.cmd` | Windows command-line launcher |
| `windows/tavryne.rc` | Windows version resource and icon |
| `windows/icon.ico` | Generated Windows icon |
| `macos/Info.plist` | macOS application bundle metadata |
| `macos/entitlements.plist` | Hardened-runtime entitlements |
| `macos/install-cli.command` | Optional `/usr/local/bin/tavrynecode` installer |
| `macos/README-DMG.txt` | Disk-image instructions |
| `macos/icon.icns` | Generated macOS icon |
| `linux/debian/` | Debian control files, changelog and copyright |
| `linux/desktop/` | Desktop entry |
| `linux/metainfo/` | AppStream metadata |
| `linux/icons/` | Generated hicolor PNG and SVG icons |
| `linux/tavryne-release-key.asc` | Public GPG key used to sign release checksums |
| `linux/rpm/` | Fedora/RHEL/openSUSE spec scaffold for a future release |
| `winget/` | WinGet manifest templates and generator for a future release |
| `homebrew/` | Homebrew cask template and generator for a future release |

The Debian source `control` file is kept for source-package builds. The
binary package is assembled by `scripts/package-linux.sh` from
`control.binary`, so the runtime dependencies there are the ones users get.

## Artifacts

| Platform | Primary | Secondary |
| --- | --- | --- |
| Windows x64 | `TavryneCode-Setup-<version>-x64.exe` | `TavryneCode-<version>-Windows-x64.zip` |
| macOS universal | `TavryneCode-<version>-universal.dmg` | `TavryneCode-<version>-universal.zip` |
| Linux x64 | `tavryne-code_<version>_amd64.deb` | `TavryneCode-<version>-Linux-x64.AppImage`, `TavryneCode-<version>-Linux-x64.tar.gz` |

Linux releases publish the versioned `.deb`, the portable AppImage, the
portable tarball, `SHA256SUMS.txt` and the detached `SHA256SUMS.txt.asc`
signature. The checksum file covers every platform asset in the release.

ARM64 Windows and Linux artifacts are not published until they are built and
tested. The macOS DMG is universal and contains both Apple Silicon and Intel
binaries.

## Build

Run from the repository root:

```bash
# Linux: tavryne-code_<version>_amd64.deb, AppImage and tar.gz
./scripts/package-linux.sh

# Windows: portable ZIP and Inno Setup installer
pwsh ./scripts/package-windows.ps1

# macOS: universal .app, .dmg and .zip
./scripts/package-macos.sh
```

All outputs land in `dist/`. The scripts build the release binary first and
never package `target/`. `package-linux.sh` builds the AppImage when
`appimagetool` is on PATH and skips it otherwise.

### Icons

The Windows ICO, macOS ICNS and Linux hicolor PNGs are committed design assets
derived from the SVG source and 512px raster master in `assets/icons`. They are
not regenerated during packaging, and no Python or Pillow installation is
required.

### Windows installer

The Inno Setup script supports:

- current-user installation by default and all-users installation through the
  install-mode dialog;
- Start Menu shortcut and optional desktop shortcut;
- optional `tavrynecode` command-line launcher, enabled by default, with PATH
  integration for its `bin` directory;
- optional "Open with" associations for source-file extensions;
- an uninstaller that preserves settings in `%APPDATA%` and removes the
  launcher directory from PATH.

The installer is built with `iscc.exe`. `scripts/package-windows.ps1` installs
Inno Setup with Chocolatey if it is not present. Set
`WINDOWS_CERTIFICATE_PFX` (base64) and `WINDOWS_CERTIFICATE_PASSWORD` to sign
`tavryne.exe` and the setup executable with Authenticode.

### macOS bundle

`scripts/package-macos.sh` builds both targets, combines them with `lipo`, and
creates the `.app`, `.dmg` and `.zip`. The DMG includes
`Install Command Line Tool.command` and `README.txt`; the same installer is
kept at `Contents/Resources/install-cli.command` so users can add
`/usr/local/bin/tavrynecode` after installation. Set `CODESIGN_IDENTITY` for
Developer ID signing and `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_PASSWORD`
for notarization. Without them the bundle is unsigned and the release notes say
so.

### Debian package

The package installs:

- `/usr/bin/tavryne`
- `/usr/bin/tavrynecode` (symlink to `tavryne`)
- `/usr/share/applications/com.tavryne.tavrynecode.desktop`
- `/usr/share/metainfo/com.tavryne.tavrynecode.metainfo.xml`
- `/usr/share/icons/hicolor/*/apps/tavryne.*`
- `/usr/share/tavryne-code/themes/` and `/usr/share/tavryne-code/assets/`
- documentation under `/usr/share/doc/tavryne-code/`

Runtime dependencies cover X11, Wayland, xkbcommon, EGL and OpenGL. `git` and
`xdg-utils` are recommended, not required.

### AppImage and tarball

`scripts/package-linux.sh` also stages a portable tarball and, when
`appimagetool` is on PATH, a portable AppImage. Both include the `tavryne`
binary, the `tavrynecode` launcher, themes, assets and the CodeRun installer.
The AppImage uses an `AppRun` script that keeps `~/.local/bin` on PATH so
`coderun` remains discoverable after installation.

## Package managers

These channels are scaffolds for later releases:

| Channel | Release | Generate |
| --- | --- | --- |
| WinGet | Future | `./scripts/generate-winget-manifests.sh <version> <setup-sha256>` |
| Homebrew Cask | Future | `./scripts/generate-homebrew-cask.sh <version> <dmg-sha256>` |
| APT repository | Future | `./scripts/build-apt-repo.sh <artifacts-dir> <repo-dir>` |
| RPM | Future | `rpmbuild` with `linux/rpm/tavryne-code.spec` |
| Flatpak | Future | not yet implemented |

Do not announce a package-manager command until the channel is live.

## Release checklist

- [ ] `cargo fmt --all --check`, `cargo check --workspace --all-targets`,
      `cargo clippy --workspace --all-targets -- -D warnings` and
      `cargo test --workspace` pass.
- [ ] The version is updated in `Cargo.toml`, `packaging/macos/Info.plist`,
      `packaging/windows/tavryne.rc`, the Debian changelog and the AppStream
      metadata.
- [ ] `CHANGELOG.md` has a section for the release.
- [ ] The committed platform icons under `packaging/` match the current mark.
- [ ] `./scripts/package-linux.sh` produces a valid `tavryne-code_<version>_amd64.deb`
      containing `tavrynecode`, plus the versioned AppImage and tarball.
- [ ] Windows and macOS artifacts are built on their native CI runners, and
      the `tavrynecode` launcher is present in the installer, ZIP, app bundle
      and DMG.
- [ ] Signing secrets are configured, or the release notes clearly state that
      the build is unsigned.
- [ ] `SHA256SUMS.txt` and `SHA256SUMS.txt.asc` are attached and the signature
      verifies with the committed public key.
- [ ] The release notes contain the download table, install steps, checksums
      and signing status.
- [ ] An existing release tag is never moved; publish a new patch version
      instead.
