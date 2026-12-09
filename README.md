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

Median of five runs per workload on 9 Dec 2026. The PC had a Ryzen 5 7535HS, 12 logical cores, 15 GiB of RAM (rounded), and Windows 11 build 26200. We used a locally compiled x64 GNU release build of [FluxCode v0.0.1-pre.6](https://github.com/MuaraAI/FluxCode/releases/tag/v0.0.1-pre.6), with the Rust 1.100.0 toolchain. The workspace workload opened a checkout of FluxCode with 1,911 tracked files.

The FluxCode column shows the 9 Dec 2026 run with no folder open. The Zed and VS Code columns come from the [10 Nov 2026 run](tools/bench/results.json) on Windows 11 build 26100 with empty profiles.

| Metric (lower is better) | FluxCode | Zed 1.27.0 | VS Code 1.145.2 |
| --- | --- | --- | --- |
| Launch to window | 214 ms | 688 ms | n/a |
| Idle RAM (Task Manager) | 1.5 MiB | 66.2 MiB | 929.2 MiB |
| Reserved memory | 106.1 MiB | 154.2 MiB | 1,315.3 MiB |
| Idle CPU (% of 1 core) | 0.05% | 1.46% | 5.89% |
| Processes | 1 | 2 | 9 |
| Size on disk | 22.9 MiB | 260.6 MiB | 1,043.8 MiB |

With the source folder open, FluxCode took 226 ms to show a window and used 7.5 MiB private working set, 15.5 MiB total working set, and 117.8 MiB private bytes at the median. Total working set without a folder was 3.2 MiB. Both workloads used one editor process and 0.05% of one logical core at idle.

Each launch used a fresh profile, default theme and wallpaper, updates off, and zero user extensions or active AI agents. Windows managed the filesystem cache between launches. The script timed the first visible window with a title from outside the app. Memory was sampled about 9 seconds after launch. CPU covers the next 30 seconds as a share of one logical core. Process measurements cover the editor executable.

Idle RAM is the private working set, the physical memory exclusive to a process. Total working set includes shared pages. Reserved memory is private bytes, the committed private memory that can include pages outside RAM. Disk size covers the FluxCode executable or the Zed and VS Code installation folders.

Raw samples, source commit, and executable SHA-256 are in the [no-folder](tools/bench/windows-pre.6-empty.json) and [workspace](tools/bench/windows-pre.6-workspace.json) results. Run the [PowerShell script](tools/bench/bench.ps1) from a clean checkout, with the build output in a separate directory. Windows release builds use the Windows SDK shader compiler, `fxc.exe`.

```powershell
$target = Join-Path $env:TEMP 'fluxcode-bench-build'
cargo build --locked --release --target-dir $target
$exe = Join-Path $target 'release/fluxcode.exe'
$commit = git rev-parse HEAD
./tools/bench/bench.ps1 -FluxExe $exe -FluxOnly -BuildCommit $commit -Runs 5 -Out "$env:TEMP/fluxcode-empty.json"
./tools/bench/bench.ps1 -FluxExe $exe -FluxOnly -BuildCommit $commit -Runs 5 -Workspace (Get-Location).Path -Out "$env:TEMP/fluxcode-workspace.json"
```

The November dataset records an estimate of about 3 seconds until the VS Code workbench was usable. It has no first-visible-window result for VS Code. The older FluxCode build in that dataset showed its window in a median of 221 ms. The former 10 ms chart label came from a [manual override](tools/bench/manual.json).

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-dark.svg">
  <img src="assets/benchmarks/advantages-light.svg" width="100%" alt="Comparison cards for performance, built-in tools, extension support and privacy.">
</picture>

See the [benchmark](#benchmark) for the test dates and how launch and idle memory were measured.

| Feature | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Engine | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Launch / Idle RAM | 214 ms / 1.5 MiB | 688 ms / 66.2 MiB | n/a / 929.2 MiB |
| Disk / Processes | 22.9 MiB / 1 | 260.6 MiB / 2 | 1,043.8 MiB / 9 |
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
