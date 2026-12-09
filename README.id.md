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

Ketiga editor Windows x64 diuji di PC yang sama pada 9 Des 2026. Angka di tabel adalah median lima kali peluncuran per editor. PC memakai Ryzen 5 7535HS, 12 logical core, RAM 15 GiB setelah dibulatkan, serta Windows 11 build 26200 dengan mode daya Balanced. Benchmark ini dikelola oleh proyek FluxCode.

Kami memakai paket dari pengembang masing-masing untuk [ZIP FluxCode pre.6](https://github.com/MuaraAI/FluxCode/releases/download/v0.0.1-pre.6/FluxCode-v0.0.1-pre.6-windows-x64.zip), [installer Zed 1.31.0](https://github.com/zed-industries/zed/releases/download/v1.31.0/Zed-x86_64.exe), dan [ZIP VS Code 1.150.0](https://update.code.visualstudio.com/1.150.0/win32-x64-archive/stable). SHA-256 setiap paket dicocokkan dengan nilai yang diterbitkan. Tanda tangan Windows pada Zed dan VS Code juga diverifikasi. [Ketentuan Zed](https://zed.dev/terms/zed) · [Lisensi VS Code](https://code.visualstudio.com/license)

| Metrik (makin rendah makin baik) | FluxCode | Zed 1.31.0 | VS Code 1.150.0 |
| --- | --- | --- | --- |
| Jendela tampil | 229 ms | 340 ms | 356 ms |
| RAM idle (Task Manager) | 1,5 MiB | 68,5 MiB | 879,0 MiB |
| Memori reservasi | 106,1 MiB | 116,3 MiB | 1.336,9 MiB |
| CPU idle (% dari 1 core) | 0,05% | 1,87% | 5,11% |
| Proses | 1 | 1 | 9 |
| Ukuran di disk | 22,1 MiB | 267,6 MiB | 960,6 MiB |

Median *total working set*, termasuk memori bersama, tercatat 3,2 MiB untuk FluxCode, 170,1 MiB untuk Zed, dan 1.541,2 MiB untuk VS Code.

[Uji workspace FluxCode](tools/bench/windows-pre.6-workspace.json) dilakukan terpisah dengan build lokal pre.6 dan checkout berisi 1.911 file yang dilacak Git. Median sampai jendela terlihat adalah 226 ms. Median memorinya 7,5 MiB *private working set*, 15,5 MiB *total working set*, dan 117,8 MiB *private bytes*.

Setiap peluncuran memakai profil baru tanpa folder atau ekstensi pengguna. Pemeriksaan update dan telemetri dimatikan di pengaturan editor. Urutan editor bergilir tiap putaran dan cache file dikelola Windows. Timer Windows yang sama mengukur sejak proses diluncurkan sampai jendela berjudul milik proses itu pertama terlihat. Pengukuran berhenti saat jendela muncul. Waktu hingga editor siap menerima input adalah metrik terpisah. Memori diambil sekitar 9 detik setelah peluncuran, lalu CPU diukur selama 30 detik sebagai persentase satu logical core. Pengukuran resource mencakup proses yang menjalankan executable editor.

RAM idle memakai *private working set*, yaitu memori fisik yang eksklusif untuk proses tersebut. *Total working set* mencakup halaman memori bersama. Memori reservasi memakai *private bytes*, yaitu memori privat yang sudah dikomit, termasuk halaman di luar RAM. Ukuran di disk dihitung dari executable FluxCode atau folder instalasi Zed dan VS Code.

[Data mentah perbandingan](tools/bench/windows-2026-12-09-comparison.json) memuat 15 sampel, urutan peluncuran, dan SHA-256 setiap executable. Tutup ketiga editor sebelum menjalankan [skrip PowerShell](tools/bench/bench.ps1). Isi `$fluxExe`, `$zedExe`, dan `$codeExe` dengan path executable Windows x64 dari tautan rilis di atas. Skrip grafik menghitung median langsung dari file mentah.

```powershell
./tools/bench/bench.ps1 -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-comparison.json"
python tools/bench/chart.py "$env:TEMP/fluxcode-comparison.json"
```

Pengukuran lama tersedia di [arsip November](tools/bench/results.json) dan [uji lokal FluxCode tanpa folder](tools/bench/windows-pre.6-empty.json). Angka VS Code November adalah perkiraan sampai workbench siap, sementara angka 10 ms pada grafik FluxCode lama berasal dari [override manual](tools/bench/manual.json). Tabel dan grafik memakai waktu jendela pertama dari hasil pengujian baru.

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-id-dark.svg">
  <img src="assets/benchmarks/advantages-id-light.svg" width="100%" alt="Kartu perbandingan performa, fitur bawaan, dukungan ekstensi, dan privasi.">
</picture>

Tanggal pengujian dan cara mengukur waktu buka serta RAM idle ada di bagian [benchmark](#benchmark).

| Fitur | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Teknologi | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Buka / RAM Idle | 229 ms / 1,5 MiB | 340 ms / 68,5 MiB | 356 ms / 879,0 MiB |
| Disk / Proses | 22,1 MiB / 1 | 267,6 MiB / 1 | 960,6 MiB / 9 |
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
