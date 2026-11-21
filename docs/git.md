# Git status

Tavryne Code shows the state of changed files without linking a git library and
without ever blocking the UI. Git support is optional: a folder that is not a
repository, or a machine without `git`, simply shows no indicators.

## What is shown

- The sidebar has an Explorer, Search and Git view. The Git view lists every
  changed file with its status letter and opens a file when clicked.
- The explorer marks changed files with a coloured letter:
  `M` modified, `A` added, `U` untracked, `D` deleted, `R` renamed,
  `C` conflicted.
- The status bar shows the state of the active file next to its path.
- Tooltips in the explorer include the full path and a readable state.

Colours come from the active theme (`warning` for modified, `success` for
added/untracked, `error` for deleted/conflicted, `info` for renamed), so custom
themes work without changes.

## How it works

`tavryne-filesystem` runs two read-only commands:

```text
git rev-parse --show-toplevel
git status --porcelain=v1 -z --untracked-files=all --no-renames
```

The workspace may be a subdirectory of the repository; returned paths are
joined to the repository root. The status refresh runs on a background worker
and is debounced for 400 ms after files are created, renamed, deleted or saved,
so a burst of edits produces one git process rather than one per file.

Results are tagged with the repository root. A result for a workspace that has
since been closed or replaced is discarded, exactly like stale search and
formatter results.

## Deliberate limits

- No staging, committing, diffing or branch management. Tavryne is an editor,
  not a git client; use `git` in the integrated terminal for that.
- Renames are reported as add plus delete (`--no-renames`) because rename
  detection is expensive and irrelevant to a status marker.
- `.gitignore` is not interpreted by the editor for status. Git itself decides
  which paths are untracked.
- A missing `git` executable is logged at debug level and is not an error.

The implementation lives in `crates/filesystem/src/git.rs` and has tests for
modified, untracked, deleted, clean and non-repository folders.
