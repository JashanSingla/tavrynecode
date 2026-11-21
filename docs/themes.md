# Themes

Tavryne themes are TOML files of semantic colour tokens. Widgets ask for
tokens such as `background`, `accent` or `syntax.keyword`; they never hardcode
colours. Switching the active theme only swaps the token table, so the editor
does not re-parse syntax highlighting.

## Built-in themes

| File | Name |
| --- | --- |
| `themes/midnight.toml` | Tavryne Midnight |
| `themes/obsidian.toml` | Tavryne Obsidian |
| `themes/light.toml` | Tavryne Light |
| `themes/ocean.toml` | Tavryne Ocean |

The same themes are compiled into `tavryne-theme`, so a fresh installation
already has all four. Files in the user theme directory override a built-in
theme with the same name.

## Locations

- Portable mode: `portable/themes/*.toml`
- Linux: `~/.config/tavryne-code/themes/*.toml`
- macOS: `~/Library/Application Support/com.tavryne.code/themes/*.toml`
- Windows: `%APPDATA%\Tavryne\Tavryne Code\themes\*.toml`

Drop a file in the directory and restart, or reload settings; theme files are
read at startup and whenever settings reload.

## Format

```toml
[meta]
name = "Tavryne Midnight"
author = "Tavryne"

[colors]
background = "#101114"
sidebar = "#15171B"
editor = "#101114"
panel = "#17191F"
border = "#282B32"
foreground = "#E5E7EB"
muted = "#858B98"
accent = "#9875FF"
accent_secondary = "#6D8DFF"
success = "#65C995"
error = "#F07178"
warning = "#FFCB6B"
info = "#6D8DFF"
selection = "#2C2648"
selection_inactive = "#222032"
cursor = "#9875FF"
line_highlight = "#15161B"
active_line_number = "#E5E7EB"
scrollbar = "#2E3139"
scrollbar_hover = "#3C404A"
tab_active = "#101114"
tab_inactive = "#15171B"
input_background = "#1B1E24"
menu_background = "#1A1C22"
menu_hover = "#252236"
overlay = "#000000A0"
terminal_background = "#17191F"
terminal_foreground = "#E5E7EB"
terminal_cursor = "#9875FF"
terminal_selection = "#2C2648"
terminal_ansi = [
  "#1A1C22", "#F07178", "#65C995", "#FFCB6B",
  "#6D8DFF", "#C792EA", "#89DDEB", "#E5E7EB",
  "#4A4E59", "#FF9CA1", "#9BE8BD", "#FFE099",
  "#93B4FF", "#DDB1F5", "#A9EEF7", "#F5F7FA",
]

[syntax]
keyword = "#C792EA"
string = "#C3E88D"
function = "#82AAFF"
number = "#F78C6C"
comment = "#697080"
type = "#FFCB6B"
constant = "#F78C6C"
variable = "#E5E7EB"
operator = "#89DDEB"
punctuation = "#9A9AAD"
attribute = "#C792EA"
tag = "#F07178"
macro = "#82AAFF"
lifetime = "#FFCB6B"
plain = "#E5E7EB"

[font]
family = "JetBrains Mono, Fira Code, Source Code Pro, monospace"
size = 13.5
line_height = 1.55
ligatures = false
```

Every key is optional; missing values fall back to the default theme. Colours
accept `#RRGGBB` or `#RRGGBBAA` (the leading `#` is optional). `overlay` uses
alpha to dim the editor behind modal dialogs.

## Semantic tokens

- **Surfaces:** `background`, `sidebar`, `editor`, `panel`, `border`.
- **Text:** `foreground`, `muted`, `active_line_number`.
- **Interaction:** `accent`, `accent_secondary`, `selection`,
  `selection_inactive`, `cursor`, `line_highlight`, `scrollbar`,
  `scrollbar_hover`.
- **Status:** `success`, `error`, `warning`, `info`.
- **Chrome:** `tab_active`, `tab_inactive`, `input_background`,
  `menu_background`, `menu_hover`, `overlay`.
- **Terminal:** `terminal_*` and the 16-entry ANSI palette.
- **Syntax:** `keyword`, `string`, `function`, `number`, `comment`, `type`,
  `constant`, `variable`, `operator`, `punctuation`, `attribute`, `tag`,
  `macro`, `lifetime`, `plain`.

## Selecting a theme

Set it in `settings.toml`:

```toml
[appearance]
theme = "midnight"
```

The name is matched case-insensitively. If an exact match is not found, the
application also tries the `Tavryne <name>` form. Unknown names fall back to
the manager default instead of failing startup.

Cycle themes with the command palette or the View menu.
