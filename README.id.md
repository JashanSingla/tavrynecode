<!-- Made from README.flux by FluxCode (fluxcode --flux-to-md README.flux README.id.md). Edit README.flux, not this file. -->

# FluxCode

[English](README.md) · **Bahasa Indonesia** · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Diskusi](https://github.com/MuaraAI/FluxCode/discussions)

Editor kode native berbasis Rust (GPUI) yang dirender GPU untuk Windows, macOS, dan Linux.
Satu file executable dengan agent AI bawaan, penganalisis disk WizTree, dan nol telemetri.

[![Pre-release](https://img.shields.io/github/v/release/MuaraAI/FluxCode?include_prereleases&display_name=tag&label=pre-release)](https://github.com/MuaraAI/FluxCode/releases)
[![Last commit](https://img.shields.io/github/last-commit/MuaraAI/FluxCode?label=last%20commit)](https://github.com/MuaraAI/FluxCode/commits/main)
[![Build](https://img.shields.io/github/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/MuaraAI/FluxCode/actions/workflows/build.yml)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue)](LICENSE)

<a href="assets/screenshots/agent-workspace.png"><img src="assets/screenshots/hero.id.jpg" width="100%" alt="Workspace agent FluxCode: daftar chat di kiri, percakapan di tengah, dan diff file di kanan."></a>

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

## Benchmark

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/benchmark-dark.svg">
  <img src="assets/benchmarks/benchmark-light.svg" width="100%" alt="Grafik benchmark Windows untuk FluxCode, Zed, dan VS Code. Angka dan tanggal uji ada di tabel di bawah.">
</picture>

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

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-id-dark.svg">
  <img src="assets/benchmarks/advantages-id-light.svg" width="100%" alt="Kartu perbandingan performa, fitur bawaan, dukungan ekstensi, dan privasi.">
</picture>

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

## Unduh

Pre-release terbaru: [Releases](https://github.com/MuaraAI/FluxCode/releases) (rilis pre-release berversi dari `main`, update 1-klik di aplikasi).

| Platform | Paket | Pemasangan |
| --- | --- | --- |
| Windows (x64) | `...-windows-x64-setup.exe` | Jalankan installer (per-user, tanpa admin) |
| Windows Portable | `...-windows-x64.zip` | Ekstrak lalu jalankan `FluxCode.exe` |
| macOS (preview) | `...-macos-universal.dmg` | Tarik ke Applications (**Open Anyway** sekali) |
| Linux (x64, Vulkan) | `...-linux-x64.tar.gz` | Ekstrak lalu jalankan `./install.sh` |

## Pintasan

| Aksi | Tombol | Aksi | Tombol |
| --- | --- | --- | --- |
| Panel Agent AI | `Ctrl+L` | Command Palette | `Ctrl+Shift+P` / `F1` |
| Force Send (Agent) | `Ctrl+Enter` | Cari File / Baris | `Ctrl+P` / `Ctrl+G` |
| Disk Usage (WizTree) | `Ctrl+Shift+Y` | Cari di Semua File | `Ctrl+Shift+F` |
| Terminal / Tab Baru | ``Ctrl+` `` / ``Ctrl+Shift+` `` | Jalankan File / Stop | `F5` / `Shift+F5` |
| Sidebar / Panel | `Ctrl+B` / `Ctrl+J` | Pengaturan / Tema | `Ctrl+,` / `Ctrl+K Ctrl+T` |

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
