# Dependencies

Tavryne Code keeps its dependency surface small and prefers pure-Rust crates.
Versions are pinned once in the workspace manifest; crates inherit them with
`workspace = true`.

## Runtime dependencies

| Crate | Used by | Purpose | Notes |
| --- | --- | --- | --- |
| `ropey` | buffer | Rope text storage | Pure Rust |
| `serde`, `serde_json`, `toml` | config, theme, formatter, app | Serialization | `serde_json` enables `preserve_order` so JSON keys keep their order |
| `thiserror` | all engines | Typed errors | Pure Rust |
| `log`, `env_logger` | app, UI, binary | Logging | Replaces `tracing` to keep the dependency tree small |
| `regex` | editor, filesystem, syntax | Search and tokenisation | Pure Rust engine |
| `ignore` | filesystem | Gitignore-aware walking | `require_git(false)` makes `.gitignore` work outside a repository |
| `notify` | filesystem | File watching | OS-native notification APIs |
| `crossbeam-channel` | app, filesystem, terminal | Bounded/unbounded queues | Pure Rust |
| `smallvec` | editor | Small cursor collections | Pure Rust |
| `memchr` | filesystem | Fast line/byte scanning | Pure Rust |
| `unicode-width`, `unicode-segmentation` | editor, UI | Grapheme and column math | Pure Rust |
| `syntect` | syntax | Syntax definitions | `default-fancy` = pure-Rust `regex-fancy`, no Oniguruma |
| `two-face` | syntax | Extra grammars | `syntect-fancy`, pure Rust |
| `portable-pty` | terminal | PTY creation | Wraps OS PTY APIs |
| `alacritty_terminal` | terminal | Terminal emulation | Pure Rust; `default-features = false` avoids unnecessary backends |
| `clap` | binary | CLI parsing | Derive feature |
| `directories` | config | Platform config directories | Pure Rust |
| `arboard` | UI | System clipboard | Native clipboard APIs |
| `rfd` | UI | Native file dialogs | GTK / XDG portal on Linux, native dialogs elsewhere |
| `egui`, `eframe` | UI | Immediate-mode GUI and window | Pinned to 0.32.3 for Rust 1.85 MSRV |
| `log`, `env_logger` | binary | Runtime diagnostics | Logs to stderr and `<config>/logs/tavryne.log` |

## Development dependencies

| Crate | Purpose |
| --- | --- |
| `tempfile` | Hermetic filesystem tests |
| `criterion` | Benchmarks under `benches/` |
| `insta` | Snapshot tests for formatter output |
| `egui_kittest` | Headless egui widget tests |

## Native dependencies

The project is Rust-first, not "no native libraries". The following native
components are deliberate and documented:

| Component | Why it is native | Mitigation |
| --- | --- | --- |
| GPU drivers, OpenGL/Vulkan | Rendering | `glow` default; `wgpu` optional |
| `winit` / `glutin` / Wayland / X11 | Window creation and input | Provided by `eframe` |
| Clipboard | OS clipboard | Isolated in `tavryne-ui` |
| File dialogs | Native UX | Isolated in `tavryne-ui`; no file mutation |
| PTY | Shell integration | `portable-pty`; terminal starts lazily |
| File watching | OS notifications | `notify`; failures degrade to manual refresh |

`libfreetype` is not required by the current stack. Linux builds need
X11/Wayland/OpenGL development headers; see the README.

## Optional external executables

These are never required for editing:

- `coderun` for run/compile/clean.
- `rustfmt`, `clang-format`, `black`, `prettier` for external formatting.
- The user's shell for the integrated terminal.

Missing executables produce typed, non-fatal errors such as
`FormatError::ExternalUnavailable` or a CodeRun "not found" notification.

## Version policy

- `egui`/`eframe` 0.32.3 is pinned because it supports Rust 1.85. Do not
  upgrade without checking MSRV and running the UI tests.
- `syntect` must keep `default-features = false` with `default-fancy` so the
  Oniguruma C backend is not pulled in.
- `two-face` must keep `default-features = false, features = ["syntect-fancy"]`.
- Adding a dependency requires updating this file and passing
  `cargo deny check licenses`.
