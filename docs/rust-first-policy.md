# Rust-first policy

Tavryne Code is a Rust application, not an Electron application with a Rust
backend. These rules are enforced in review.

1. First-party application code must be Rust.
2. No JavaScript or TypeScript application frontend.
3. No Electron or Chromium runtime.
4. No Python runtime requirement.
5. No Node.js runtime requirement.
6. Prefer Rust crates over C/C++ libraries.
7. Every non-Rust native dependency requires documented justification.
8. Third-party executable integrations must be optional wherever practical.
9. No network dependency for ordinary editing.
10. Track first-party Rust source percentage in CI.

egui/eframe uses a native rendering stack and platform libraries. The goal is
a Rust-first application, not the unrealistic claim that every operating-system
interaction is implemented exclusively in Rust.

## What is permitted

- Operating-system APIs for windows, input, files, processes and PTYs.
- System shells and the user's login environment.
- Optional compilers, interpreters and formatters.
- GPU drivers and platform graphics libraries.
- Optional language servers and CodeRun.

## What is forbidden

- A web frontend or a bundled browser engine.
- Shipping a Node.js or Python runtime to make the editor work.
- Requiring a network connection to open, edit, search or save files.
- Hiding a required external executable behind a core editing feature.

## Measuring purity

Report the following separately rather than relying on a hosting provider's
language percentage:

- First-party `.rs` source lines.
- First-party non-Rust source lines (build scripts, packaging, docs).
- Third-party Rust dependencies.
- Third-party native dependencies.
- External runtime requirements.

A simple local check:

```bash
# First-party Rust lines
find crates -name '*.rs' -print0 | xargs -0 wc -l | tail -1

# First-party non-Rust source (shell, PowerShell, TOML, desktop files)
find . -path ./target -prune -o \
  \( -name '*.sh' -o -name '*.ps1' -o -name '*.toml' -o -name '*.desktop' \) \
  -print | xargs wc -l | tail -1

# Dependency inventory
cargo tree --workspace --edges normal
cargo deny check licenses
```

CI runs `cargo deny check` so a new dependency with an incompatible license or
an unreviewed source fails the build. New native dependencies also require a
row in [`dependencies.md`](dependencies.md).

## Review questions

Before merging a dependency or integration, ask:

- Can this be implemented in first-party Rust without excessive risk?
- Is the crate maintained, and does it support Rust 1.85?
- Does it add a C/C++ toolchain requirement?
- Is it optional? Can the editor work without it?
- Does it require network access at runtime?
- Is the license compatible with MIT distribution?
