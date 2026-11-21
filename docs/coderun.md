# CodeRun integration

CodeRun is a first-class external runner. Tavryne Code never bundles,
downloads or installs it. The `tavryne-coderun` crate discovers an existing
installation, validates the request, and produces the command line that the UI
types into the integrated terminal.

## Discovery

Discovery checks, in order:

1. The executable configured in settings (`tools.coderun.executable`).
2. `coderun` on `PATH`, including `.exe`, `.cmd`, `.bat` and `.ps1` suffixes
   on Windows.
3. An explicitly configured absolute path.

A missing CodeRun only disables run commands; editing, search, formatting and
the terminal continue to work. Discovery runs on a background thread at
startup.

## Settings

```toml
[tools.coderun]
enabled = true
executable = "coderun"
auto_detect = true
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
shell. Stopping is therefore ordinary terminal behaviour: use the terminal's
interrupt key (`Ctrl+C`) or the terminal API's kill operation. CodeRun does
not need a special stop protocol.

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
