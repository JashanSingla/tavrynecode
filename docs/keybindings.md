# Keybindings

`primary` is `Cmd` on macOS and `Ctrl` on Linux and Windows. Defaults come from
`tavryne-commands`; `keybindings.toml` adds or overrides them.

## Files and tabs

| Command | Shortcut |
| --- | --- |
| New file | `Primary+N` |
| Open file | `Primary+O` |
| Open folder | `Primary+K`, then `O` |
| Save | `Primary+S` |
| Save as | `Primary+Alt+S` |
| Save all | `Primary+Shift+S` |
| Close tab | `Primary+W` |
| Reopen closed tab | `Primary+Shift+T` |

## Editing

| Command | Shortcut |
| --- | --- |
| Undo | `Primary+Z` |
| Redo | `Primary+Shift+Z` |
| Cut / copy / paste | `Primary+X` / `Primary+C` / `Primary+V` |
| Select all | `Primary+A` |
| Select line | `Primary+L` |
| Add cursor above | `Ctrl+Alt+Up` |
| Add cursor below | `Ctrl+Alt+Down` |
| Toggle comment | `Primary+/` |
| Format document | `Shift+Alt+F` |
| Duplicate line | `Shift+Alt+Down` |
| Delete line | `Ctrl+Shift+K` |
| Move line up / down | `Alt+Up` / `Alt+Down` |
| Indent / outdent | `Ctrl+]` / `Ctrl+[` |
| Toggle word wrap | `Alt+Z` |

## Search and navigation

| Command | Shortcut |
| --- | --- |
| Find | `Primary+F` |
| Replace | `Primary+H` |
| Find in files | `Primary+Shift+F` |
| Go to line | `Primary+G` |
| Command palette | `Primary+Shift+P` |
| Quick open | `Primary+P` |
| Next tab | `Ctrl+Tab` (Windows/Linux), `Cmd+Option+Right` (macOS) |
| Previous tab | `Ctrl+Shift+Tab` (Windows/Linux), `Cmd+Option+Left` (macOS) |

## View

| Command | Shortcut |
| --- | --- |
| Toggle sidebar | `Primary+B` |
| Toggle terminal | `` Ctrl+` `` (any focus) or `Ctrl+J` (when the terminal is not focused) |
| Split editor | `Primary+\` |
| Focus explorer | `Ctrl+Shift+E` |
| Focus source control | `Ctrl+Shift+G` |
| Focus editor | `Ctrl+1` |
| Zoom in / out / reset | `Primary+=` / `Primary+-` / `Primary+0` |
| Settings | `Primary+,` |

## Run and terminal

| Command | Shortcut |
| --- | --- |
| Run file | `Ctrl+F5` |
| Stop run | `Shift+F5` |
| New terminal | `` Ctrl+Shift+` `` |
| Next terminal | `Ctrl+PageDown` |
| Previous terminal | `Ctrl+PageUp` |

## Help and guides

| Command | Shortcut |
| --- | --- |
| Welcome | Unbound; run from the command palette |
| Walkthroughs | Unbound; run from the command palette |
| Clone Git Repository | Unbound; also available on Welcome |
| Keyboard shortcuts | Unbound |
| About | Unbound |

## Editor keys

The editor handles these directly rather than through the keymap:

| Key | Behaviour |
| --- | --- |
| Arrows | Move by character or line |
| `Ctrl`/`Alt` + Left/Right | Move by word |
| `Home` | Smart line start (first non-blank, then column 0) |
| `End` | Line end |
| `Ctrl+Home` / `Ctrl+End` | Document start / end |
| `PageUp` / `PageDown` | Move by page |
| `Shift` + motion | Extend selection |
| `Enter` | New line with auto-indent |
| `Tab` / `Shift+Tab` | Insert indentation / outdent |
| `Backspace` / `Delete` | Delete by character or word with modifiers |
| `Escape` | Close overlay, cancel a chord, return focus to the editor |

## Terminal focus

When the terminal has focus, `Ctrl+letter` combinations go to the shell, so
`Ctrl+C` sends `SIGINT` and `Ctrl+J` sends the shell's line feed. Application
shortcuts use `Ctrl+Shift`, `Alt`, `Cmd`, function keys, `Ctrl+Tab` and
`Ctrl+PageUp/Down`. `` Ctrl+` `` toggles the terminal from any focus; `Ctrl+J`
only toggles it while the terminal is not focused, because it is sent to the
shell otherwise. Selecting terminal text and pressing `Ctrl+C` (or
`Cmd+C`) copies the selection instead of interrupting the shell; with no
selection the same shortcut is sent to the shell. Use `Ctrl+V` (or `Cmd+V`) to
paste.

## Custom bindings

```toml
# <config>/keybindings.toml
"ctrl+shift+p" = "view.command_palette"
"ctrl+k" = "file.open"
"f5" = "run.run_file"
```

Keys are lowercase and joined with `+`; sequences are space-separated, for
example `"ctrl+k ctrl+o"`. An empty string removes a binding. Unknown commands
and invalid chords are logged and skipped rather than preventing startup.

Conflicts are reported in the log with both command ids. The default keymap
deliberately leaves `FocusTerminal` and `RunWithoutDebugging` unbound because
their natural shortcuts collide with editing and terminal input.
