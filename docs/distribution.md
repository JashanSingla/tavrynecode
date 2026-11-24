# Distribution

Tavryne Code ships as native installers. GitHub Releases is the single source
of truth for binaries, checksums and release notes; the repository does not
contain a download site.

## Artifact matrix

| Platform | Primary | Secondary |
| --- | --- | --- |
| Windows 10/11 x64 | `TavryneCode-Setup-<version>-x64.exe` | `TavryneCode-<version>-Windows-x64.zip` |
| macOS 11+ universal | `TavryneCode-<version>-universal.dmg` | `TavryneCode-<version>-universal.zip` |
| Linux x64 | `tavryne-code_<version>_amd64.deb` | `TavryneCode-<version>-Linux-x64.AppImage`, `TavryneCode-<version>-Linux-x64.tar.gz` |

Linux releases publish the versioned `.deb`, the portable AppImage, the
portable tarball, `SHA256SUMS.txt` and the detached `SHA256SUMS.txt.asc`
signature. The checksum file covers every platform asset in the release, and
the signature is produced with the Tavryne release GPG key. The public key is
committed at `packaging/linux/tavryne-release-key.asc`.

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
| Linux AppImage | `/usr/bin/tavrynecode -> tavryne` inside the image | Included; run the AppImage |
| Linux tarball | `tavrynecode -> tavryne` beside the binary | Included; add the extracted folder to PATH manually |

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
    rpm/                      Fedora/RHEL/openSUSE spec scaffold
  winget/                     WinGet manifest templates and generator
  homebrew/                   Homebrew cask template and generator
```

Build scripts live in `scripts/`:

| Script | Output |
| --- | --- |
| `build-release.sh` | Optimised Linux/macOS binary |
| `build-release.ps1` | Optimised Windows binary |
| `package-linux.sh` | `.deb`, `.AppImage` and `.tar.gz` |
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

1. **Linux** builds the versioned `.deb`, portable AppImage and portable
   tarball, then validates the package contents, the `tavrynecode` symlink and
   both portable archives.
2. **Windows** builds the portable ZIP and the Inno Setup installer, signs both
   when `WINDOWS_CERTIFICATE_PFX` is configured, and validates the installer
   script and the `tavrynecode.cmd` entry in the ZIP.
3. **macOS** builds both architectures, combines them with `lipo`, signs and
   notarizes when credentials are configured, and creates the DMG and ZIP with
   the optional command-line installer.
4. **Publish** downloads the artifacts, generates `SHA256SUMS.txt`, signs it
   as `SHA256SUMS.txt.asc`, renders the release notes and publishes a
   non-draft GitHub release.

The publish job depends on all three build jobs. A missing primary installer
fails the release instead of publishing an incomplete set.

## Signing

Platform signing is optional in the workflow. A build is only described as
signed when the matching secret exists and the signing command succeeds;
otherwise the release notes say the build is unsigned. Checksum signing is
required: the publish job fails if the release GPG key or passphrase is
missing.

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
| `RELEASE_GPG_PASSPHRASE` | Key passphrase |

The publish job imports the private key, creates `SHA256SUMS.txt`, signs it as
`SHA256SUMS.txt.asc`, verifies the signature and uploads both files. The private
key and passphrase are stored only as GitHub Actions secrets, never in the
repository. The matching public key is committed at
`packaging/linux/tavryne-release-key.asc` and is linked from the release notes
and install documentation.

To sign locally:

```bash
sha256sum tavryne-code_<version>_amd64.deb \
  TavryneCode-<version>-Linux-x64.AppImage \
  TavryneCode-<version>-Linux-x64.tar.gz \
  TavryneCode-*.exe TavryneCode-*.zip TavryneCode-*.dmg > SHA256SUMS.txt
gpg --armor --detach-sign --output SHA256SUMS.txt.asc SHA256SUMS.txt
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
```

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

4. Build the Linux packages locally:

   ```bash
   ./scripts/package-linux.sh
   ```

5. Commit, tag and push:

   ```bash
   git tag -a v1.5.3 -m "Tavryne Code 1.5.3"
   git push origin main
   git push origin v1.5.3
   ```

6. Watch the release workflow and verify every asset, the `SHA256SUMS.txt`
   file, the `SHA256SUMS.txt.asc` signature and the rendered release notes.
   Confirm that the `tavrynecode` launcher and the CodeRun installer are
   present in the Windows ZIP and installer, the macOS bundle and DMG, and the
   Linux `.deb`, AppImage and tarball.

Do not move an existing release tag. If a release is wrong, publish a new
patch version.

## Package managers

Package-manager channels are introduced after the installers are reliable and
signed:

| Channel | Version | Command |
| --- | --- | --- |
| WinGet | Future | `winget install Tavryne.TavryneCode` |
| Homebrew Cask | Future | `brew install --cask tavryne-code` |
| APT repository | Future | `sudo apt install tavryne-code` |
| RPM | Future | `sudo dnf install tavryne-code` |
| Flatpak | Future | `flatpak install ...` |

The manifests and repository builder are already in the tree so a release can
be submitted without inventing the metadata at the last minute. None of these
commands should be advertised until the channel is live.

## In-app updates

Settings checks the latest stable release after launch when
`updates.check_on_startup` is enabled, and whenever the user chooses **Check for
Updates**. The app compares the release tag with its own version, downloads the
asset that matches the installed package, verifies it against `SHA256SUMS.txt`
and hands it to the platform installer. The check runs on a worker thread, so it
never blocks the editor.

| Package | Asset | Install |
| --- | --- | --- |
| macOS `.app` | `TavryneCode-<version>-universal.zip` | Replaces the running bundle and relaunches |
| Windows installer | `TavryneCode-Setup-<version>-x64.exe` | Runs the setup silently and lets it restart the app |
| Linux AppImage | `TavryneCode-<version>-Linux-x64.AppImage` | Replaces the AppImage atomically and relaunches |
| Debian package | `tavryne-code_<version>_amd64.deb` | Runs `pkexec dpkg -i` and relaunches |
| Linux tarball | `TavryneCode-<version>-Linux-x64.tar.gz` | Verifies the download only; the path is shown for manual replacement |

The only administrator prompt comes from `pkexec` when installing the Debian
package. If the install folder is not writable, or the copy is a portable
tarball, the verified file path is shown in Settings instead. The updater trusts
the HTTPS download and the published checksum; it does not verify the detached
GPG signature on `SHA256SUMS.txt`.

## Verification

```bash
gpg --import packaging/linux/tavryne-release-key.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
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
| Linux AppImage | `/usr/bin/tavryne` inside the image | `/usr/bin/tavrynecode` inside the image | `/usr/share/tavryne-code/themes` |
| Linux tarball | `TavryneCode-<version>-Linux-x64/tavryne` | `tavrynecode` symlink beside the binary | `themes` beside the executable |

The application checks the executable-relative locations and the system
`/usr/share/tavryne-code/themes` fallback. User themes in the configuration
directory take priority.
