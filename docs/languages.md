# Languages

Tavryne Code highlights 16 languages with embedded Syntect definitions. The
grammars ship with the binary; no language server, Node.js package or network
download is required.

| Language | Extensions |
| --- | --- |
| Rust | `.rs` |
| C | `.c`, `.h` |
| C++ | `.cc`, `.cpp`, `.cxx`, `.c++`, `.hpp`, `.hh`, `.hxx` |
| Python | `.py`, `.pyw`, `.pyi` |
| Java | `.java` |
| JavaScript | `.js`, `.mjs`, `.cjs`, `.jsx` |
| TypeScript | `.ts`, `.tsx`, `.mts`, `.cts` |
| HTML | `.html`, `.htm`, `.xhtml` |
| CSS | `.css`, `.scss`, `.less` |
| JSON | `.json`, `.jsonc` |
| TOML | `.toml` |
| YAML | `.yaml`, `.yml` |
| Markdown | `.md`, `.markdown`, `.mdown`, `.mkd` |
| Bash | `.sh`, `.bash`, `.zsh`, `.fish`, `.ksh` |
| SQL | `.sql` |
| R | `.r` |

Unknown extensions open as plain text. Language detection is case-insensitive.

## Semantic highlighting

The highlighter emits `TokenSpan { start, end, kind }` values with **byte**
offsets within each line. Kinds are semantic (`Keyword`, `String`,
`Function`, `Number`, `Comment`, `Type`, `Constant`, `Variable`, `Operator`,
`Punctuation`, `Attribute`, `Tag`, `Macro`, `Lifetime`, `Plain`) rather than
fixed colours. Themes map kinds to colours, so switching themes is instant.

The highlighter keeps parse state per line and re-parses incrementally from
the first dirty line. A 5,000-line Rust file is a benchmark case; see
`benches/syntax.rs`.

## Indentation

Each language has an indentation profile in `tavryne-indent`. Brace-based
languages indent after `{`, `[` or `(`, dedent before a matching closer, and
keep comments and strings from triggering indentation. Python and YAML use
colon-based rules. `.editorconfig` files are honoured per directory.

## Formatting coverage

Native formatting is available for JSON, TOML, YAML, Markdown and CSS/SCSS.
Rust, C, C++, Python, JavaScript and TypeScript can use optional external
adapters. Highlighting and formatting are independent: a language can be
highlighted even when no formatter is installed.

## Adding a language

1. Add a `Language` variant, extension mapping, label and id in
   `crates/syntax/src/language.rs`.
2. Add an indentation profile in `crates/tavryne-indent`.
3. Confirm the grammar is present in `two-face`; otherwise embed it in
   `assets/syntax/`.
4. Add detection and highlighting tests.
5. Update this table and the README.
