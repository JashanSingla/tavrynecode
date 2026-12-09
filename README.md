<!-- Made from README.flux by FluxCode (fluxcode --flux-to-md README.flux README.md). Edit README.flux, not this file. -->

# FluxCode

**English** · [Bahasa Indonesia](README.id.md) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Discussions](https://github.com/MuaraAI/FluxCode/discussions)

Native GPU-rendered code editor in Rust (GPUI) for Windows, macOS, and Linux.
Single executable with built-in AI agents, WizTree disk analysis, and zero telemetry.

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
| **Live RAM Optimizer** | Trims idle agent working sets and applies EcoQoS on Windows |
| **Agent Lifecycle** | Isolated Job Object, close-to-tray while active, zero zombie processes on exit |
| **WizTree Disk Analyzer** | Built-in Rust treemap (`Ctrl+Shift+Y`) + `@wiztree` AI context in 0-1 tool calls |
| **Multi-Language Terminal** | Multi-tab shell with clickable `file:line:col` error jumps across 15+ languages |
| **Non-Text & Game Files** | Editable Bedrock/Java NBT, LevelDB, SQLite, PDF, Office, ZIP, and Hex |
| **Git, Projects & WSL2** | Commit graph, incoming fetch, 11 built-in project manifests, fast WSL2 helper |
| **VS Code Extensions** | Almost all VS Code extensions supported (icons, themes, AI, and more); report extension bugs in [Issues](https://github.com/MuaraAI/FluxCode/issues) |
| **Privacy & Keys** | VS Code layout and shortcuts, zero telemetry |

## Benchmark

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/benchmark-dark.svg">
  <img src="assets/benchmarks/benchmark-light.svg" width="100%" alt="Windows benchmark bars for FluxCode, Zed and VS Code. Values and test dates are in the table below.">
</picture>

We ran all three Windows x64 editors on the same PC on 9 Dec 2026 and report the median of five launches per editor. The PC had a Ryzen 5 7535HS, 12 logical cores, 15 GiB of RAM (rounded), and Windows 11 build 26200 on the Balanced power plan. This benchmark is maintained by the FluxCode project.

We used the vendor packages for [FluxCode pre.6 ZIP](https://github.com/MuaraAI/FluxCode/releases/download/v0.0.1-pre.6/FluxCode-v0.0.1-pre.6-windows-x64.zip), [Zed 1.31.0 installer](https://github.com/zed-industries/zed/releases/download/v1.31.0/Zed-x86_64.exe), and [VS Code 1.150.0 ZIP](https://update.code.visualstudio.com/1.150.0/win32-x64-archive/stable). We matched the downloads against their published SHA-256 values and verified the Windows signatures on Zed and VS Code. [Zed terms](https://zed.dev/terms/zed) · [VS Code license](https://code.visualstudio.com/license)

| Metric (lower is better) | FluxCode | Zed 1.31.0 | VS Code 1.150.0 |
| --- | --- | --- | --- |
| Launch to window | 229 ms | 340 ms | 356 ms |
| Idle RAM (Task Manager) | 1.5 MiB | 68.5 MiB | 879.0 MiB |
| Reserved memory | 106.1 MiB | 116.3 MiB | 1,336.9 MiB |
| Idle CPU (% of 1 core) | 0.05% | 1.87% | 5.11% |
| Processes | 1 | 1 | 9 |
| Size on disk | 22.1 MiB | 267.6 MiB | 960.6 MiB |

Median total working set, including shared pages, was 3.2 MiB for FluxCode, 170.1 MiB for Zed, and 1,541.2 MiB for VS Code.

A separate [FluxCode workspace run](tools/bench/windows-pre.6-workspace.json) used a locally built pre.6 executable and a checkout with 1,911 tracked files. Its medians were 226 ms to first window, 7.5 MiB private working set, 15.5 MiB total working set, and 117.8 MiB private bytes.

Each launch used a fresh profile with no folder open, no user extensions, and update checks and telemetry disabled in the editor settings. The app order rotated each round and Windows managed the filesystem cache. The same Windows timer measured each launch through the first visible titled window owned by the process. The metric stops at window appearance. Editor readiness is a separate measurement. Memory was sampled about 9 seconds after launch and CPU over the next 30 seconds as a share of one logical core. Resource measurements cover processes running the editor executable.

Idle RAM is the private working set, the physical memory exclusive to a process. Total working set includes shared pages. Reserved memory is private bytes, the committed private memory that can include pages outside RAM. Disk size covers the FluxCode executable or the Zed and VS Code installation folders.

The [raw comparison](tools/bench/windows-2026-12-09-comparison.json) contains all 15 samples, the launch order, and each executable's SHA-256. Close the editors before running the [PowerShell script](tools/bench/bench.ps1). Set `$fluxExe`, `$zedExe`, and `$codeExe` to the Windows x64 executables from the linked releases. The chart script calculates medians from the raw file.

```powershell
./tools/bench/bench.ps1 -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-comparison.json"
python tools/bench/chart.py "$env:TEMP/fluxcode-comparison.json"
```

Earlier measurements are retained in the [November archive](tools/bench/results.json) and [local FluxCode no-folder run](tools/bench/windows-pre.6-empty.json). The November VS Code value estimated workbench readiness and the old FluxCode 10 ms graphic value came from a [manual override](tools/bench/manual.json). The table and graphics use the raw first-window timings from the new comparison.

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-dark.svg">
  <img src="assets/benchmarks/advantages-light.svg" width="100%" alt="Comparison cards for performance, built-in tools, extension support and privacy.">
</picture>

See the [benchmark](#benchmark) for the test dates and how launch and idle memory were measured.

| Feature | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Engine | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Launch / Idle RAM | 229 ms / 1.5 MiB | 340 ms / 68.5 MiB | 356 ms / 879.0 MiB |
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
