# Contributing (documentation index)

The canonical contributor guide is [`../CONTRIBUTING.md`](../CONTRIBUTING.md).
This page summarises the parts that matter while working inside the
documentation.

## Documentation rules

- Prefer short, concrete sentences over marketing language.
- Document behaviour that exists in the code, not planned behaviour. Use
  `plan.md` for roadmap items.
- Every command in a document should be runnable from a clean checkout.
- Link to source paths with relative links.
- Update the README and the relevant guide when a user-visible default
  changes.

## Keeping docs honest

The following files are easy to let drift:

| Document | Source of truth |
| --- | --- |
| `keybindings.md` | `crates/commands/src/command.rs` |
| `themes.md` | `crates/theme/src/theme.rs` |
| `languages.md` | `crates/syntax/src/language.rs` |
| `formatting.md` | `crates/formatter/src/engine.rs` |
| `coderun.md` | `crates/coderun/src/run.rs` |
| `portability.md` | `crates/config/src/paths.rs` |
| `dependencies.md` | workspace `Cargo.toml` files |

When changing a default, update the table in the same pull request.

## Building the docs

The documentation is plain Markdown. No static site generator is required.
Check links manually or with your editor's link checker; CI checks that the
workspace builds, not that prose is perfect.

## Review checklist

- [ ] The change is described in the pull request.
- [ ] `cargo fmt --all --check` passes.
- [ ] `cargo clippy --workspace --all-targets -- -D warnings` passes.
- [ ] `cargo test --workspace` passes.
- [ ] New user-visible behaviour is documented.
- [ ] New dependencies are justified in `dependencies.md`.
- [ ] No file mutations were added to the UI layer.
