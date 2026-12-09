// README.flux: FluxCode's README, written in Flux (docs/flux.flux has the syntax).
//
// Generated into:
//   fluxcode --flux-to-md README.flux README.md    --lang en
//   fluxcode --flux-to-md README.flux README.id.md --lang id

# FluxCode

@en
**English** · [Bahasa Indonesia](README.id.md) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Discussions](https://github.com/MuaraAI/FluxCode/discussions)

Native GPU-rendered code editor in Rust (GPUI) for Windows, macOS, and Linux.
Single executable with built-in AI agents, WizTree disk analysis, and zero telemetry.
@id
[English](README.md) · **Bahasa Indonesia** · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Diskusi](https://github.com/MuaraAI/FluxCode/discussions)

Editor kode native berbasis Rust (GPUI) yang dirender GPU untuk Windows, macOS, dan Linux.
Satu file executable dengan agent AI bawaan, penganalisis disk WizTree, dan nol telemetri.

@all
[![Pre-release](https://img.shields.io/github/v/release/MuaraAI/FluxCode?include_prereleases&display_name=tag&label=pre-release)](https://github.com/MuaraAI/FluxCode/releases)
[![Last commit](https://img.shields.io/github/last-commit/MuaraAI/FluxCode?label=last%20commit)](https://github.com/MuaraAI/FluxCode/commits/main)
[![Build](https://img.shields.io/github/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/MuaraAI/FluxCode/actions/workflows/build.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

@en
@image assets/screenshots/hero.jpg width=100% link=assets/screenshots/agent-workspace.png alt="FluxCode agent workspace: saved chats on the left, conversation in the center, and file diffs on the right."
@id
@image assets/screenshots/hero.id.jpg width=100% link=assets/screenshots/agent-workspace.png alt="Workspace agent FluxCode: daftar chat di kiri, percakapan di tengah, dan diff file di kanan."

@en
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
@id
## Keunggulan Utama

| Fitur | Ringkasan |
| --- | --- |
| **Cepat & Ringan** | [Benchmark Windows](#benchmark) dengan sampel mentah dan perintah untuk mengulang pengujian |
| **Agent AI (ACP)** | OpenCode 2, Claude, Codex, Gemini, Copilot; antrean FIFO, Force Send (`Ctrl+Enter`), diff/undo |
| **Optimasi RAM Live** | Memangkas *working set* agen yang idle dan menerapkan EcoQoS di Windows |
| **Lifecycle Agent** | Isolasi Job Object, tutup ke tray saat aktif, nol proses zombie saat keluar |
| **WizTree Disk Analyzer** | Treemap Rust bawaan (`Ctrl+Shift+Y`) + konteks AI `@wiztree` dalam 0-1 tool call |
| **Terminal Multibahasa** | Multi-tab dengan klik error `file:baris:kolom` lintas 15+ bahasa |
| **File Non-Teks & Game** | Edit NBT Bedrock/Java, LevelDB, SQLite, PDF, Office, ZIP, dan Hex |
| **Git, Proyek & WSL2** | Grafik commit, cek incoming, 11 manifest proyek bawaan, helper disk cepat WSL2 |
| **Ekstensi VS Code** | Hampir semua ekstensi VS Code didukung (ikon, tema, AI, dan lainnya); laporkan bug ekstensi di [Issues](https://github.com/MuaraAI/FluxCode/issues) |
| **Privasi & Pintasan** | Tata letak dan shortcut VS Code, nol telemetri |

@en
## Benchmark

@image assets/benchmarks/benchmark-light.svg dark=assets/benchmarks/benchmark-dark.svg width=100% alt="Windows benchmark bars for FluxCode, Zed and VS Code. Values and test dates are in the table below."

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

@id
## Benchmark

@image assets/benchmarks/benchmark-light.svg dark=assets/benchmarks/benchmark-dark.svg width=100% alt="Grafik benchmark Windows untuk FluxCode, Zed, dan VS Code. Angka dan tanggal uji ada di tabel di bawah."

Median lima kali uji per skenario pada 9 Des 2026. PC memakai Ryzen 5 7535HS, 12 logical core, RAM 15 GiB setelah dibulatkan, dan Windows 11 build 26200. Pengujian memakai build release x64 GNU [FluxCode v0.0.1-pre.6](https://github.com/MuaraAI/FluxCode/releases/tag/v0.0.1-pre.6) yang dikompilasi lokal dengan Rust 1.100.0. Skenario workspace membuka checkout FluxCode dengan 1.911 file yang dilacak Git.

Kolom FluxCode berisi hasil uji 9 Des 2026 tanpa membuka folder. Kolom Zed dan VS Code memakai [hasil uji 10 Nov 2026](tools/bench/results.json) di Windows 11 build 26100 dengan profil kosong.

| Metrik (makin rendah makin baik) | FluxCode | Zed 1.27.0 | VS Code 1.145.2 |
| --- | --- | --- | --- |
| Jendela tampil | 214 ms | 688 ms | n/a |
| RAM idle (Task Manager) | 1,5 MiB | 66,2 MiB | 929,2 MiB |
| Memori reservasi | 106,1 MiB | 154,2 MiB | 1.315,3 MiB |
| CPU idle (% dari 1 core) | 0,05% | 1,46% | 5,89% |
| Proses | 1 | 2 | 9 |
| Ukuran di disk | 22,9 MiB | 260,6 MiB | 1.043,8 MiB |

Dengan folder sumber terbuka, median waktu sampai jendela tampil adalah 226 ms. Median memorinya 7,5 MiB *private working set*, 15,5 MiB *total working set*, dan 117,8 MiB *private bytes*. Tanpa folder, *total working set* tercatat 3,2 MiB. Keduanya memakai satu proses editor dengan CPU idle 0,05% dari satu logical core.

Setiap peluncuran memakai profil baru, tema dan wallpaper bawaan, update nonaktif, tanpa ekstensi pengguna dan tanpa agen AI yang berjalan. Cache sistem file dikelola Windows seperti biasa. Skrip mengukur dari luar aplikasi sampai jendela berjudul pertama terlihat. Memori diambil sekitar 9 detik setelah peluncuran. CPU diukur selama 30 detik berikutnya sebagai persentase satu logical core. Pengukuran proses mencakup executable editor.

RAM idle memakai *private working set*, yaitu memori fisik yang eksklusif untuk proses tersebut. *Total working set* mencakup halaman memori bersama. Memori reservasi memakai *private bytes*, yaitu memori privat yang sudah dikomit, termasuk halaman di luar RAM. Ukuran di disk dihitung dari executable FluxCode atau folder instalasi Zed dan VS Code.

Sampel mentah, commit sumber, dan SHA-256 executable tersedia untuk skenario [tanpa folder](tools/bench/windows-pre.6-empty.json) dan [workspace](tools/bench/windows-pre.6-workspace.json). Jalankan [skrip PowerShell](tools/bench/bench.ps1) dari checkout bersih dan simpan output build di direktori terpisah. Build release di Windows memakai compiler shader `fxc.exe` dari Windows SDK.

```powershell
$target = Join-Path $env:TEMP 'fluxcode-bench-build'
cargo build --locked --release --target-dir $target
$exe = Join-Path $target 'release/fluxcode.exe'
$commit = git rev-parse HEAD
./tools/bench/bench.ps1 -FluxExe $exe -FluxOnly -BuildCommit $commit -Runs 5 -Out "$env:TEMP/fluxcode-empty.json"
./tools/bench/bench.ps1 -FluxExe $exe -FluxOnly -BuildCommit $commit -Runs 5 -Workspace (Get-Location).Path -Out "$env:TEMP/fluxcode-workspace.json"
```

Data November mencatat perkiraan sekitar 3 detik sampai workbench VS Code siap dipakai. Data tersebut tidak memuat waktu sampai jendela pertama VS Code terlihat. Median build FluxCode lama di data itu adalah 221 ms sampai jendela tampil. Angka 10 ms yang dulu tampil berasal dari [override manual pada grafik](tools/bench/manual.json).

@en
## FluxCode vs Zed vs VS Code

@image assets/benchmarks/advantages-light.svg dark=assets/benchmarks/advantages-dark.svg width=100% alt="Comparison cards for performance, built-in tools, extension support and privacy."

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
@id
## FluxCode vs Zed vs VS Code

@image assets/benchmarks/advantages-id-light.svg dark=assets/benchmarks/advantages-id-dark.svg width=100% alt="Kartu perbandingan performa, fitur bawaan, dukungan ekstensi, dan privasi."

Tanggal pengujian dan cara mengukur waktu buka serta RAM idle ada di bagian [benchmark](#benchmark).

| Fitur | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Teknologi | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Buka / RAM Idle | 214 ms / 1,5 MiB | 688 ms / 66,2 MiB | n/a / 929,2 MiB |
| Disk / Proses | 22,9 MiB / 1 | 260,6 MiB / 2 | 1.043,8 MiB / 9 |
| Telemetri | Tidak ada | Opt-out | Opt-out |
| Agent AI | ACP, antrean, Force Send, EcoQoS, Hemat Token | Bawaan + ACP | Copilot + extension |
| Penganalisis Disk | WizTree bawaan + `@wiztree` | Tidak | Hanya extension |
| File Non-Teks & NBT | Edit NBT, LevelDB, SQLite, PDF, Office, Hex | Gambar | Gambar (+ extension) |
| LSP / Debugger | Terjadwal / Run saja | Ya / Ya | Extension / Ya |
| Extension | Hampir semua ekstensi VS Code (ikon, tema, AI); [laporkan bug](https://github.com/MuaraAI/FluxCode/issues) | Ya | Katalog terbesar |
| Remote | Helper cepat WSL2 | SSH | SSH, Container, WSL |
| Lisensi | GPL-3.0-or-later | GPL-3.0 | MIT / Microsoft |

@en
## Download

Latest pre-release: [Releases](https://github.com/MuaraAI/FluxCode/releases) (versioned pre-release builds from `main`, one-click in-app updates).

| Platform | Package | Install |
| --- | --- | --- |
| Windows (x64) | `...-windows-x64-setup.exe` | Run installer (per-user, no admin) |
| Windows Portable | `...-windows-x64.zip` | Extract and run `FluxCode.exe` |
| macOS (preview) | `...-macos-universal.dmg` | Drag to Applications (**Open Anyway** once) |
| Linux (x64, Vulkan) | `...-linux-x64.tar.gz` | Extract and run `./install.sh` |
@id
## Unduh

Pre-release terbaru: [Releases](https://github.com/MuaraAI/FluxCode/releases) (rilis pre-release berversi dari `main`, update 1-klik di aplikasi).

| Platform | Paket | Pemasangan |
| --- | --- | --- |
| Windows (x64) | `...-windows-x64-setup.exe` | Jalankan installer (per-user, tanpa admin) |
| Windows Portable | `...-windows-x64.zip` | Ekstrak lalu jalankan `FluxCode.exe` |
| macOS (preview) | `...-macos-universal.dmg` | Tarik ke Applications (**Open Anyway** sekali) |
| Linux (x64, Vulkan) | `...-linux-x64.tar.gz` | Ekstrak lalu jalankan `./install.sh` |

@en
## Shortcuts

| Action | Keys | Action | Keys |
| --- | --- | --- | --- |
| AI Agent panel | `Ctrl+L` | Command Palette | `Ctrl+Shift+P` / `F1` |
| Force Send (Agent) | `Ctrl+Enter` | Go to File / Line | `Ctrl+P` / `Ctrl+G` |
| WizTree Disk Usage | `Ctrl+Shift+Y` | Find in Files | `Ctrl+Shift+F` |
| Terminal / New Tab | ``Ctrl+` `` / ``Ctrl+Shift+` `` | Run File / Stop | `F5` / `Shift+F5` |
| Sidebar / Panel | `Ctrl+B` / `Ctrl+J` | Settings / Next Theme | `Ctrl+,` / `Ctrl+K Ctrl+T` |
@id
## Pintasan

| Aksi | Tombol | Aksi | Tombol |
| --- | --- | --- | --- |
| Panel Agent AI | `Ctrl+L` | Command Palette | `Ctrl+Shift+P` / `F1` |
| Force Send (Agent) | `Ctrl+Enter` | Cari File / Baris | `Ctrl+P` / `Ctrl+G` |
| Disk Usage (WizTree) | `Ctrl+Shift+Y` | Cari di Semua File | `Ctrl+Shift+F` |
| Terminal / Tab Baru | ``Ctrl+` `` / ``Ctrl+Shift+` `` | Jalankan File / Stop | `F5` / `Shift+F5` |
| Sidebar / Panel | `Ctrl+B` / `Ctrl+J` | Pengaturan / Tema | `Ctrl+,` / `Ctrl+K Ctrl+T` |

@en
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
@id
## Build & Dokumen

```sh
cargo build --release
cargo test --bin fluxcode
```

| Sumber | Tautan |
| --- | --- |
| Catatan Rilis | [CHANGELOG.md](CHANGELOG.md) |
| Roadmap 2026-2027 | [ROADMAP.md](ROADMAP.md) |
| Kontribusi & CI | [CONTRIBUTING.md](CONTRIBUTING.md) |
| Format Flux | [docs/flux.id.md](docs/flux.id.md) |
| Lisensi | [GPL-3.0-or-later](LICENSE) · [Pemberitahuan Pihak Ketiga](THIRD_PARTY_NOTICES.md) |
