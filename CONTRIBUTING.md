# Contributing to Tavryne Code

Thanks for helping build a native, Rust-first editor. This guide covers the
development loop and the architectural rules that keep the project honest.

## Before you start

- Read [`docs/architecture.md`](docs/architecture.md) and
  [`docs/rust-first-policy.md`](docs/rust-first-policy.md).
- Check existing issues before opening a large pull request.
- Keep changes focused. A bug fix should not also reformat unrelated modules.

## Development setup

```bash
git clone https://github.com/pjprogrammers/tavrynecode
cd tavrynecode
cargo build
cargo run
```

Rust 1.85+ is required. The workspace uses edition 2024. Linux needs the
X11/Wayland/OpenGL development packages listed in the README.

## Checks

Every pull request must pass:

```bash
cargo fmt --all --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Security workflows additionally run `cargo audit` and `cargo deny check`.

## Architectural rules

1. The UI never mutates files directly. It calls `Application` and handles
   `AppRequest` values such as `OpenFileDialog`, `SaveAsDialog`, clipboard
   writes and URL launches.
2. `tavryne-editor` must not depend on egui or eframe.
3. `tavryne-buffer` must not depend on the UI or the editor.
4. Formatting must work without a terminal.
5. The terminal is independent of CodeRun and starts lazily.
6. Themes expose semantic tokens and never import widgets.
7. Background work (search, replace, formatting, CodeRun discovery) runs on
   detached threads and reports through generation- or revision-tagged events.
   Nothing that can block typing belongs on the UI thread.
8. Prefer Rust implementations over C/C++ libraries. Every non-Rust native
   dependency needs a written justification in
   [`docs/dependencies.md`](docs/dependencies.md).

## Code style

- Run `cargo fmt` before committing; CI enforces it.
- Public items need documentation. Explain *why* a non-obvious choice exists.
- Errors use `thiserror` and carry enough context to identify the file or
  operation that failed.
- Avoid `unwrap()` outside tests. Use `expect()` only for invariants that
  cannot fail.
- New behaviour needs a test. Engine crates use unit tests; cross-crate flows
  use the integration suites under `tests/`.

## Commits and pull requests

- Write imperative, scoped commit subjects, for example
  `editor: keep carets inside the document after undo`.
- Describe the user-visible effect and the tests you ran.
- Include screenshots or recordings for visible UI changes.
- Do not add a dependency without updating `docs/dependencies.md`.

## Reporting bugs

Include the Tavryne version (`tavryne --version`), platform, steps to
reproduce, expected and actual behaviour, and relevant log lines from
`<config>/logs/tavryne.log`. Security issues go through
[`SECURITY.md`](SECURITY.md), not the public issue tracker.
