<!-- Made from README.flux by FluxCode (fluxcode --flux-to-md README.flux README.md). Edit README.flux, not this file. -->

# FluxCode

**English** · [Bahasa Indonesia](README.id.md) · [Website](https://fluxcode.muaraai.com/) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Discussions](https://github.com/MuaraAI/FluxCode/discussions)

FluxCode is a lightweight native code editor with AI coding agents for Windows, macOS, and Linux. Write code, delegate tasks, and review the files your agent changed in the same workspace.

[![Pre-release](https://img.shields.io/github/v/release/MuaraAI/FluxCode?include_prereleases&display_name=tag&label=pre-release)](https://github.com/MuaraAI/FluxCode/releases)
[![Last commit](https://img.shields.io/github/last-commit/MuaraAI/FluxCode?label=last%20commit)](https://github.com/MuaraAI/FluxCode/commits/main)
[![Build](https://img.shields.io/github/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/MuaraAI/FluxCode/actions/workflows/build.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

<a href="assets/screenshots/agent-workspace.png"><img src="assets/screenshots/hero.jpg" width="100%" alt="FluxCode agent workspace: saved chats on the left, conversation in the center, and file diffs on the right."></a>

## Key Strengths

| Feature | Highlights |
| --- | --- |
| **Speed & Size** | [Windows benchmark](#benchmark) with raw samples and a reproduction command |
| **AI Agents (ACP)** | OpenCode 2, Claude, Codex, Gemini, Copilot; FIFO queue, Force Send (`Ctrl+Enter`), diff/undo |
| **Agent Memory Optimizer** | On Windows, reclaims RAM from idle agents and enables power saving while keeping the session open |
| **Agent Lifecycle** | Isolated Job Object, close-to-tray while active, zero zombie processes on exit |
| **WizTree Disk Analyzer** | Built-in Rust treemap (`Ctrl+Shift+Y`) + `@wiztree` AI context in 0-1 tool calls |
| **Multi-Language Terminal** | Multi-tab shell with clickable `file:line:col` error jumps across 15+ languages |
| **Non-Text & Game Files** | Editable Bedrock/Java NBT, LevelDB, SQLite, PDF, Office, ZIP, and Hex |
| **Git, Projects & WSL2** | Commit graph, incoming fetch, 11 built-in project manifests, fast WSL2 helper |
| **VS Code Extensions** | Almost all VS Code extensions supported (icons, themes, AI, and more); report extension bugs in [Issues](https://github.com/MuaraAI/FluxCode/issues) |
| **Privacy & Keys** | VS Code layout and shortcuts, zero telemetry |

## AI coding agents

Open the agent panel with `Ctrl+L`, choose a provider such as Codex, Claude, OpenCode, Gemini, or GitHub Copilot, and give it a coding task. Review the changes file by file and undo an agent turn when needed.

- **Memory Optimizer** gives Windows back some of the RAM held by idle agent processes. Windows runs those processes in a lower-power mode until work resumes.
- **Token Saver** asks the agent for shorter replies, smaller code diffs, and shorter tool output. Optional automatic compaction manages long chats as they approach the provider's context limit. Savings depend on the model and task.

## Benchmark

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/benchmark-dark.svg">
  <img src="assets/benchmarks/benchmark-light.svg" width="100%" alt="Windows benchmark bars for FluxCode, Zed and VS Code. Values and test dates are in the table below.">
</picture>

We timed how long it took each editor to **show the contents of the same small text file**. On our Windows 11 PC, the file appeared in **340 ms** in FluxCode, **488 ms** in Zed, and **2,490 ms** in VS Code. Each number is the median, or middle result, of five launches.

| Metric (lower is better) | FluxCode | Zed 1.31.0 | VS Code 1.150.0 |
| --- | --- | --- | --- |
| Time to open and display a file | 340 ms | 488 ms | 2,490 ms |
| RAM with no file open | 3.2 MiB | 170.1 MiB | 1,541.2 MiB |
| Private memory set aside | 106.1 MiB | 116.3 MiB | 1,336.9 MiB |
| CPU while idle (% of one core) | 0.05% | 1.87% | 5.11% |
| Editor processes | 1 | 1 | 9 |
| Space on disk | 22.1 MiB | 267.6 MiB | 960.6 MiB |

**What the RAM numbers mean.** The RAM row counts everything the idle editor has in RAM, including memory it shares with Windows or other processes. The memory set aside row counts private committed memory, which Windows can keep in RAM or on disk. Disk size counts FluxCode's executable and the installed Zed and VS Code folders.

**How we tested.** Both tests ran on 9 Dec 2026 on the same Ryzen 5 7535HS PC with 15 GiB RAM and Windows 11 build 26200. Each launch used an isolated profile without user extensions or active AI agents. The render test pretrusted the generated text file in the test profiles. Windows Graphics Capture sampled only the editor window and checked two patterns from the file, with matches across at least 100 ms to confirm the text stayed visible. The time reported is the first matching frame. The idle test opened no file or folder and sampled RAM about nine seconds after launch.

**Repeat the test.** Close the three editors. Use an unlocked desktop and keep the test windows unobstructed. Set `$fluxExe`, `$zedExe`, and `$codeExe` to the official Windows x64 executables. [FluxCode pre.6 ZIP](https://github.com/MuaraAI/FluxCode/releases/download/v0.0.1-pre.6/FluxCode-v0.0.1-pre.6-windows-x64.zip) · [Zed 1.31.0 installer](https://github.com/zed-industries/zed/releases/download/v1.31.0/Zed-x86_64.exe) · [VS Code 1.150.0 ZIP](https://update.code.visualstudio.com/1.150.0/win32-x64-archive/stable)

```powershell
python -m pip install Pillow windows-capture==2.0.1
./tools/bench/bench.ps1 -Rendered -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-rendered.json"
./tools/bench/bench.ps1 -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-idle.json"
python tools/bench/chart.py "$env:TEMP/fluxcode-idle.json" "$env:TEMP/fluxcode-rendered.json"
```

[Raw file-render runs](tools/bench/windows-2026-12-09-rendered.json) · [Raw idle runs](tools/bench/windows-2026-12-09-comparison.json) · [Screen capture probe](tools/bench/render_probe.py) · [FluxCode with a source folder open](tools/bench/windows-pre.6-workspace.json)

We verified the download checksums and the Windows signatures on Zed and VS Code. The raw files include each executable's SHA-256. [Zed terms](https://zed.dev/terms/zed) · [VS Code license](https://code.visualstudio.com/license)

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-dark.svg">
  <img src="assets/benchmarks/advantages-light.svg" width="100%" alt="Comparison cards for performance, built-in tools, extension support and privacy.">
</picture>

See the [benchmark](#benchmark) for the test dates and how launch and idle memory were measured.

| Feature | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Engine | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Launch / Idle RAM | 340 ms / 3.2 MiB | 488 ms / 170.1 MiB | 2,490 ms / 1,541.2 MiB |
| Disk / Processes | 22.1 MiB / 1 | 267.6 MiB / 1 | 960.6 MiB / 9 |
| Telemetry | None | Opt-out | Opt-out |
| AI Agents | ACP, queue, Force Send, EcoQoS, Token Saver | Built-in + ACP | Copilot + extensions |
| Disk Analyzer | Built-in WizTree + `@wiztree` | No | Extensions only |
| Non-Text & NBT | Editable NBT, LevelDB, SQLite, PDF, Office, Hex | Images | Images (+ extensions) |
| LSP / Debugger | Planned / Run only | Yes / Yes | Extensions / Yes |
| Extensions | Almost all VS Code extensions (icons, themes, AI); [report bugs](https://github.com/MuaraAI/FluxCode/issues) | Yes | Largest catalog |
| Remote | WSL2 fast helper | SSH | SSH, Containers, WSL |
| License | GPL-3.0-or-later | GPL-3.0 | MIT / Microsoft |

## Download

Latest pre-release: [Releases](https://github.com/MuaraAI/FluxCode/releases) (versioned pre-release builds from `main`, one-click in-app updates).

| Platform | Package | Install |
| --- | --- | --- |
| Windows (x64) | `...-windows-x64-setup.exe` | Run installer (per-user, no admin) |
| Windows Portable | `...-windows-x64.zip` | Extract and run `FluxCode.exe` |
| macOS (preview) | `...-macos-universal.dmg` | Drag to Applications (**Open Anyway** once) |
| Linux (x64, Vulkan) | `...-linux-x64.tar.gz` | Extract and run `./install.sh` |
| Nix (x86_64-linux) | `nix run github:MuaraAI/FluxCode` | Runs the prebuilt release, patched for Nix |

Linux builds come from an Ubuntu 22.04 runner and need glibc 2.35 or newer. `packaging/linux/appimage.sh` turns a release binary into an AppImage; releases do not ship one yet. An AppImage or Nix copy does not update itself: FluxCode shows a link to the new release instead. The flake pins one release (now `v0.0.1-pre.17`) and is updated by hand. On a distro other than NixOS, the Nix build may not find your Vulkan driver.

## Shortcuts

| Action | Keys | Action | Keys |
| --- | --- | --- | --- |
| AI Agent panel | `Ctrl+L` | Command Palette | `Ctrl+Shift+P` / `F1` |
| Force Send (Agent) | `Ctrl+Enter` | Go to File / Line | `Ctrl+P` / `Ctrl+G` |
| WizTree Disk Usage | `Ctrl+Shift+Y` | Find in Files | `Ctrl+Shift+F` |
| Terminal / New Tab | ``Ctrl+` `` / ``Ctrl+Shift+` `` | Run File / Stop | `F5` / `Shift+F5` |
| Sidebar / Panel | `Ctrl+B` / `Ctrl+J` | Settings / Next Theme | `Ctrl+,` / `Ctrl+K Ctrl+T` |

## Build & Docs

```sh
cargo build --release
cargo test --bin fluxcode
```

| Resource | Link |
| --- | --- |
| Release Notes | [CHANGELOG.md](CHANGELOG.md) |
| 2026-2027 Roadmap | [ROADMAP.md](ROADMAP.md) |
| Contributing & CI | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Flux Format | [docs/flux.md](docs/flux.md) |
| License | [GPL-3.0-or-later](LICENSE) · [Third-Party Notices](THIRD_PARTY_NOTICES.md) |
