# Changelog

All notable changes to Tavryne Code are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.0] - 2026-11-21

The first stable release of Tavryne Code: a native, Rust-first code editor with
no Electron, Chromium, Node.js or Python runtime.

### Added

- Native `egui`/`eframe` desktop shell with `glow` as the default renderer and
  an optional `wgpu` backend.
- Rope-backed editor with multiple cursors, column selection, undo/redo,
  bracket matching, auto-close pairs, auto-indent, comment toggling, line
  duplication and movement.
- In-document and workspace-wide find/replace with literal and regex modes,
  case and whole-word toggles, gitignore-aware search and a per-file replace
  preview.
- Embedded syntax highlighting for Rust, C, C++, Python, Java, JavaScript,
  TypeScript, HTML, CSS, JSON, TOML, YAML, Markdown, Bash, SQL and R.
- Semantic syntax tokens so theme changes apply instantly.
- Four built-in themes (Midnight, Obsidian, Light, Ocean) and drop-in TOML
  themes.
- Native formatters for JSON, TOML, YAML, Markdown and CSS/SCSS, optional
  adapters for `rustfmt`, `clang-format`, `black` and `prettier`, format on
  save and a modal diff preview.
- Integrated terminal built on `portable-pty` and `alacritty_terminal`, started
  lazily and independent of CodeRun.
- CodeRun discovery, run, run-with-arguments, stop and clean, with output in
  the integrated terminal.
- Two-pane split editing, clickable breadcrumbs, project explorer, quick open,
  command palette, go-to-line, configurable keybindings and a status bar.
- Optional git status indicators in the explorer, breadcrumbs, status bar and a
  dedicated Git sidebar view.
- Portable mode, TOML configuration, autosave, session restore, recent files
  and live settings/keybinding reload.
- Native file dialogs and clipboard support through `rfd` and `arboard`.
- Linux, Debian, Windows and macOS packaging scripts, CI, release automation,
  checksums, dependency auditing and documentation.

### Security

- Path operations are confined to the workspace.
- File writes are atomic.
- `cargo audit` and `cargo deny` run in CI.
- Terminal snapshots are immutable and escape sequences never reach the editor
  UI as styling input.

### Known limitations

- The `wgpu` renderer is optional and must be benchmarked per platform before
  it can become the default.
- Word wrap is line-based and approximate for very long logical lines.
- There is no debugger, language server, extension marketplace or cloud
  collaboration in 1.0.

[1.0.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.0.0
