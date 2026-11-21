# Syntax assets

Syntax definitions are embedded in the binary through `syntect` and
`two-face`; nothing is downloaded at runtime.

- `two_face::syntax::extra_newlines()` supplies the curated grammars for the
  16 supported languages.
- `syntect` is built with `default-features = false, features =
  ["default-fancy"]`, which selects the pure-Rust `regex-fancy` engine. The
  Oniguruma C backend is intentionally not used.
- Grammars are parsed once behind a `OnceLock` and shared read-only.

This directory is reserved for grammars that are not available in `two-face`.
If one is added:

1. Confirm its license and record it in `docs/dependencies.md`.
2. Embed it with `include_str!` rather than reading from disk at runtime.
3. Add a highlighting test and a benchmark case.
4. Keep newline handling consistent with `extra_newlines()`.
