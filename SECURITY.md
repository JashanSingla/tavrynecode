# Security policy

## Supported versions

| Version | Supported |
| --- | --- |
| `0.1.x` (alpha) | Yes, with best effort |
| Older snapshots | No |

Alpha releases receive fixes on a best-effort basis. Once `0.1.0` is stable,
the latest minor release will receive security fixes.

## Reporting a vulnerability

Please do **not** open a public issue for a security problem.

Email the maintainers at `security@tavryne.dev` with:

- A description of the issue and its impact.
- Steps to reproduce, or a minimal proof of concept.
- The Tavryne version, operating system and renderer (`glow` or `wgpu`).
- Any relevant log output, with secrets removed.

You can expect an acknowledgement within 72 hours and a status update within
seven days. We will coordinate a disclosure date after a fix is available.

## Scope

Tavryne Code is a desktop editor that deliberately starts shells, compilers
and formatters. The following are **not** vulnerabilities by themselves:

- A command that the user explicitly runs in the integrated terminal.
- A formatter or CodeRun executable on `PATH` doing what that executable does.
- Malicious content in a file the user chooses to open, unless it escapes the
  editor's process or corrupts other files.

In scope: path traversal outside the workspace, unsafe handling of untrusted
files, terminal escape-sequence injection into the editor UI, privilege
boundaries, and vulnerabilities in first-party parsing or file-writing code.

## Dependency policy

Dependencies are reviewed with `cargo audit` and `cargo deny`. The project
prefers pure-Rust crates; native dependencies require a documented
justification in [`docs/dependencies.md`](../docs/dependencies.md).
