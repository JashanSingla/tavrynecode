# Formatting

Formatting is a first-party Rust engine in `tavryne-formatter`. It never
depends on the terminal or the UI, and it works on character offsets that
match the buffer and editor.

## Native formatters

| Language | Behaviour |
| --- | --- |
| JSON | Parses with `serde_json`, re-indents, keeps object key order, preserves trailing newline option |
| TOML | Validates with `toml`, then formats line by line; preserves comments and key order |
| YAML | Conservative indentation normalisation; block scalars are left intact |
| Markdown | Normalises heading/list spacing, collapses blank runs, leaves fenced code untouched |
| CSS / SCSS | Token-based formatting with indentation and spacing |

Invalid input is rejected before any change is produced. For example, invalid
JSON returns `FormatError::Syntax` instead of mangled output.

## External adapters

The engine can delegate to installed tools:

| Language | Executable |
| --- | --- |
| Rust | `rustfmt` |
| C / C++ | `clang-format` |
| Python | `black` |
| JavaScript / TypeScript | `prettier` |

Adapters are opt-in through settings and return
`FormatError::ExternalUnavailable` when the executable is missing. They are
never downloaded automatically.

## API

```rust
use tavryne_formatter::{FormatEngine, FormatOptions};

let engine = FormatEngine::new();          // native formatters only
let options = FormatOptions::default();

let output = engine.format("json", source, &options)?;
if let Some(edit) = output.edit {
    editor.apply_text_edit(edit, EditKind::Other);
}
```

`FormatOutput` contains the formatted text and a minimal single-replacement
`FormatEdit { start, end, text }`. `start` and `end` are character offsets.
The editor maps every cursor through the edit and records one undo step.

`format_range(language, source, start, end, options)` formats only the selected
fragment for native formatters. External adapters format the whole document,
because a syntactic fragment is not generally valid input for a compiler
formatter.

## Options

| Option | Default | Meaning |
| --- | --- | --- |
| `tab_size` | 4 | Indent width |
| `use_tabs` | false | Indent with tabs instead of spaces |
| `max_width` | 100 | Preferred line width for inline arrays |
| `trailing_newline` | true | End the document with a newline |
| `trim_trailing_whitespace` | true | Remove trailing spaces |

## Format on save

Format-on-save runs synchronously before the file is written, so the bytes on
disk are always the formatted result. Manual formatting runs on a background
worker and is guarded by the document revision: if the user types while the
formatter is running, the stale result is discarded.

## Format preview

`Preview Format` runs the same background formatter but never touches the
document. When the result arrives, a modal shows a unified diff with context
lines and `+N/-N` counts. The preview is applied only after the user chooses
**Apply**, and only if the tab revision still matches the revision that was
formatted. Closing the dialog, switching tabs or editing the document discards
the preview, so a stale diff can never be applied.

## Adding a formatter

1. Implement the `Formatter` trait (`language`, `format`).
2. Register it in `FormatEngine::new` for native formatters, or expose an
   `ExternalFormatter` adapter.
3. Return character offsets from `diff_edit`; do not hand-compute them.
4. Add unit tests for invalid input, idempotence and CRLF preservation.
5. Add a snapshot test if the output shape is non-trivial.
