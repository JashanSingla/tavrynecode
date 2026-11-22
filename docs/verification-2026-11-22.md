# Verification checklist — 2026-11-22

Fast-update build: Obsidian hero layout plus code-level fixes for the desktop
"not responding" reports. Everything below is manual and should be done on a
real desktop session (X11 or Wayland), using the packaged `.deb`, not only the
debug binary.

## 1. Packaged launch (the original bug)

- [ ] Build the `.deb` and install it with `sudo apt install ./tavrynecode_*.deb`.
- [ ] Launch from the application menu, not a terminal, with a session that
      restores a workspace containing at least 50 files.
- [ ] The window appears immediately with the titlebar, status bar and empty
      editor surface painted.
- [ ] The window never gets the desktop "not responding" grey-out or a
      "force quit" dialog during restore.
- [ ] Tabs and explorer entries appear progressively over the next few frames.
- [ ] Repeat 5 times cold-starting; note any launch that takes longer than
      roughly one second before the first frame.

## 2. Deferred startup behaviour

- [ ] `tavrynecode <folder>` paints the window first, then opens the folder.
- [ ] `tavrynecode file1 file2 file3` opens all files, one per frame, and ends
      focused in the editor.
- [ ] `tavrynecode --run file` still opens the file and starts CodeRun after
      the queued session/paths finish.
- [ ] A path that no longer exists produces a notification instead of blocking
      startup.
- [ ] Closing the window during restore does not panic or leave a lock file.

## 3. Large-file guards

- [ ] Open a file over 1.5M characters: it loads, but syntax highlighting is
      plain text and there is no autosave stall while typing.
- [ ] Explicit save on that large file still works and clears the dirty dot.
- [ ] Modify a clean open file over 2 MB on disk: the watcher skips the
      automatic reload (no multi-second freeze); reopening picks up changes.
- [ ] Edit a normal file, wait for the autosave delay, confirm it saves and the
      tab does not flicker.
- [ ] Type continuously in a large file for 30 seconds and confirm the caret
      and scrolling stay responsive.

## 4. Visual parity with `hero-editor/hero-editor.png`

- [ ] Window inner size is 1180×600; the reference editor surface is
      1180×600 inside its 8px marketing frame.
- [ ] Titlebar: traffic lights, centered document title, NATIVE badge, border
      colour and height match the reference.
- [ ] Statusbar, activity rail, explorer width (172px), tab strip, breadcrumbs,
      code area and minimap are in the same order and proportions.
- [ ] Icons match the 24-unit/1.7-stroke set in `hero-editor/icons.svg`.
- [ ] Typography: JetBrains Mono everywhere in the chrome, editor 11.5px with
      1.7 line height, terminal 10px, no fallback glyphs.
- [ ] Obsidian palette matches `hero-editor/tokens.json`; no stale Midnight
      colours leak into the hero layout.
- [ ] Compare side by side at 100% zoom and at 2× scale (HiDPI).

## 5. Window chrome

- [ ] Drag the titlebar to move the window.
- [ ] Double-click the titlebar to maximize and restore.
- [ ] Resize from all four edges and all four corners; minimum size is
      680×420 and the layout does not clip below that.
- [ ] Maximize/unmaximize keeps the titlebar and rail correctly aligned.
- [ ] No native titlebar or menu bar is visible.

## 6. Feature smoke test (nothing regressed by the layout rewrite)

- [ ] Explorer: expand/collapse folders, open files, new file/folder, rename,
      delete, reveal in file manager.
- [ ] Search: query, case/word toggles, open a result, replace.
- [ ] Git: branch name in the status bar, changed-file list, stage/unstage,
      diff view.
- [ ] Tabs: open, switch, reorder if supported, close, reopen closed tab,
      split panes.
- [ ] Editor: typing, selection, undo/redo, find bar overlay position,
      go-to-line, command palette, format document.
- [x] Terminal: open, resize, type, scroll, copy/paste, selection colours.
- [ ] CodeRun: run a small file, stop it, check the dedicated Run terminal.
- [ ] Settings: open from the rail and palette; changing theme to Midnight and
      back to Obsidian updates the whole chrome.
- [ ] Notifications appear and dismiss correctly.

## 7. Configuration and defaults

- [ ] Fresh config (no `~/.config/tavrynecode/settings.toml`): theme is
      Obsidian, editor font 11.5, current-line highlight off, terminal font 10.
- [ ] Existing config with `theme = "midnight"` still loads Midnight.
- [ ] Existing config with the old default theme name still resolves without
      an error notification.
- [ ] `themes/obsidian.toml` loads with no warnings in the log.

## 8. Build and test gate

```sh
cargo fmt --all --check
cargo check --workspace
cargo test --workspace
cargo build --release
```

- [ ] All four commands pass.
- [ ] Release binary starts and renders the hero layout.
- [ ] No new warnings in the build output.

## 9. Log review after the session

- [ ] `RUST_LOG=debug tavrynecode` shows no repeated watcher errors, theme
      load failures, or session restore failures.
- [ ] No panics in the journal (`journalctl --user -b | grep -i tavryne`).
- [ ] Startup timing in the log shows the first frame before file opens.

## 10. Clone Git Repository and Walkthroughs

Welcome now has a real Clone Git Repository workflow and clickable
walkthroughs; both use ordinary editor tabs and commands.

Clone:

- [ ] Welcome shows `Clone Git Repository…` under Start. It is not disabled
      and never says "coming soon".
- [ ] The URL prompt accepts HTTPS, SSH, SCP-like (`git@host:user/repo.git`)
      and local paths. Empty URLs and URLs starting with `-` are rejected
      before Git runs.
- [ ] Confirming the URL opens the native folder picker. Cancelling the picker
      leaves the URL prompt open so the destination can be chosen again.
- [ ] A running clone shows a non-dismissible progress card on Welcome with the
      repository URL and destination folder.
- [ ] On success the cloned folder becomes the workspace and the clone card
      disappears.
- [ ] On failure the card shows Git's error with Retry and Dismiss. Retry
      reopens the prompt with the same URL; Dismiss hides the card.
- [ ] Cloning into an occupied name uses `repo-1`, `repo-2`, and so on instead
      of overwriting the existing folder.
- [ ] A clone started from the command palette behaves the same as the Welcome
      row.

Walkthroughs:

- [ ] Welcome shows five clickable guide cards with progress (`Not started`,
      `n of m steps`, or `Complete`); no card says "coming soon".
- [ ] Clicking a card opens one Walkthroughs tab and selects that guide.
      Opening a different guide reuses the same tab.
- [ ] The guide picker, Previous/Next, Mark Step Complete, Reset Guide and
      per-step action buttons all work.
- [ ] Every action button runs the real command (for example Open Command
      Palette opens the palette and Open Folder opens the folder picker).
- [ ] Progress survives switching guides and closing/reopening the
      Walkthroughs tab for the lifetime of the window.
- [ ] The Walkthroughs tab closes with its `×`, the Close button, `Primary+W`
      or Close Other Tabs, and the shell reveals another tab.
- [ ] `Walkthroughs` and `Clone Git Repository…` both appear in the command
      palette.

Headless smoke (2026-11-22, debug build, X11 via Xvfb):

- [x] Welcome renders the Clone row, walkthrough progress and no "coming
      soon" labels.
- [x] Walkthrough cards open the singleton tab; guide selection, completion,
      progress and Previous/Next were exercised.
- [x] Open Command Palette ran from a walkthrough step.
- [x] Command palette found and focused Walkthroughs.
- [x] The Walkthroughs tab closed and revealed Welcome.
- [ ] The native folder picker could not complete under Xvfb because no
      desktop portal is running; the clone prompt itself rendered correctly.
      The local-repository clone path is covered by automated tests in
      `tavryne-filesystem` and `tavryne-app`.

## Notes

- Terminal smoke (2026-11-22) was run on the debug build under X11: open,
  resize, type, scrollback, selection copy/paste, Ctrl+C, Tab completion,
  Escape in `vi`, New Terminal across tabs, tab overflow and exited-session
  restart all passed.
- The startup work is intentionally incremental: the first frame paints, then
  the workspace opens, then one file per frame, then command-line paths, then
  the optional CodeRun launch.
- Large-document limits live in `crates/app/src/tab.rs`
  (`MAX_HIGHLIGHT_CHARS`) and `crates/app/src/application.rs`
  (`MAX_AUTOSAVE_CHARS`, `MAX_SYNC_RELOAD_BYTES`).
- If "not responding" still appears, capture the desktop's wait time, the
  session file (`~/.local/share/tavrynecode/session.json` or the portable
  equivalent), and the number of restored files before changing code.
