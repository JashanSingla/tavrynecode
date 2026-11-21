# Tavryne Code

**Code without the weight. Built in Rust. Designed for developers.**

Tavryne Code is a lightweight, native, Rust-first code editor. The window, the
editor engine, the terminal, the theme system, the formatter and the
configuration layer are all first-party Rust. There is no Electron, no
Chromium, no JavaScript frontend, and no Node.js or Python runtime requirement.

> **Status:** `1.0.1`. Native installers for Windows, macOS and
> Debian/Ubuntu, with portable archives as secondary options.

## Install

| Platform | Primary download |
| --- | --- |
| Windows 10/11 x64 | `TavryneCode-Setup-1.0.1-x64.exe` |
| macOS 11+ (Intel and Apple Silicon) | `TavryneCode-1.0.1-universal.dmg` |
| Debian 12 / Ubuntu 22.04+ x64 | `tavryne-code_1.0.1_amd64.deb` |

Download these from the
[latest GitHub release](https://github.com/pjprogrammers/tavrynecode/releases/latest).
The portable Windows ZIP, universal macOS ZIP, Linux AppImage and Linux tarball
are available as secondary downloads. [INSTALL.md](INSTALL.md) covers each
installation path, checksum verification and troubleshooting.

Windows Authenticode signing and macOS Developer ID signing plus notarization
are enabled when the release credentials are configured. Unsigned builds say so
in their release notes. ARM64 Windows and Linux packages are not published
until they are built and tested. See
[docs/distribution.md](docs/distribution.md) for the artifact matrix and
release process.

The Windows installer and macOS disk image can install a `tavrynecode`
terminal launcher, enabled by default on Windows and optional on macOS. The
Debian package installs `/usr/bin/tavrynecode` automatically. The launcher
forwards files, folders and flags to the editor, so this works from any
terminal:

```bash
tavrynecode .
tavrynecode src/main.rs
```

## Features

- **Native egui/eframe shell** with `glow` as the compatibility renderer and an
  optional `wgpu` backend that can be enabled without changing application
  logic.
- **Rope-backed editor** with multiple cursors, column selection, undo/redo,
  bracket matching, auto-close pairs, auto-indent, comment toggling, line
  duplication and movement.
- **Find and replace** in the document and across the workspace, with literal
  and regex modes, case and whole-word toggles, gitignore-aware search, and a
  per-file preview before a workspace-wide replacement.
- **Optional autosave** after a configurable idle delay; untitled buffers are
  never written without a path.
- **16 embedded languages:** Rust, C, C++, Python, Java, JavaScript,
  TypeScript, HTML, CSS, JSON, TOML, YAML, Markdown, Bash, SQL and R.
- **Semantic syntax tokens** so themes switch instantly without re-parsing.
- **Four built-in themes** — Midnight, Obsidian, Light and Ocean — plus
  drop-in TOML themes.
- **Native formatters** for JSON, TOML, YAML, Markdown and CSS/SCSS, with
  optional adapters for `rustfmt`, `clang-format`, `black` and `prettier`.
  Format-on-save and a modal diff preview are built in.
- **Git status indicators** in the explorer and status bar, read from `git`
  in the background; missing git or a non-repository is harmless.
- **Integrated terminal** built on `portable-pty` and `alacritty_terminal`,
  started lazily and fully independent of the editor core.
- **First-class CodeRun integration:** discovery, run, run-with-arguments,
  stop and clean, all routed through the integrated terminal.
- **Two-pane split editing**, clickable path breadcrumbs, a project explorer,
  quick open, command palette, go-to-line, keyboard shortcuts and a status bar.
- **Portable mode:** keep settings, themes, sessions and logs beside the
  executable.
- **TOML configuration** with live reload for settings and keybindings.
- **Native file dialogs and clipboard** via `rfd` and `arboard`.

## Workspace layout

```
crates/
  tavryne/     binary, CLI and startup
  app/         toolkit-independent application core
  ui/          egui/eframe rendering and input
  editor/      cursors, selections, editing operations
  buffer/      rope document, undo/redo, atomic saves
  syntax/      syntect integration and semantic tokens
  indent/      indentation profiles and editorconfig
  formatter/   native formatters and external adapters
  filesystem/  tree, search, replacement, watcher
  terminal/    PTY sessions and terminal snapshots
  theme/       semantic tokens and theme manager
  config/      settings, paths, portable mode
  commands/    command registry and keymap
  coderun/     CodeRun discovery and run plans
```

The UI depends on the application core; the core depends on the engines. The
editor, buffer, syntax, formatter, filesystem, terminal, theme, config,
commands and CodeRun crates never import egui or eframe. See
[`docs/architecture.md`](docs/architecture.md).

## Build from source

Requirements:

- Rust 1.85 or newer (edition 2024). `rust-toolchain.toml` pins the stable
  channel.
- A C toolchain and `pkg-config`.
- Linux only: X11/Wayland and OpenGL development headers. On Debian/Ubuntu:

  ```bash
  sudo apt install build-essential pkg-config libxkbcommon-dev \
      libwayland-dev libx11-dev libxcursor-dev libxrandr-dev libxi-dev \
      libgl1-mesa-dev
  ```

Build and run:

```bash
cargo build --release
cargo run --release
```

Run the checks used by CI:

```bash
cargo fmt --all --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo audit
cargo deny check
```

Benchmarks:

```bash
cargo bench -p tavryne-buffer --bench editing
cargo bench -p tavryne-filesystem --bench search
cargo bench -p tavryne-syntax --bench syntax
cargo bench -p tavryne-app --bench startup
```

## Command line

Installed builds provide a `tavrynecode` launcher:

```
tavrynecode [PATH...]
tavrynecode .
tavrynecode main.cpp
tavrynecode folder/
tavrynecode --new-window
tavrynecode --version
tavrynecode --help
```

The launcher forwards every argument to the real `tavryne` executable; it does
not put the whole application directory on PATH. `PATH` may be a file or a
folder. `--new-window` is accepted for compatibility, although each invocation
already starts a new process.

Builds run directly from `target/` use the executable name:

```
tavryne --portable
tavryne --no-portable
tavryne --run-with coderun main.cpp
tavryne --log-level debug
```

`--run-with` opens a file and hands it to CodeRun once the window is ready.
`--log-level` accepts the same filter syntax as `RUST_LOG`.

## Configuration

| Platform | Default location |
| --- | --- |
| Linux | `~/.config/tavryne-code/` |
| macOS | `~/Library/Application Support/com.tavryne.code/` |
| Windows | `%APPDATA%\Tavryne\Tavryne Code\` |

In portable mode, settings live in `portable/` beside the executable:

```
portable/
  settings.toml
  keybindings.toml
  recent.toml
  themes/
  logs/
```

Use `--portable` to require portable mode, or `--no-portable` to ignore an
existing `portable/` directory. Settings and keybindings reload when the files
change. See [`docs/themes.md`](docs/themes.md) and
[`docs/portability.md`](docs/portability.md).

## Keybindings

| Action | Shortcut |
| --- | --- |
| New file | `Ctrl/Cmd+N` |
| Open file | `Ctrl/Cmd+O` |
| Save | `Ctrl/Cmd+S` |
| Save all | `Ctrl/Cmd+Shift+S` |
| Close tab | `Ctrl/Cmd+W` |
| Find | `Ctrl/Cmd+F` |
| Replace | `Ctrl/Cmd+H` |
| Find in files | `Ctrl/Cmd+Shift+F` |
| Command palette | `Ctrl/Cmd+Shift+P` |
| Quick open | `Ctrl/Cmd+P` |
| Go to line | `Ctrl/Cmd+G` |
| Toggle terminal | `` Ctrl+` `` |
| Toggle sidebar | `Ctrl/Cmd+B` |
| Split editor | `Ctrl/Cmd+\` |
| Run file | `Ctrl+F5` |
| Stop run | `Shift+F5` |
| Next/previous tab | `Ctrl+Tab` / `Ctrl+Shift+Tab` |

The full, platform-aware table is in
[`docs/keybindings.md`](docs/keybindings.md). Override any binding in
`keybindings.toml`:

```toml
"ctrl+shift+p" = "view.command_palette"
"ctrl+k" = "file.open"
```

## CodeRun

Tavryne Code never downloads or installs CodeRun. It discovers `coderun` on
`PATH` (or a configured executable), then runs:

```
coderun <file> [arguments...]
```

Everything after the file is forwarded unchanged. Output is shown in the
integrated terminal. See [`docs/coderun.md`](docs/coderun.md).

## Documentation

- [Installation](INSTALL.md)
- [Distribution and releases](docs/distribution.md)
- [Architecture](docs/architecture.md)
- [Dependencies](docs/dependencies.md)
- [Formatting](docs/formatting.md)
- [Git status](docs/git.md)
- [Performance](docs/performance.md)
- [Themes](docs/themes.md)
- [Portability](docs/portability.md)
- [Keybindings](docs/keybindings.md)
- [Languages](docs/languages.md)
- [CodeRun integration](docs/coderun.md)
- [Rust-first policy](docs/rust-first-policy.md)
- [Contributing](CONTRIBUTING.md)

## License

MIT. See [LICENSE](LICENSE).
