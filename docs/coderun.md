# CodeRun integration

CodeRun is a first-class external runner. Tavryne Code downloads the latest
published CodeRun release the first time it needs it, verifies the release
checksum, and installs it alongside the editor. The `tavryne-coderun` crate
discovers that managed copy (or an independent installation), validates the
request, and produces the command line that the UI types into the integrated
terminal.

CodeRun remains independently usable: installing it with Tavryne Code also
puts `coderun` on `PATH`, and an existing independent installation is never
overwritten.

## Installation

Tavryne Code does **not** bundle CodeRun, clone its repository, or run a remote
installation script. The bundled installer downloads a prebuilt archive from
the latest GitHub release:

| Item | Value |
| --- | --- |
| Repository | `pjprogrammers/coderun` |
| Compatibility floor | `2.4.1` |
| Assets | `coderun-<os>-<arch>.tar.gz` / `.zip` and `SHA256SUMS` |

Before installing, the installer:

1. Selects the archive for the current OS and CPU.
2. Downloads the archive and `SHA256SUMS` from the same release.
3. Verifies the archive's SHA-256 checksum and aborts on any mismatch.
4. Extracts into a temporary directory, checks `coderun --version` against the
   compatibility floor, and replaces the managed copy atomically.

Offline or rate-limited first launches fail gracefully. Editing, search,
formatting and the terminal keep working, and the installation can be retried
from **Run → Install or Update CodeRun…** or from Settings. An existing working
installation is preserved on failure.

### Where it is installed

| Package | Managed location | Registered command |
| --- | --- | --- |
| Debian `.deb` | `/usr/lib/tavryne-code/coderun` | `/usr/bin/coderun` |
| Linux AppImage / tarball | `~/.local/share/tavryne-code/coderun` | `~/.local/bin/coderun` |
| macOS `.app` | `~/Library/Application Support/TavryneCode/tools/coderun` | `~/.local/bin/coderun` |
| Windows installer | `{app}\bin\coderun.ps1` | `{app}\bin` on `PATH` |
| Windows first launch / portable ZIP | `%LOCALAPPDATA%\TavryneCode\tools\coderun.ps1` | that folder on the user `PATH` |

The installer also writes a `coderun.path` pointer file. Tavryne Code reads the
pointer when `coderun` is not yet visible on the current `PATH`, so the Run
button works immediately after installation without restarting the editor.

### Updating

**Run → Install or Update CodeRun…** downloads the latest release again. The
installed version is shown in the status bar and in Settings. Automatic
first-run installation can be disabled with `auto_install = false`.

## Discovery

Discovery checks, in order:

1. `coderun` on `PATH`, including `.exe`, `.cmd`, `.bat` and `.ps1` suffixes
   on Windows.
2. The managed pointer file written by the installer.
3. A copy beside the Tavryne Code executable.
4. The executable configured in settings (`tools.coderun.executable`), which
   is used when auto-detection is disabled or finds nothing.

An independent `coderun` earlier on `PATH` wins and is left untouched. A
missing CodeRun only disables run commands; editing, search, formatting and
the terminal continue to work. Discovery runs on a background thread at
startup.

## Settings

```toml
[tools.coderun]
enabled = true
executable = "coderun"
auto_detect = true
auto_install = true
run_in_terminal = true
working_directory = "workspace"   # workspace | file | custom
arguments = []
quiet = false
time = false

[tools.coderun.environment]
RUST_BACKTRACE = "1"
```

`working_directory` accepts `workspace` (the workspace root, falling back to
the file's directory), `file` (the source file's directory) or an absolute
path.

## Command line

```
coderun <file> [arguments...]
```

Everything after the file is forwarded unchanged; one immediate `--`
separator is dropped. Compile and clean modes add `--compile` or `--clean`
instead of forwarding program arguments.

Examples:

```
coderun main.cpp
coderun main.py alpha beta
coderun --compile main.rs
coderun --clean main.rs
```

JavaScript and TypeScript runs can select a runtime:

```
coderun --runtime node app.js
coderun --runtime bun app.ts
coderun --runtime deno app.ts
```

## Supported languages

CodeRun accepts 26 languages: C, C++, Python, R, Java, Rust, JavaScript,
TypeScript, Go, PHP, Ruby, Bash, Swift, Kotlin, Lua, Perl, Julia, Dart,
Elixir, Zig, Nim, Fortran, Pascal, Crystal, C# and F#. Tavryne validates the
file extension before building a plan, so an unsupported file fails with a
clear error instead of spawning a doomed process.

## Running and stopping

Run commands open or reuse the integrated terminal, change to the configured
working directory, apply the environment, and type the command line into the
shell. The ▶ button in the breadcrumb bar saves the active file and runs
`coderun "<absolute path>"`; the same action is available as **Run → Run File**
and `Ctrl+F5`. Stopping is ordinary terminal behaviour: use the terminal's
interrupt key (`Ctrl+C`) or the terminal API's kill operation. CodeRun does
not need a special stop protocol.

`Ctrl+J` toggles the bottom terminal panel, as does `` Ctrl+` ``.

Run with arguments:

```bash
tavryne --run-with coderun main.cpp
```

The command palette and Run menu expose the same path. `RunWithArgs` asks for
a shell-safe argument string; `StopRun` interrupts the active terminal.

## Why a separate crate?

The integration is independently testable and independently maintainable.
Tavryne depends on a small, documented interface rather than CodeRun's
internals, so both projects can evolve separately. The terminal does not
depend on CodeRun, and CodeRun does not depend on the UI.
