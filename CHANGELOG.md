# Changelog

All notable changes to Tavryne Code are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-11-21

Distribution release: Tavryne Code now ships as a native installer on Windows
and macOS and as a complete Debian package on Linux, with portable archives as
secondary options.

### Added

- A `tavrynecode` command-line launcher on all three platforms. The Windows
  installer adds a dedicated `.cmd` launcher to PATH (enabled by default), the
  Debian package installs `/usr/bin/tavrynecode`, and the macOS disk image
  includes an optional `Install Command Line Tool.command` script for
  `/usr/local/bin/tavrynecode`. The launcher forwards files, folders and flags
  to the real editor executable instead of putting the whole application
  directory on PATH.
- `tavrynecode --new-window`, accepted for compatibility; each invocation
  already starts a new process.
- Windows Inno Setup installer with current-user and all-users modes, Start
  Menu and optional desktop shortcuts, optional PATH integration, optional
  "Open with" associations for source files, an uninstaller, and settings that
  survive uninstallation.
- Universal macOS disk image containing `aarch64-apple-darwin` and
  `x86_64-apple-darwin` binaries, with a universal ZIP as an alternative.
- Debian package metadata with complete X11, Wayland, EGL and OpenGL runtime
  dependencies, desktop entry, AppStream metadata, hicolor icons, themes and
  assets.
- Generated Windows ICO, macOS ICNS and Linux hicolor icons from the Tavryne
  Code SVG mark.
- AppStream release metadata and Debian changelog entries for the release.
- `INSTALL.md` installation guide, `docs/distribution.md` release
  documentation, and a release-notes renderer for GitHub Releases.
- WinGet manifest templates, a Homebrew cask template, an APT repository
  builder and an RPM spec scaffold for the package-manager roadmap.

### Changed

- Release artifacts now use versioned, platform-specific names such as
  `TavryneCode-Setup-1.0.1-x64.exe`,
  `TavryneCode-1.0.1-universal.dmg` and
  `tavryne-code_1.0.1_amd64.deb`.
- The release workflow builds and validates Linux, Windows and macOS packages,
  publishes SHA-256 checksums, optionally signs them with GPG, and renders
  installation notes with the release.
- The Linux packaging script stages the desktop entry, AppStream metadata,
  icons, themes and assets in the correct installed locations.
- The macOS application bundle declares document types, a developer-tools
  category, the application icon and hardened-runtime entitlements.

### Fixed

- Bundled themes are now loaded from installed locations: beside the
  executable, in `Contents/Resources/themes` on macOS, and in
  `/usr/share/tavryne-code/themes` on Linux, in addition to the user
  configuration directory.
- The AppImage build maps the host architecture to the AppImage architecture
  name and includes a `.DirIcon` and complete icon set.

### Security

- Optional Authenticode signing for the Windows binary and installer.
- Optional Developer ID signing and Apple notarization for the macOS
  application and disk image.
- Optional GPG signing for `SHA256SUMS.txt`.
- Release notes state clearly when a build is unsigned or not notarized.

### Known limitations

- Windows and macOS builds remain unsigned until the release signing
  credentials are configured.
- ARM64 Windows and Linux packages are not published for this release.
- The AppImage requires FUSE 2 or `APPIMAGE_EXTRACT_AND_RUN=1`.
- WinGet, Homebrew Cask and APT channels are planned for 1.1; RPM and Flatpak
  are planned for 1.2.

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

[1.0.1]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.0.1
[1.0.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.0.0
