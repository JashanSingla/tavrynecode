# CodeRun installation

Tavryne Code installs [CodeRun](https://github.com/pjprogrammers/coderun) from
its latest GitHub release. The editor package does **not** vendor the CodeRun
source tree or pin users to the CodeRun version that shipped with the editor.

| Item | Value |
| --- | --- |
| Repository | `pjprogrammers/coderun` |
| Compatibility floor | `2.4.1` (see `release.env`) |
| Assets | `coderun-<os>-<arch>.tar.gz` / `.zip` and `SHA256SUMS` |
| Installer (Unix) | `install-coderun.sh` |
| Installer (Windows) | `install-coderun.ps1` |

The installers query `https://github.com/pjprogrammers/coderun/releases/latest/download/`,
select the archive for the current OS and CPU, verify its SHA-256 checksum, and
replace the managed copy atomically. They never clone the repository, download
the source ZIP, or run a remote installation script.

## Where each package uses it

| Package | Behavior |
| --- | --- |
| Debian `.deb` | `postinst` runs the installer in system mode; failure never fails the package installation |
| AppImage / portable tarball | first launch runs the installer in user mode |
| Windows installer | Inno Setup runs the PowerShell installer into `{app}\bin` |
| Windows ZIP | first launch runs the PowerShell installer in user mode |
| macOS `.app` | first launch runs the installer in user mode |

First launch is the fallback for every package, so a temporarily unavailable
GitHub release can be retried from **Run → Install or Update CodeRun…**.

## Existing installations

An independent `coderun` earlier on `PATH` is never overwritten. The managed
copy is installed separately, and Tavryne Code prefers the existing `PATH`
entry. On Unix, a symlink in `~/.local/bin` is only replaced when it points at
a Tavryne Code-managed directory.

## PATH and discovery

The installer registers its `bin` directory on `PATH` and writes a
`coderun.path` pointer. Tavryne Code checks, in order:

1. `coderun` on `PATH`
2. the managed pointer file
3. a copy beside the executable

The pointer makes the Run button work immediately, before the user opens a new
terminal and before a PATH change reaches the running editor.

## Updating CodeRun

**Run → Install or Update CodeRun…** downloads the latest release again. The
installed version is shown in the status bar and in Settings. CodeRun remains
independently usable with `coderun <file>` from any terminal.

## Release assets

CodeRun's release workflow packages the assets from
`scripts/package-release.sh`. A release must contain all six archives plus
`SHA256SUMS`; the installer refuses a release without a matching checksum.
