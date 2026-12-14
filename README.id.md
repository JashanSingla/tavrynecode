<!-- Made from README.flux by FluxCode (fluxcode --flux-to-md README.flux README.id.md). Edit README.flux, not this file. -->

# FluxCode

[English](README.md) · **Bahasa Indonesia** · [Website](https://fluxcode.muaraai.com/?lang=id) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Diskusi](https://github.com/MuaraAI/FluxCode/discussions)

FluxCode adalah editor kode native yang ringan dengan agen AI coding untuk Windows, macOS, dan Linux. Tulis kode, serahkan tugas ke agen, dan periksa file yang diubahnya di satu workspace.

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
| **Penghemat RAM Agen** | Di Windows, mengurangi RAM yang ditempati agen saat menunggu dan mengaktifkan mode hemat daya sambil menjaga sesi tetap terbuka |
| **Lifecycle Agent** | Isolasi Job Object, tutup ke tray saat aktif, nol proses zombie saat keluar |
| **WizTree Disk Analyzer** | Treemap Rust bawaan (`Ctrl+Shift+Y`) + konteks AI `@wiztree` dalam 0-1 tool call |
| **Terminal Multibahasa** | Multi-tab dengan klik error `file:baris:kolom` lintas 15+ bahasa |
| **File Non-Teks & Game** | Edit NBT Bedrock/Java, LevelDB, SQLite, PDF, Office, ZIP, dan Hex |
| **Git, Proyek & WSL2** | Grafik commit, cek incoming, 11 manifest proyek bawaan, helper disk cepat WSL2 |
| **Ekstensi VS Code** | Hampir semua ekstensi VS Code didukung (ikon, tema, AI, dan lainnya); laporkan bug ekstensi di [Issues](https://github.com/MuaraAI/FluxCode/issues) |
| **Privasi & Pintasan** | Tata letak dan shortcut VS Code, nol telemetri |

## Agen AI coding

Buka panel agen dengan `Ctrl+L`, pilih penyedia seperti Codex, Claude, OpenCode, Gemini, atau GitHub Copilot, lalu beri tugas coding. Periksa perubahan per file dan batalkan satu giliran agen bila perlu.

- **Penghemat RAM Agen** mengembalikan sebagian RAM ke Windows saat agen menunggu. Windows menjalankan proses agen dalam mode hemat daya sampai agen kembali bekerja.
- **Hemat Token** meminta agen menjawab lebih singkat, menampilkan bagian kode yang berubah, dan membatasi keluaran perintah. Opsi ringkas otomatis membantu mengelola percakapan panjang saat mendekati batas konteks. Penghematan bergantung pada model dan tugas.

## Benchmark

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/benchmark-dark.svg">
  <img src="assets/benchmarks/benchmark-light.svg" width="100%" alt="Grafik benchmark Windows untuk FluxCode, Zed, dan VS Code. Angka dan tanggal uji ada di tabel di bawah.">
</picture>

Kami mengukur waktu sampai **isi file teks kecil yang sama terlihat di setiap editor**. Di PC Windows 11 pengujian, isi file tampil dalam **340 ms** di FluxCode, **488 ms** di Zed, dan **2.490 ms** di VS Code. Angka ini median, yaitu hasil tengah dari lima kali buka per editor.

| Metrik (makin rendah makin baik) | FluxCode | Zed 1.31.0 | VS Code 1.150.0 |
| --- | --- | --- | --- |
| Waktu sampai isi file tampil | 340 ms | 488 ms | 2.490 ms |
| RAM saat editor diam | 3,2 MiB | 170,1 MiB | 1.541,2 MiB |
| Memori privat yang dicadangkan | 106,1 MiB | 116,3 MiB | 1.336,9 MiB |
| CPU saat idle (% dari satu core) | 0,05% | 1,87% | 5,11% |
| Jumlah proses editor | 1 | 1 | 9 |
| Ruang di penyimpanan | 22,1 MiB | 267,6 MiB | 960,6 MiB |

**Cara baca angka RAM.** Baris RAM menghitung seluruh memori fisik yang ditempati editor saat diam, termasuk memori yang dipakai bersama Windows atau proses lain. Memori privat yang dicadangkan bisa berada di RAM atau di disk. Ukuran penyimpanan dihitung dari file program FluxCode serta folder instalasi Zed dan VS Code.

**Cara kami menguji.** Kedua tes dijalankan pada 9 Des 2026 di PC Ryzen 5 7535HS dengan RAM 15 GiB dan Windows 11 build 26200. Tiap editor memakai profil baru tanpa ekstensi pengguna atau agen AI aktif. File teks buatan skrip disetujui di profil uji. Windows Graphics Capture mengambil gambar dari jendela editor dan mencari dua pola dari isi file dan memastikan keduanya tetap terlihat selama setidaknya 100 ms. Angka yang dicatat berasal dari tangkapan pertama saat kedua pola terlihat. Untuk tes saat diam, editor dibuka tanpa file atau folder dan RAM diukur sekitar sembilan detik setelah peluncuran.

**Ulangi pengujian.** Tutup ketiga editor. Biarkan desktop terbuka dan jendela uji terlihat. Isi `$fluxExe`, `$zedExe`, dan `$codeExe` dengan path executable resmi Windows x64. [ZIP FluxCode pre.6](https://github.com/MuaraAI/FluxCode/releases/download/v0.0.1-pre.6/FluxCode-v0.0.1-pre.6-windows-x64.zip) · [Installer Zed 1.31.0](https://github.com/zed-industries/zed/releases/download/v1.31.0/Zed-x86_64.exe) · [ZIP VS Code 1.150.0](https://update.code.visualstudio.com/1.150.0/win32-x64-archive/stable)

```powershell
python -m pip install Pillow windows-capture==2.0.1
./tools/bench/bench.ps1 -Rendered -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-rendered.json"
./tools/bench/bench.ps1 -FluxExe $fluxExe -ZedExe $zedExe -CodeExe $codeExe `
  -BuildCommit a3a10604a7b89b6afa7cd1a4b7c3cdba4c3ef0b5 -Runs 5 -Out "$env:TEMP/fluxcode-idle.json"
python tools/bench/chart.py "$env:TEMP/fluxcode-idle.json" "$env:TEMP/fluxcode-rendered.json"
```

[Data mentah waktu buka file](tools/bench/windows-2026-12-09-rendered.json) · [Data mentah saat diam](tools/bench/windows-2026-12-09-comparison.json) · [Skrip tangkapan layar](tools/bench/render_probe.py) · [FluxCode dengan folder sumber terbuka](tools/bench/windows-pre.6-workspace.json)

Kami mencocokkan checksum paket unduhan dan memverifikasi tanda tangan Windows pada Zed dan VS Code. SHA-256 masing-masing executable ada di data mentah. [Ketentuan Zed](https://zed.dev/terms/zed) · [Lisensi VS Code](https://code.visualstudio.com/license)

## FluxCode vs Zed vs VS Code

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/benchmarks/advantages-id-dark.svg">
  <img src="assets/benchmarks/advantages-id-light.svg" width="100%" alt="Kartu perbandingan performa, fitur bawaan, dukungan ekstensi, dan privasi.">
</picture>

Tanggal pengujian dan cara mengukur waktu buka serta RAM idle ada di bagian [benchmark](#benchmark).

| Fitur | FluxCode | Zed | VS Code |
| --- | --- | --- | --- |
| Teknologi | Rust + GPUI | Rust + GPUI | TypeScript + Electron |
| Buka / RAM Idle | 340 ms / 3,2 MiB | 488 ms / 170,1 MiB | 2.490 ms / 1.541,2 MiB |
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
| Nix (x86_64-linux) | `nix run github:MuaraAI/FluxCode` | Menjalankan rilis prebuilt yang sudah di-patch untuk Nix |

Build Linux dibuat di runner Ubuntu 22.04 dan butuh glibc 2.35 atau lebih baru. `packaging/linux/appimage.sh` mengubah binary rilis jadi AppImage; rilis belum menyertakannya. Salinan AppImage atau Nix tidak bisa update sendiri: FluxCode menampilkan link ke rilis baru. Flake ini mengunci satu rilis (sekarang `v0.0.1-pre.17`) dan diperbarui manual. Di distro selain NixOS, build Nix mungkin tidak menemukan driver Vulkan.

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
