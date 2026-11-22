# Git integration

Tavryne Code is a Git client for everyday edits without linking a Git library
and without ever blocking the UI. Every command runs through the installed
`git` executable on a background worker. Git support is optional: a folder that
is not a repository, or a machine without `git`, simply shows no indicators.

## What is shown

- The Explorer marks changed files and their parent folders with a coloured
  letter: `M` modified, `A` added, `U` untracked, `D` deleted, `R` renamed,
  `C` copied, `!` conflicted. Filename text uses the same colour as its letter,
  so status is readable even where a badge is clipped. Ignored files are muted
  grey with no letter.
- Editor tabs, Open Editors, breadcrumbs, diff titles and the status bar use the
  same colours and letters.
- The Source Control view has a commit message box whose hint names the current
  branch, a full-width split **Commit** button with amend in its menu, and
  collapsible **Changes** and **Staged Changes** sections with counts and
  icon-only actions. Each row can be staged, unstaged, discarded, diffed or
  blamed from its context menu.
- A resizable **Graph** pane at the bottom lists recent commits with branch,
  remote and tag pills. It follows `HEAD` by default; its menu can show every
  branch, refresh, or open the full history. Commit rows jump to history when
  clicked.
- Section titles and file names ellipsize at narrow sidebar widths instead of
  wrapping in the middle of a word; the commit hint shortens and keeps the
  branch in a tooltip when space is tight.
- The status bar shows the branch, upstream divergence, a running operation
  (`Merging`, `Rebasing`, …), the active Git task, conflict/change counts and
  staged/unstaged totals. Clicking the branch opens the branch picker.
- The branch picker lists local branches and supports checkout, create, delete
  and merge. History and blame open in modal views; diffs open side by side.

Colours come from the active theme (`warning` for modified, `success` for
added/untracked/renamed/copied, `error` for deleted/conflicted, `muted` for
ignored), so custom themes work without changes.

## Operations

The Source Control view and its context menus provide:

- initialize a repository and clone a URL;
- stage, unstage, stage all, unstage all and discard changes;
- commit, amend, fetch, pull, push and sync; a branch without an upstream is
  published to `origin` on push or sync;
- checkout, create and delete branches, and merge a branch;
- accept the current, incoming or both sides of a merge conflict;
- view a working-tree or staged diff, commit history and per-line blame.

Discarding a staged rename restores the original path. Untracked files and
added files are removed. Destructive actions are confirmed by the UI before
they run.

## How it works

`tavryne-filesystem` reads machine-readable state rather than parsing
human-readable output:

```text
git rev-parse --show-toplevel
git status --porcelain=v2 -z --branch --untracked-files=all
```

The workspace may be a subdirectory of the repository; returned paths are
joined to the repository root. `GitStatuses` stores the branch, upstream,
ahead/behind counts, in-progress operation and a `GitFileStatus` per path. Each
entry keeps the index and working-tree states separately, because a file can
have both a staged and an unstaged change.

Status refreshes run on a background worker. Filesystem events schedule one
debounced refresh 400 ms later, and a poll catches changes made in an external
terminal or another editor: every second while the folder is not yet a
repository, then every three seconds. Creating `.git` directly in the workspace
is noticed on the next frame. Every operation triggers a refresh when it
finishes. Results are tagged with the repository root; a result for a workspace
that has since been closed or replaced is discarded, exactly like stale search
and formatter results.

## Deliberate limits

- Interactive credential prompts are disabled (`GIT_TERMINAL_PROMPT=0`).
  Authentication uses the system credential helper, SSH keys or an agent.
- Diff views are capped at 4 MiB per side and report binary files instead of
  rendering them.
- Status polling does not pass `--ignored`, because listing every ignored path
  in a large workspace is expensive. The porcelain parser still understands
  ignored records when they are requested.
- A missing `git` executable is logged at debug level and is not an error.

The implementation lives in `crates/filesystem/src/git.rs`; the app schedules
it through `crates/app/src/events.rs` and the UI renders it in
`crates/ui/src/git.rs` and `crates/ui/src/sidebar.rs`.
