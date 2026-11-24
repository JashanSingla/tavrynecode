# FluxCode → Tavryne Code parity tracker

Local working document. **Never push, publish or open a PR from this file or this
repository without an explicit instruction from the human.**

Last updated: 2026-11-24

Release: **v1.5.3** was published on 2026-11-24. The release workflow passed,
all platform assets are under 50 MB, and `README.md`/`INSTALL.md` point at the
published files.

## How to read this

- **Done** — implemented in Tavryne Code in pure Rust/egui, with tests where the
  behaviour can be tested without a display.
- **Partial** — the main path works, but the reference has more depth or more
  cases.
- **Missing** — no equivalent yet.
- The percentages are an honest estimate per area, not lines-of-code parity.
  Overall parity is roughly **79–81%** by feature area; the remaining work is
  concentrated in agent workflows, build systems and language coverage.

## Snapshot

| Area | Status | Estimate | Notes |
| --- | --- | --- | --- |
| Workbench shell, activity bar, sidebars, tabs, panel, status bar | Done | 96% | Any view can be docked left or right; the window icon and title-bar mark come from `assets/icons`; multi-root workspaces are still missing. |
| Editor engine, multi-cursor, selections, indent, brackets | Done | 92% | Native buffer/editor; multi-cursor and bracket pairing present. |
| Syntax highlighting | Partial | 35% | 16 hand-written languages vs roughly 200 in the reference. |
| Command palette, quick open, go-to-line | Done | 95% | Uses the single command registry. |
| Explorer, file operations, drag/drop, context menus | Done | 90% | Single workspace root. |
| Project-wide search/replace, streaming results | Done | 92% | Git-aware ignore option, reference-style file groups with inline match counts. |
| Source control UI and operations | Done | 92% | Commit/smart commit, Commit & Push, Commit & Sync, amend, stage/unstage all, discard, conflicts, graph, incoming, ignore, Remove Git. |
| Git history graph and blame | Done | 90% | Graph, branch/tag decorations, incoming section, diff view. |
| Terminal | Partial | 88% | Real PTY with tabs, split, scrollback and selection; OSC 7 (plus Linux `/proc`) working-directory tracking shown in the header; Ctrl/Cmd-click file, compiler and URL links; Python/venv badge in the header; failure cards with Python-specific hints, framework/toolchain advice and **Run fix**; copyable OSC 7 snippets for common shells. History and completion stay shell-native. |
| Run view and CodeRun integration | Partial | 50% | CodeRun discovery/execution and diagnostics. Project manifests, task runners and FluxCompile are missing. |
| Copilot ghost text | Done | 95% | Official Copilot language server over stdio, status bar setup, settings and Tab/Escape. |
| ACP agent client, chats, streaming | Done | 85% | ACP over stdio, permissions, token saver, usage row, chats/dock/full workspace. |
| Agent accounts, worktrees and install | Partial | 45% | Backend helpers exist (`tavryne-agent::worktree`, catalog); accounts are wired, per-agent worktrees are not, and missing agents cannot be downloaded in-app. |
| Agent model/effort/mode pickers, usage panel, message editing | Missing | 20% | Access level and token saver are wired; model/effort/mode lists, full usage panel and “edit sent message and restart” are not. |
| Agent browser MCP | Missing | 0% | `chrome-devtools-mcp` integration not started; `AgentSettings.browser` is stored but unused. |
| Agent workspace overview/context | Partial | 80% | A bounded 14k-character overview (manifest kinds, README excerpt, folder layout, file map, language counts, Git state, open tabs) is sent once per workspace signature; the composer **Workspace** chip toggles it. Single root only; the Run Python line is not included yet. |
| Agent per-turn diffs and rollback | Partial | 30% | Diffs render inside the transcript; no right-hand file review column or one-click undo. |
| Extensions marketplace / VSIX / VSX themes | Done | 88% | Marketplace sidebar, full-page detail with metadata and README, install/remove, VSX themes. Extension JavaScript still does not run, matching the reference. |
| Live Share | Done | 90% | Host/join/leave, invite codes, encrypted transport, OT, relay, participants, document sync. |
| Remote workspace | Done | 82% | Connect, browse, stage, open and save back. |
| Flux documents | Done | 90% | Parser, Markdown/HTML renderers, preview/source, flowcharts, callouts, columns, video, TOC. |
| Markdown preview | Done | 90% | GFM rendering and local images. |
| Viewer (binary/archive/database/Office) | Partial | 78% | Binary, archives, media, Office and SQLite. Other database formats are not covered. |
| Themes, animated backgrounds, liquid glass | Done | 95% | Ten built-in palettes (Midnight, Obsidian, Cream, Mono, Oxblood, Muara, Muara Dark, Sky, Light, Ocean), a floating status-bar picker with previews and notes, cross-faded theme changes, 12 scenes, live five-column scene picker, glass style, PNG/JPEG/WebP background pictures with visibility and glass controls. |
| Settings, keybindings, portable mode | Done | 96% | Full-workbench surface with nine pages plus Updates; card rows with On/Off pills, background controls, instruction files, GitHub/Copilot actions, shell integration and update install/retry; TOML keybindings. |
| GitHub account, pull requests, Actions | Done | 85% | Token/CLI login, PR create/open, workflow runs, asynchronous actions. |
| Worktrees | Done | 85% | Manager, modal, command and SCM entry; agent-specific worktrees still pending. |
| What’s New and updates | Done | 88% | Changelog modal, first-launch/upgrade tracking, update check/install. |
| i18n | Partial | 55% | English, French and Malay. Indonesian (shipped by the reference) is missing. |
| CLI, single instance, platform integration | Partial | 65% | Paths, portable mode, run-with, log filter. No single-instance forwarding, `--flux-to-md`, or memory trimmer. |

## Recently completed (this pass)

- Reference shell pass: FluxDark warm ivory/ochre palette, sans-serif chrome
  metrics (titlebar 34, rail 40, sidebar header 35, tree rows 20/11.5, tabs 35,
  status 24), monospace retained for editor/diff/terminal.
- Command palette and quick open share one 600px floating panel 38px from the
  top, with `>` command and `:` line modes, key chips and file icons.
- Settings is a full-workbench surface: 220px rail with 30px rows and an accent
  left bar, nine pages in reference order, 860px content cap, auto-apply on
  close, and a live five-column background picker.
- Any view can be docked on the right: activity-bar context menu moves views,
  the right dock has its own width, close and move-left header actions.
- Extensions detail replaces the central editor surface with a full-page
  header, metadata table and rendered README.
- Agent workspace uses the reference’s three rounded cards (260px chats, 300px
  changes, 10px gutters) and hides side columns on narrow viewports.
- Agent workspace overview/context: a bounded project description (manifest
  kinds, README excerpt, folder layout, file map, language counts, Git state and
  open tabs) is prepended to the prompt only when the workspace signature
  changes. New chats, agent restarts and workspace switches force a resend; the
  transcript still shows only the user text. The composer has a **Workspace**
  chip to leave the overview out.
- Agent workspace-context tests cover manifest detection, README/layout/file
  map, Git state and signature changes, the size guard and tab labels. The app
  (109), UI (47) and terminal (51) suites pass.
- Terminal shell-integration snippets now include a Windows PowerShell 5.1-safe
  OSC 7 prompt using `[char]27` instead of `` `e ``; bash, zsh and fish are
  unchanged.
- Welcome, breadcrumbs, tabs, terminal header, status bar and dialog chrome
  retuned to the reference screenshots.
- Source control now matches the reference’s commit flow:
  - Smart commit: when nothing is staged, every change is staged before the
    commit.
  - `Commit & Push` and `Commit & Sync` from the split commit menu and the
    Source Control header menu.
  - `Commit (Amend)` entry that sets amend and commits in one action.
  - “Commit All” label when the commit will stage everything.
- New Git actions in `tavryne-filesystem`:
  - `GitAction::RemoveRepository` deletes the `.git` directory but keeps the
    working files, behind a confirmation prompt.
  - `GitAction::Ignore(String)` appends a deduplicated pattern to `.gitignore`.
  - Untracked-file summary in Source Control when there are more than 200
    untracked files, with per-folder **Ignore** buttons.
- Command palette gained Source Control commands: Stage All, Unstage All,
  Commit, Commit (Amend), Commit & Push, Commit & Sync, Fetch, Pull, Push and
  Sync, with a new **Source Control** category.
- Tests: filesystem Git suite now covers smart commit, `.gitignore` updates and
  repository removal; app-level smart-commit test added. All 27 Git tests and
  the focused app tests pass.

- Branding uses only `assets/icons/tavryne-512.png`: the window icon, the
  16px title-bar mark beside the wordmark, the 72px hero on Welcome and the
  empty editor pane, and the About modal/settings page. Nothing brand-related is
  drawn from scratch anymore.
- Settings → Editor, Files, Search, Terminal, Tools, CodeRun, Updates and
  Session were converted to the bordered-card layout: 13px title, 11.5px muted
  description, right-aligned control, hairline separators, 760px cap. Steppers,
  On/Off pills, font/line-ending pickers and the CodeRun status row are wired to
  the existing draft settings.
- The global Settings surface now covers the reference’s nine pages plus
  Updates: Appearance theme cards, language pills, background picture/visibility
  and glass; Editor whitespace dots, folding, cursor padding, scroll past end and
  a CodeRun install/update card; WSL helper; Linux/Windows shell integration;
  AI agents access, idle shutdown, dock, edit-following, GitHub and Copilot
  sign-in/install controls; instruction-file Open/Create rows; every shortcut;
  update status/progress/errors with retry, release-notes link and What’s New.
- The theme system now ships the reference palette family (Cream, Mono, Oxblood,
  Muara, Muara Dark, Sky plus Midnight, Obsidian, Light and Ocean), each with a
  one-line note. Settings shows miniature editor previews with an Active badge,
  the status-bar theme button opens a floating picker with thumbnails and notes,
  and palette changes cross-fade over 280 ms instead of snapping. Background
  pictures accept PNG, JPEG and WebP; the loader sniffs the format from bytes.
- New settings are backed by real behaviour: whitespace marks, fold arrows and
  hidden lines, viewport cursor padding and scroll-past-end, translucent editor
  over a scene or picture, persisted agent dock, agent idle shutdown,
  workspace/user instruction prompts, per-user desktop entries on Linux and
  Explorer verbs on Windows. The WSL helper preference persists, but WSL
  folders are still read through the share on this build.
- `TAVRYNE_OPEN_SETTINGS=<page>` opens Settings on a specific page on the first
  frame (for screenshot review); Check for Updates lands on the Updates page.
- Agent workspace columns drag-resize between 200 and 520px with a 420px centre
  minimum; the chats and changes widths persist in `AgentUi`. A user message can
  be opened in the composer for editing, and transcripts render inline code and
  numbered lists.
- Search results use 22px file groups (chevron, icon, name, relative folder,
  count) and 20px match rows with a 38px line-number gutter; collapse state is
  remembered per folder.
- `TAVRYNE_SCREENSHOT=path.png` captures one frame and exits, so the shell can
  be inspected on Wayland hosts whose compositor refuses screenshots.

## Next queue

Ordered roughly by user-visible impact.

1. **Agent accounts and worktrees**
   - Add an optional environment map to `AcpClient::spawn`.
   - Resolve the signed-in account for the selected agent family and pass
     `CLAUDE_CONFIG_DIR` / `XDG_DATA_HOME`.
   - Agent menu: account switcher, signed-in indicator, add/remove account.
   - Restart the agent when the account or worktree changes.
   - Offer “New worktree for this chat” and open the agent in it.
2. **Agent install and model controls**
   - Download missing ACP agents into the managed folder.
   - Model, effort, mode and permission pickers above the composer.
   - Full usage panel with reset windows and credit requests.
   - Edit a sent message and restart the answer from it.
   - Web search/read sources shown as clickable links.
3. **Agent browser**
   - Integrate `chrome-devtools-mcp` with a dedicated profile and settings.
   - Extend the workspace overview with multi-root folders and the Run Python
     line.
4. **Agent review surface**
   - Right-hand changed-files column in the full agent workspace.
   - Per-turn diff review and one-click rollback.
5. **Build systems and Run view**
   - Project manifests: Paper plugins, Bedrock add-ons, Gradle, Maven, Node,
     Rust, Python, Go, C/C++ (CMake/Make), .NET.
   - Task discovery, project names, tool checks, FluxCompile-style Gradle
     folding and compiler-error navigation.
6. **Terminal depth**
   - Done: modifier-click file/URL/compiler links (OSC 8 and scanned text),
     OSC 7 `/proc` working-directory tracking, header path, cwd inheritance for
     new tabs, a Python/venv version badge, Python-specific failure hints
     (missing modules, name/syntax/type/key/value/recursion/Unicode/Tk errors)
     and framework/toolchain advice (Django migrations, uvicorn ASGI, Go
     modules, C/C++ headers and linkers, Java packages and entry class, NuGet,
     Cargo) with **Run fix**. The tab menu can copy an OSC 7 snippet for bash,
     zsh, fish and PowerShell.
   - Remaining: no known gaps in the current terminal pass; history and
     completion intentionally stay shell-native.
7. **Language coverage**
   - Expand syntax highlighting well beyond the current 16 languages. Prefer a
     data-driven grammar table or a pure-Rust tree-sitter approach that keeps
     the 50 MB binary ceiling in mind.
8. **Workbench depth**
   - Multi-root workspaces and drag-a-folder-to-add.
9. **Platform polish**
   - Single-instance forwarding.
   - `--flux-to-md` and language selection for Flux documents.
   - Idle memory trimming similar to the reference.
   - Indonesian dictionary.
10. **Release checks**
    - Keep the release binary under 50 MB.
    - Run only one Cargo process at a time; prefer `cargo check -p <crate>` and
      focused tests.
    - Re-run the crate test suites touched by each change.

## Rules for this port

- Pure Rust + egui/eframe only. No web runtime and no JavaScript UI.
- `crates/app` stays UI-agnostic; the egui shell renders state and emits
  `AppRequest`/actions.
- Do not copy GPL assets, fonts, images or code from the reference; write
  independent implementations.
- Never `git push`, publish, open pull requests or add remotes.
- Do not leave `todo!()`/`unimplemented!()` or `unsafe` in first-party crates.
