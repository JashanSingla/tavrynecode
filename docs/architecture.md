# Architecture

Tavryne Code is a layered, toolkit-independent Rust application. The egui
window is a projection of application state, not the place where editing or
file logic lives.

## Layers

```
┌──────────────────────────────────────────────────────────────┐
│ tavryne (binary)      CLI, startup, logging, portable paths  │
├──────────────────────────────────────────────────────────────┤
│ tavryne-ui            egui/eframe widgets and input routing  │
├──────────────────────────────────────────────────────────────┤
│ tavryne-app           tabs, panes, workspace, sessions,      │
│                       commands, background work, requests    │
├──────────────────────────────────────────────────────────────┤
│ editor  syntax  formatter  filesystem  terminal  coderun     │
│ buffer  indent  theme      config      commands              │
└──────────────────────────────────────────────────────────────┘
```

Dependencies point downward only. The UI depends on the application core; the
core depends on the engines. `tavryne-editor` does not depend on egui or
eframe. `tavryne-buffer` depends on neither the UI nor the editor.

## Crates

| Crate | Responsibility |
| --- | --- |
| `tavryne` | Binary entry point, `clap` CLI, logging, startup |
| `tavryne-ui` | eframe shell, menus, panels, editor and terminal widgets |
| `tavryne-app` | Central `Application`: tabs, panes, workspace, search, CodeRun state, sessions |
| `tavryne-editor` | Cursors, selections, motions, editing operations, in-document find |
| `tavryne-buffer` | Ropey document, line endings, undo/redo, atomic saves |
| `tavryne-syntax` | Syntect grammars and semantic `TokenKind` spans |
| `tavryne-indent` | Language profiles, auto-indent, `.editorconfig` |
| `tavryne-formatter` | Native formatters, external adapters, minimal edits |
| `tavryne-filesystem` | File tree, gitignore-aware search, replacement, Git CLI, watcher |
| `tavryne-terminal` | PTY sessions, snapshots, key encoding, selection text |
| `tavryne-theme` | Semantic colour tokens and the theme manager |
| `tavryne-config` | Settings, keybindings, recent files, portable paths |
| `tavryne-commands` | Command registry and default keymap |
| `tavryne-coderun` | CodeRun discovery and validated run plans |

## Data flow

1. **Input.** `tavryne-ui` translates egui events into either a `KeyChord`
   for the command keymap or an editing operation on `Application`.
2. **Editing.** `Application` forwards text operations to `Tab`, which owns an
   `Editor`. The editor mutates a `Document` (Ropey) through undoable
   transactions.
3. **Rendering.** The editor widget asks the active `Tab` for a line snapshot,
   syntax spans and cursors, then paints only the visible lines. It never owns
   a second copy of the document.
4. **Side effects.** File dialogs, clipboard access, URL launching and window
   closing are queued as `AppRequest` values. The UI executes them and reports
   results back through the core.
5. **Background work.** Workspace search, workspace replace, formatting,
   CodeRun discovery and git status run on detached threads. They send
   generation- or revision-tagged `BackgroundEvent` values; stale results are
   discarded.

## Threading model

- **UI thread:** rendering, input, editor mutations, configuration changes.
- **Background workers:** filesystem walks, replacement writes, formatter
  processes, CodeRun discovery. Workers never touch `Application`.
- **Terminal reader threads:** one per PTY session, parsing output into a
  `Term` behind a mutex and signalling a bounded wakeup channel.
- **File watcher:** `notify` runs on its own thread and delivers coalesced
  events through a channel.

The UI polls background results from `Application::tick()`. While the terminal
is visible it polls every 16 ms, while background work is in flight every
40 ms, and otherwise every 200 ms. Repaints follow the same principle: fast
while something is happening, slow when the editor is idle.

## Invariants

- Offsets in the buffer and editor are **character** indices.
- Syntax spans use **byte** offsets within a single line; the UI converts them
  while building a `LayoutJob`.
- A tab appears in at most one pane. `primary_tab` and `secondary_tab` are
  global tab ids, not per-pane duplicates.
- Formatting produces a `FormatEdit` with character offsets; the editor maps
  every cursor through the edit and records one undo step.
- Themes contain semantic tokens, never widget types.
- Terminal snapshots are immutable and safe to read once per frame; the UI
  never locks the terminal's internal `Term`.

## Rendering

`glow` is the default backend for compatibility. `wgpu` is available through
the `wgpu` feature and must be benchmarked per platform before it becomes the
default. The editor is a custom widget: egui has no text-editor engine, so
Tavryne paints its own lines, selections, carets, gutter, scrollbars and
find highlights.

Only visible lines are laid out. Horizontal scrolling is explicit, and vertical
scrolling is logical-line based; wrapped lines are approximated by rendering a
logical line taller when word wrap is enabled.

Each editor pane paints a breadcrumb strip with the workspace-relative path and
the active file's language and git state. The sidebar exposes Explorer, Search
and Git views; none of them own application state.

## Testing strategy

- Unit tests live beside each engine crate.
- Cross-crate suites live under `tests/` and are wired to the owning crate
  through `[[test]]` targets.
- UI tests can use `egui_kittest` without opening a native window.
- Benchmarks live under `benches/` and cover startup, editing, search and
  syntax highlighting.
