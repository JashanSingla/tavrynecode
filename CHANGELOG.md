# Changelog

All notable changes to Tavryne Code are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.5.3] - 2026-11-24

### Added

- Ten built-in colour themes: Midnight, Obsidian, Cream, Mono, Oxblood, Muara,
  Muara Dark, Sky, Light and Ocean, each with a one-line note.
- A floating theme picker above the status bar with miniature editor previews,
  notes and an active marker, replacing the jump straight to Settings.
- Miniature editor previews, notes and an Active badge on the Settings
  Appearance theme cards.
- PNG, JPEG and WebP background pictures; the format is read from the bytes.

### Changed

- Theme changes cross-fade over 280 ms instead of snapping, while the status
  bar label updates immediately.
- Theme files that omit a note inherit the built-in description for that name.

## [1.5.2] - 2026-11-24

### Added

- Full global Settings surface with the reference’s nine pages plus Updates:
  Appearance theme cards, language pills, background scene or picture,
  visibility and glass; Editor whitespace dots, code folding, cursor padding,
  scroll past end and the CodeRun install/update card; WSL helper; Linux and
  Windows desktop integration; AI agent access, idle shutdown, dock and
  edit-following; GitHub and Copilot controls; agent instruction files; every
  keyboard shortcut; Updates; and About.
- Agent instruction files: workspace `AGENTS.md`, `.tavryne/agent.md` and the
  per-user `AGENTS.md` can be opened or created in Settings and are prepended
  to every agent prompt.
- Updates page with check, download progress, errors, retry, a release-notes
  link and What’s New. Check for Updates now lands on this page.
- Per-user desktop entry on Linux and Explorer verbs on Windows, with a
  Settings switch that writes or removes them.
- PNG background pictures behind a translucent editor; the glass control lowers
  the editor surface alpha further.

### Changed

- Escape applies the Settings draft and closes the surface; each page keeps its
  own scroll position and the backdrop blocks clicks from reaching the editor.
- The GitHub row shows the signed-in source and can sign out inline; Copilot
  shows the device code with copy/open controls and its install state.
- Failed update installs can be retried without running another check.
- CodeRun configuration and installation stay under Settings › Editor.
- The WSL helper preference is saved, though this build still reads WSL folders
  through the share.

### Fixed

- Copilot no longer repeats its status when the account label is the same text.
- About page links have proper spacing.

## [1.5.1] - 2026-11-24

### Added

- Terminal depth: Ctrl/Cmd-clickable file, compiler, Python traceback and URL
  links in terminal output (OSC 8 plus scanned text), working-directory
  tracking through OSC 7 and Linux `/proc`, the current path in the terminal
  header, a Python/venv badge, Python-specific failure hints with framework and
  toolchain advice, one-click **Run fix**, and copyable OSC 7 startup snippets
  for bash, zsh, fish and PowerShell. Terminal links open files at the reported
  line and column.
- Agent workspace overview/context: a bounded project summary with detected
  manifests, a README excerpt, folder layout, file map, language counts, Git
  state and open tabs. It is sent only when the workspace signature changes so
  repeated turns stay cheap, and the composer **Workspace** chip toggles it.

### Changed

- New terminal tabs inherit the active shell's working directory.
- Agent chats receive the workspace overview after new chats, chat switches,
  agent restarts or workspace changes, while the transcript still shows only
  the user's text.

### Fixed

- The PowerShell OSC 7 startup snippet now works in Windows PowerShell 5.1 by
  using `[char]27` instead of the unsupported `` `e `` escape.
- A workspace-context signature is committed only after the prompt is actually
  handed to the agent, so cancelling during the session handshake no longer
  skips the overview on the next message.

## [1.5.0] - 2026-11-24

### Added

- Agent workspace with an ACP client that spawns agents over stdio, a
  three-column chat surface for chats, transcript and changes, streaming
  transcript items and permission prompts, message editing and per-chat
  token-saver settings. Chats are saved to disk, token usage is parsed into a
  report, and agents can run in a dedicated Git worktree.
- GitHub Copilot inline completions through the official language server,
  including sign-in, status reporting and debounced ghost text.
- Extensions view backed by the VS Code Marketplace: search, sort, category
  filtering, item details with README rendering, install and uninstall, plus
  verified VSIX extraction and VSX theme import.
- Live Share sessions with invite codes, a relay connection, operational
  transform for concurrent edits and ChaCha20-Poly1305 transport encryption.
- Remote workspaces: an authenticated protocol, client and server that list,
  stage, open and save files over a connection, with an in-process test server.
- Read-only viewers for binaries, tar and ZIP archives, media, SQLite databases
  and Office documents.
- Fluxdoc support: a `.flux` document parser with headings, callouts, columns,
  flowcharts, video and tables, Markdown and HTML renderers, and a preview
  surface with a source toggle.
- English, French and Malay dictionaries behind the `tr!` and `trf!` macros.
- Floating command palette with command search, quick open and go-to-line,
  including key chips, file icons and empty states.
- Twelve animated background scenes drawn in the active theme, with a
  five-column picker, motion toggle and backdrop dim.
- Diff review surface with side-by-side and inline modes, syntax highlighting,
  hunk headers and a coarse fallback for very large inputs.
- GitHub account and pull-request panels, a worktree manager, a What's New
  modal fed by the changelog, and CodeRun output in the bottom panel.
- Editor line operations for copying and moving selected line blocks while
  keeping every cursor on its line and preserving the newline style.
- Source Control additions: commit-and-push or commit-and-sync, amend,
  stage-everything, `.gitignore` updates, incoming refs, blame and deleting a
  repository while keeping its working tree.
- Native window and title-bar icons from `assets/icons/tavryne-512.png`, with
  the mark shown beside the Tavryne Code name in the title bar, welcome page,
  empty editor pane and About surfaces.

### Changed

- Retuned the workbench to the reference metrics: sans-serif chrome, the
  FluxDark palette and syntax colours, a 34 px title bar, 40 px activity rail,
  35 px headers and tabs, 20 px tree rows and a 24 px status bar.
- Rebuilt the Explorer, Search and Source Control panels with reference tree
  rows, in-field search options, file groups with match counts, 20 px match
  rows and the full commit, stage and discard flow.
- Settings is now a full-workbench surface with reference-ordered pages, a
  220 px rail, auto-apply on close and bordered cards with row controls and
  On/Off pills for the editor, files, search, terminal, tools, CodeRun,
  updates and session pages.
- Extension results now open a full-page detail view instead of a modal, and
  the activity rail, tabs, breadcrumbs, status bar and terminal follow the new
  chrome metrics.

## [1.4.0] - 2026-11-22

### Added

- Lightweight, shape-drawn file-type icons in the Explorer, Open Editors,
  editor tabs, breadcrumbs, status bar and Source Control. Icons are
  tessellated at runtime, so they add no image assets or dependencies.
- Source Control now includes a resizable graph pane with branch, remote and
  tag pills, `HEAD`/all-branch scopes, and clickable commits that open history.
- Search Replace supports preserve case (`AB`), adapting each replacement to
  the upper-case, lower-case or title-case form of the match.

### Changed

- Rebuilt the Search view with a compact search field that keeps the `Aa`,
  `ab` and `.*` options inside the field, a collapsible Replace field with
  Replace All, and refresh, clear-results and overflow actions in the header.
  Hidden-file and ignore-file options now live in the overflow menu, and
  result counts are pluralized.
- The title-bar brand mark now uses the shipped
  `assets/icons/tavryne-512.png` application icon, resized for the 22 px slot,
  so it matches the distributed app icon exactly.
- Git decorations now colour filename text to match its status badge in the
  Explorer, Source Control view, editor tabs, Open Editors, breadcrumbs, diff
  titles and status bar. Ignored files stay muted grey and no longer show a
  badge.
- Rebuilt the Source Control view with a split **Commit** button, amend menu,
  collapsible sections, icon-only actions and a responsive layout. Section
  titles and file names ellipsize at narrow sidebar widths instead of splitting
  in the middle of a word.

## [1.3.1] - 2026-11-22

### Fixed

- Discarding a staged rename now restores the original file when the
  workspace is reached through a symlink or a canonicalized path, which
  affected macOS and Windows workspaces.
- Git integration tests now use a fixed LF line-ending configuration, so the
  suite passes consistently on Windows.
- The dependency license policy now allows `CDLA-Permissive-2.0`, used by the
  bundled TLS root certificates, so `cargo deny` passes.

## [1.3.0] - 2026-11-22

### Added

- Full Git Source Control integration through the installed `git` CLI:
  automatic repository detection, staged/unstaged decorations in the Explorer,
  tabs, Open Editors, breadcrumbs and status bar, and a Source Control view
  with staging, discarding, committing, amending, branches, merging, conflict
  resolution, fetch/pull/push/sync, side-by-side diffs, history and blame.
- Settings now checks GitHub Releases for a newer Tavryne Code version, shows
  the available version, and installs the verified update with one click.
  Checks run silently on startup and on demand, and can be disabled.

### Changed

- The primary sidebar is now resizable between its 170px minimum and the
  editor's 220px minimum width, collapses when dragged below the minimum, and
  toggles when its activity-bar icon is clicked again, matching VS Code.

## [1.2.1] - 2026-11-22

### Added

- A VS Code-style command bar now spans the top of the window: the Tavryne
  mark, File, Edit, Selection, View, Go, Run, Terminal and Help menus,
  back/forward navigation, a workspace search field that opens Quick Open,
  and layout controls for Customize Layout, the primary side bar, the editor
  split and the bottom panel. Window controls sit at the far right.
- The Customize Layout control opens a menu with sidebar, panel, split,
  wrapping, line-number and zoom commands.

### Changed

- Welcome opens on every launch when `show_welcome_on_startup` is enabled,
  including launches that restore a workspace or files and folders passed on
  the command line or through "Open with".
- The command bar search field displays the open workspace name and the
  Welcome subtitle now reads "Editing evolved".
- Linux releases now publish the versioned Debian package, a portable AppImage
  and a portable tarball, alongside `SHA256SUMS.txt` and its GPG signature.
  Debian package names include the version and architecture, for example
  `tavryne-code_1.2.1_amd64.deb`.

### Removed

- The empty editor pane no longer shows New File and Command Palette buttons.
  Both commands remain available from the menus and the command palette.

## [1.2.0] - 2026-11-22

### Added

- Welcome now offers a real **Clone Git Repository…** workflow: enter a
  repository URL, choose a destination folder in the native picker, and the
  clone runs in the background with progress, error details and retry. A
  successful clone opens the new workspace.
- Five interactive walkthroughs cover getting started, editing, search and
  replace, the terminal, and Git. They share one Walkthroughs tab, track
  progress for the window, and run real editor commands from each step.
- Walkthrough cards on Welcome open their guide directly.

### Changed

- Clone targets are named `repo`, `repo-1`, `repo-2` and so on, so an existing
  folder is never overwritten.
- Linux releases now publish exactly three files: `tavryne-code.deb`,
  `SHA256SUMS` and `SHA256SUMS.asc`. The checksum file covers every platform
  asset and is signed with the Tavryne release GPG key.

## [1.1.5] - 2026-11-22

### Added

- A native Welcome tab opens when a window starts empty. It offers New File,
  Open File, Open Folder, recent projects and walkthrough cards, and can be
  reopened from the command palette with "Welcome".
- Recent projects come from real workspace history, newest first and
  deduplicated. Open one in the current or a new window, remove it, or see a
  warning when its folder is missing.
- The `[workbench] show_welcome_on_startup` setting persists the startup
  preference, with a checkbox on the Welcome page.

### Changed

- Open File and Open Folder now live on the Welcome page instead of the empty
  editor pane. New File and Command Palette remain on the empty pane.
- The Welcome tab stays open when a file or folder is opened, appears first in
  the tab strip, and has a normal close button.
- The Welcome page uses two columns on wide windows and stacks into one
  scrollable column on narrow windows.

## [1.1.4] - 2026-11-22

### Changed

- The integrated terminal opens at half the editor height and draws a visible
  drag handle with a wider grab band. Its resize range keeps tabs and code
  visible, and it stays inside the editor area so it never covers the activity
  rail or explorer.
- The local `hero-editor/` design reference is no longer tracked in Git.

### Fixed

- The terminal panel no longer collapses to its minimum height on the frame
  after it opens or is resized.

## [1.1.3] - 2026-11-22

### Fixed

- Launch no longer stalls with "not responding" in large workspaces. The file
  watcher now follows the explorer's ignore rules and watches only visible
  directories, instead of registering a recursive watch for every directory in
  `target/`, `node_modules/` and other ignored trees.
- Recursive watching is capped at 2,048 directories so an unusually large
  workspace cannot block the first frame. Expanding a directory registers it on
  demand, and directories created after startup are watched automatically.

### Changed

- The Linux, Windows and macOS icon sets now use the orange Tavryne mark.

## [1.1.2] - 2026-11-22

### Changed

- The desktop window now matches the Obsidian hero reference: borderless
  titlebar with traffic lights, a fixed activity rail, a 172px explorer, the
  reference tab strip, breadcrumbs, minimap, status bar and icon set.
- JetBrains Mono is embedded for all editor chrome. Obsidian is the default
  theme for fresh configurations, with 11.5px editor text, 1.7 line height,
  current-line highlighting off and 10px terminal text.
- Session restore and command-line paths open incrementally after the first
  frame is painted instead of blocking window creation.

### Fixed

- Large documents no longer stall the UI thread: syntax highlighting is
  skipped above 1.5M characters, autosave above 1.5M characters, and automatic
  watcher reloads above 2 MB. Explicit save and manual reopen still work.
- The window can be moved, double-click maximized, and resized from every edge
  and corner without a native titlebar.

## [1.1.1] - 2026-11-21

### Fixed

- Renaming an open file now keeps the tab attached to the new path on macOS
  and on systems where the workspace path contains symlinks.
- CodeRun rejects a custom output path that resolves to the source file
  through a symlink.
- The file tree, search replacement, git status and file watcher accept
  equivalent canonical path spellings such as `/var` and `/private/var` on
  macOS or extended-length paths on Windows.

## [1.1.0] - 2026-11-21

CodeRun is now installed from its latest published GitHub release, and the
editor gains a one-click Run button for the active file.

### Added

- Automatic CodeRun installation from the latest GitHub release. The bundled
  installer selects the archive for the current OS and CPU, verifies its
  SHA-256 checksum against `SHA256SUMS`, checks the compatibility floor, and
  replaces the managed copy atomically. It never clones the repository,
  downloads source archives, or runs a remote installation script.
- A ▶ **Run** button in the breadcrumb bar. It saves the active file, opens the
  bottom terminal, and runs `coderun "<absolute path>"` in a real PTY. Output,
  errors and standard input stay in the terminal; **Run → Stop** and
  `Shift+F5` terminate the run.
- `Ctrl+J` as an alternative shortcut for toggling the bottom terminal panel,
  alongside `` Ctrl+` ``.
- CodeRun status in Settings and the status bar, including the installed
  version, executable path, installation errors, and an **Install or Update
  CodeRun…** action in both Settings and the Run menu.
- `auto_install` in `[tools.coderun]` to disable first-run installation.
- A managed `coderun` discovery source: after `PATH`, the editor reads a
  `coderun.path` pointer, then a copy beside the executable.
- Installer tests covering platform and architecture selection, checksum
  verification, atomic replacement, PATH registration, pointer files, paths
  with spaces, and independent-install protection.

### Changed

- Autosave is now enabled by default. Saved files are written after the
  configured idle delay (`files.auto_save_delay_ms`, one second by default);
  untitled buffers are never written. Disable it in **Settings → Files** or
  with `auto_save = false` in `[files]`.
- Debian packages install CodeRun system-wide from `postinst`; AppImage,
  tarball, macOS and portable Windows builds install it in user mode on first
  launch. A failed download never fails package installation or startup.
- Windows installers place `coderun.ps1` and `coderun.cmd` in `{app}\bin`
  alongside `tavrynecode.cmd`, and both commands are registered on `PATH`.
- An independent `coderun` earlier on `PATH` is preferred and never
  overwritten. The managed copy is separate.
- Settings now report whether CodeRun is installed, a compiler is missing, or
  the runner is unavailable.

### Fixed

- Run actions quote absolute file paths and the configured shell correctly,
  including paths with spaces and apostrophes.
- Repeated Run clicks reuse the terminal instead of starting overlapping
  processes, and a missing CodeRun reports an actionable error instead of
  failing silently.

### Security

- CodeRun archives are accepted only with a matching SHA-256 checksum from the
  same release.
- No remote installation scripts are executed.
- CodeRun remains independently usable with `coderun <file>` from any
  terminal.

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

[1.3.1]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.3.1
[1.3.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.3.0
[1.2.1]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.2.1
[1.2.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.2.0
[1.1.5]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.5
[1.1.4]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.4
[1.1.3]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.3
[1.1.2]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.2
[1.1.1]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.1
[1.1.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.1.0
[1.0.1]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.0.1
[1.0.0]: https://github.com/pjprogrammers/tavrynecode/releases/tag/v1.0.0
