# Distribution

Tavryne Code ships as native installers. GitHub Releases is the single source
of truth for binaries, checksums and release notes; the repository does not
contain a download site.

## Artifact matrix

| Platform | Primary | Secondary |
| --- | --- | --- |
| Windows 10/11 x64 | `TavryneCode-Setup-<version>-x64.exe` | `TavryneCode-<version>-Windows-x64.zip` |
| macOS 11+ universal | `TavryneCode-<version>-universal.dmg` | `TavryneCode-<version>-universal.zip` |
| Debian/Ubuntu x64 | `tavryne-code_<version>_amd64.deb` | `TavryneCode-<version>-Linux-x64.AppImage`, `TavryneCode-<version>-Linux-x64.tar.gz` |

Every release also publishes `SHA256SUMS.txt` and, when a release key is
configured, `SHA256SUMS.txt.sig`.

ARM64 Windows and Linux artifacts are not advertised until the binaries are
built and tested on those architectures. The macOS build is universal and
contains both `aarch64-apple-darwin` and `x86_64-apple-darwin`.

## Command-line launcher

Every installed build provides `tavrynecode` through a dedicated launcher that
forwards its arguments to the real editor executable. The whole application
directory is never added to PATH.

| Platform | Launcher | Installation |
| --- | --- | --- |
| Windows installer | `<install>\bin\tavrynecode.cmd` | Optional task, enabled by default; adds `<install>\bin` to the current-user or all-users PATH |
| Windows portable ZIP | `tavrynecode.cmd` beside `tavryne.exe` | Add the extracted folder to PATH manually |
| macOS DMG | `/usr/local/bin/tavrynecode` | Optional `Install Command Line Tool.command`; the app bundle also keeps a copy in `Contents/Resources` |
| Debian package | `/usr/bin/tavrynecode -> tavryne` | Installed automatically |
| Linux tarball | `tavrynecode -> tavryne` | Add the extracted folder to PATH manually |
| AppImage | `usr/bin/tavrynecode -> tavryne` inside the image | No host PATH change; the AppImage is launched directly |

The launcher accepts `PATH` arguments, `--new-window`, `--version` and
`--help`. `--new-window` is a no-op because each invocation already starts a
new process.

## Repository layout

```
packaging/
  windows/
    installer/tavryne.iss     Inno Setup installer
    tavrynecode.cmd           command-line launcher
    tavryne.rc                Windows version resource
    icon.ico
  macos/
    Info.plist                application bundle metadata
    entitlements.plist        hardened-runtime entitlements
    install-cli.command       optional /usr/local/bin installer
    README-DMG.txt            disk-image instructions
    icon.icns
  linux/
    debian/                   Debian control, changelog and copyright
    desktop/com.tavryne.tavrynecode.desktop   desktop entry
    metainfo/                 AppStream metadata
    icons/hicolor/            generated PNG and SVG icons
    appimage/                 AppImage notes
    rpm/                      Fedora/RHEL/openSUSE spec scaffold
  winget/                     WinGet manifest templates and generator
  homebrew/                   Homebrew cask template and generator
```

Build scripts live in `scripts/`:

| Script | Output |
| --- | --- |
| `build-release.sh` | Optimised Linux/macOS binary |
| `build-release.ps1` | Optimised Windows binary |
| `package-linux.sh` | `.tar.gz`, `.deb`, `.AppImage` |
| `package-windows.ps1` | `.exe` installer and `.zip` |
| `package-macos.sh` | Universal `.dmg` and `.zip` |
| `render-release-notes.sh` | GitHub release body |
| `generate-winget-manifests.sh` | WinGet manifests for a release |
| `generate-homebrew-cask.sh` | Homebrew cask for a release |
| `build-apt-repo.sh` | Signed APT repository tree |

All packaging scripts write to `dist/` and never package `target/`. Platform
icons are committed under `packaging/` and are not regenerated during a build.

## Release workflow

The [release workflow](../.github/workflows/release.yml) runs when a `v*` tag is
pushed. It has four jobs:

1. **Linux** builds the tarball, Debian package and AppImage, then validates
   the package contents, the `tavrynecode` symlinks and the extracted AppImage.
2. **Windows** builds the portable ZIP and the Inno Setup installer, signs both
   when `WINDOWS_CERTIFICATE_PFX` is configured, and validates the installer
   script and the `tavrynecode.cmd` entry in the ZIP.
3. **macOS** builds both architectures, combines them with `lipo`, signs and
   notarizes when credentials are configured, and creates the DMG and ZIP with
   the optional command-line installer.
4. **Publish** downloads the artifacts, generates `SHA256SUMS.txt`, optionally
   signs it with GPG, renders the release notes and publishes a non-draft
   GitHub release.

The publish job depends on all three build jobs. A missing primary installer
fails the release instead of publishing an incomplete set.

## Signing

Signing is optional in the workflow but strongly recommended for public
releases. A build is only described as signed when the matching secret exists
and the signing command succeeds; otherwise the release notes say the build is
unsigned.

### Windows Authenticode

| Secret | Purpose |
| --- | --- |
| `WINDOWS_CERTIFICATE_PFX` | Base64-encoded `.pfx` signing certificate |
| `WINDOWS_CERTIFICATE_PASSWORD` | Password for the `.pfx` |

`package-windows.ps1` writes the certificate to a temporary file, signs
`tavryne.exe` and the setup executable with SHA-256 and an RFC 3161 timestamp,
then removes the temporary certificate.

### macOS Developer ID and notarization

| Secret | Purpose |
| --- | --- |
| `MACOS_CERTIFICATE_P12` | Base64-encoded Developer ID Application certificate |
| `MACOS_CERTIFICATE_PASSWORD` | Password for the `.p12` |
| `MACOS_CODESIGN_IDENTITY` | Exact codesign identity, for example `Developer ID Application: Name (TEAMID)` |
| `APPLE_ID` | Apple account for `notarytool` |
| `APPLE_TEAM_ID` | Apple team identifier |
| `APPLE_APP_PASSWORD` | App-specific password for `notarytool` |

The workflow imports the certificate into a temporary keychain, signs the app
with the hardened runtime, notarizes it, staples the ticket, builds the DMG,
notarizes and staples the DMG, and deletes the keychain. Without these secrets
the app is built unsigned and not notarized.

### Checksums

| Secret | Purpose |
| --- | --- |
| `RELEASE_GPG_PRIVATE_KEY` | Armored private key or base64-encoded key |
| `RELEASE_GPG_PASSPHRASE` | Key passphrase, if any |

When `RELEASE_GPG_PRIVATE_KEY` is present, the publish job imports it and
creates a detached armored signature at `SHA256SUMS.txt.sig`.

## Cutting a release

1. Update the version in `Cargo.toml`, `packaging/macos/Info.plist`,
   `packaging/windows/tavryne.rc`, the Debian changelog and the AppStream
   metadata.
2. Add a `CHANGELOG.md` section for the version.
3. Run the checks:

   ```bash
   cargo fmt --all --check
   cargo check --workspace --all-targets
   cargo clippy --workspace --all-targets -- -D warnings
   cargo test --workspace
   ```

4. Build the Linux artifacts locally:

   ```bash
   ./scripts/package-linux.sh
   ```

5. Commit, tag and push:

   ```bash
   git tag -a v1.1.5 -m "Tavryne Code 1.1.5"
   git push origin main
   git push origin v1.1.5
   ```

6. Watch the release workflow and verify every asset, the checksum file, the
   optional signature and the rendered release notes. Confirm that the
   `tavrynecode` launcher and the CodeRun installer are present in the Windows
   ZIP and installer, the macOS bundle and DMG, and the Linux `.deb`, tarball
   and AppImage.

Do not move an existing release tag. If a release is wrong, publish a new
patch version.

## Package managers

Package-manager channels are introduced after the installers are reliable and
signed:

| Channel | Version | Command |
| --- | --- | --- |
| WinGet | 1.2 | `winget install Tavryne.TavryneCode` |
| Homebrew Cask | 1.2 | `brew install --cask tavryne-code` |
| APT repository | 1.2 | `sudo apt install tavryne-code` |
| RPM | 1.3 | `sudo dnf install tavryne-code` |
| Flatpak | 1.3 | `flatpak install ...` |

The manifests and repository builder are already in the tree so a release can
be submitted without inventing the metadata at the last minute. None of these
commands should be advertised until the channel is live.

## Verification

```bash
sha256sum -c SHA256SUMS.txt --ignore-missing
gpg --verify SHA256SUMS.txt.sig SHA256SUMS.txt
```

On macOS use `shasum -a 256 -c SHA256SUMS.txt --ignore-missing`. On Windows use
`Get-FileHash` and compare the result with `SHA256SUMS.txt`.

## Installed resource layout

The editor loads bundled themes from the layout used by each package:

| Package | Binary | Launcher | Themes |
| --- | --- | --- | --- |
| Windows installer | `<install>\tavryne.exe` | `<install>\bin\tavrynecode.cmd` | `<install>\themes` |
| Windows portable ZIP | `tavryne.exe` | `tavrynecode.cmd` | `themes` beside the executable |
| macOS DMG | `Tavryne Code.app/Contents/MacOS/tavryne` | `/usr/local/bin/tavrynecode` | `Contents/Resources/themes` |
| Debian package | `/usr/bin/tavryne` | `/usr/bin/tavrynecode` | `/usr/share/tavryne-code/themes` |
| AppImage | `usr/bin/tavryne` | `usr/bin/tavrynecode` | `usr/share/tavryne-code/themes` |
| Linux tarball | `tavryne` | `tavrynecode` | `themes` beside the executable |

The application checks the executable-relative locations and the system
`/usr/share/tavryne-code/themes` fallback. User themes in the configuration
directory take priority.
