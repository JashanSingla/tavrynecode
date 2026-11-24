# Project memory — Tavryne Code

This file is the project-level memory for coding agents working in this repository.
Read it before starting work. It records binding rules, architecture decisions and
the current EGUI port effort.

## Hard rules

- **Never `git push`.** Do not add remotes, open pull requests, publish releases or
  run any command that sends commits to a server. Local commits are also left to
  the human unless they explicitly ask for one.
- **Protect the machine.** This PC has limited RAM and crashes under heavy builds.
  Do not run whole-workspace release builds, benchmarks, `cargo clippy --workspace`,
  `cargo test --workspace`, full `cargo build --release`, or multiple heavy Cargo
  commands at the same time.
  - Prefer `cargo check -p <crate>` and `cargo test -p <crate> <filter>`.
  - Never run more than one compilation at a time; subagents must not build
    concurrently in the same target directory.
  - If a change only touches one crate, check that crate first.
- **Subagents** may only use the model `opencode/deepseek-v4.1-flash-free` when the
  user asks for subagents. Keep their scopes disjoint and do not let them build
  in parallel.
- **Do not copy assets with unclear licensing.** The FluxCode reference under
  `~/Desktop/FluxCode` is the user's own GPL project used as a behavioural
  reference for this MIT project; write independent implementations and do not
  copy GPL assets, fonts or images across.

## What this project is

Tavryne Code is a native, Rust-first code editor built with egui/eframe. The
application core (`crates/app`) is UI-agnostic; the egui shell (`crates/ui`) only
renders state and forwards intent through `AppRequest`. Keep that separation.

Current focus: replicating the feature set of FluxCode (the GPUI reference in
`~/Desktop/FluxCode`) inside Tavryne Code with egui, in pure Rust:

- `crates/agent` — ACP agent client, chats, token saver, usage, worktrees.
- `crates/fluxdoc` — `.flux` document parser and Markdown/HTML renderers.
- `crates/ext` — VS Code Marketplace, VSIX installation, VSX themes.
- `crates/collab` — Live Share OT, invite codes, encrypted transport, relay.
- `crates/remote` — remote workspace protocol/client/server.
- `crates/viewer` — read-only binary/archive/database/Office viewers.
- `crates/i18n` — English/French/Malay dictionaries and `tr!`/`trf!` macros.
- `crates/ui` — egui surfaces (agent, extensions, run, fluxdoc view, diff,
  background scenes, live share, preview, viewer).

## Architecture notes

- Never perform filesystem or desktop side effects in `crates/ui`: queue an
  `AppRequest` or call an `Application` method.
- New UI modules must be declared in `crates/ui/src/lib.rs` and wired in
  `crates/ui/src/app.rs`; keep module `show()` functions free of global state.
- Sidebar views live in `SidebarView` (`crates/app/src/state.rs`); activity-rail
  entries are in `crates/ui/src/activity.rs`.
- Commands are defined once in `crates/commands/src/command.rs` (id, title,
  category, description, default keys). Add every new command there and handle it
  in `Application::execute`.
- Settings live in `crates/config/src/settings.rs`; new fields need serde
  defaults, normalization and a control in the Settings modal.
- Avoid new dependencies unless necessary; prefer the existing workspace deps.
- No `unsafe` in first-party crates. No `todo!()`/`unimplemented!()` left behind.

## Build etiquette

```sh
cargo check -p tavryne-ui
cargo test -p tavryne-commands
cargo test -p tavryne-ui some_test_name
```

Run a single Cargo process at a time. If a check starts swapping or the desktop
stutters, stop it and check a smaller crate.
