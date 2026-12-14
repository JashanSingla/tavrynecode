// README.flux: FluxCode's README, written in Flux (docs/flux.flux has the syntax).
//
// Generated into:
//   fluxcode --flux-to-md README.flux README.md    --lang en
//   fluxcode --flux-to-md README.flux README.id.md --lang id

# FluxCode

@en
**English** · [Bahasa Indonesia](README.id.md) · [Website](https://fluxcode.muaraai.com/) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Discussions](https://github.com/MuaraAI/FluxCode/discussions)

FluxCode is a lightweight native code editor with AI coding agents for Windows, macOS, and Linux. Write code, delegate tasks, and review the files your agent changed in the same workspace.
@id
[English](README.md) · **Bahasa Indonesia** · [Website](https://fluxcode.muaraai.com/?lang=id) · [Changelog](CHANGELOG.md) · [Roadmap](ROADMAP.md) · [Diskusi](https://github.com/MuaraAI/FluxCode/discussions)

FluxCode adalah editor kode native yang ringan dengan agen AI coding untuk Windows, macOS, dan Linux. Tulis kode, serahkan tugas ke agen, dan periksa file yang diubahnya di satu workspace.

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
| **Agent Memory Optimizer** | On Windows, reclaims RAM from idle agents and enables power saving while keeping the session open |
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
| **Penghemat RAM Agen** | Di Windows, mengurangi RAM yang ditempati agen saat menunggu dan mengaktifkan mode hemat daya sambil menjaga sesi tetap terbuka |
| **Lifecycle Agent** | Isolasi Job Object, tutup ke tray saat aktif, nol proses zombie saat keluar |
| **WizTree Disk Analyzer** | Treemap Rust bawaan (`Ctrl+Shift+Y`) + konteks AI `@wiztree` dalam 0-1 tool call |
| **Terminal Multibahasa** | Multi-tab dengan klik error `file:baris:kolom` lintas 15+ bahasa |
| **File Non-Teks & Game** | Edit NBT Bedrock/Java, LevelDB, SQLite, PDF, Office, ZIP, dan Hex |
| **Git, Proyek & WSL2** | Grafik commit, cek incoming, 11 manifest proyek bawaan, helper disk cepat WSL2 |
| **Ekstensi VS Code** | Hampir semua ekstensi VS Code didukung (ikon, tema, AI, dan lainnya); laporkan bug ekstensi di [Issues](https://github.com/MuaraAI/FluxCode/issues) |
| **Privasi & Pintasan** | Tata letak dan shortcut VS Code, nol telemetri |

@en
## AI coding agents

Open the agent panel with `Ctrl+L`, choose a provider such as Codex, Claude, OpenCode, Gemini, or GitHub Copilot, and give it a coding task. Review the changes file by file and undo an agent turn when needed.

- **Memory Optimizer** gives Windows back some of the RAM held by idle agent processes. Windows runs those processes in a lower-power mode until work resumes.
- **Token Saver** asks the agent for shorter replies, smaller code diffs, and shorter tool output. Optional automatic compaction manages long chats as they approach the provider's context limit. Savings depend on the model and task.

@id
## Agen AI coding

Buka panel agen dengan `Ctrl+L`, pilih penyedia seperti Codex, Claude, OpenCode, Gemini, atau GitHub Copilot, lalu beri tugas coding. Periksa perubahan per file dan batalkan satu giliran agen bila perlu.

- **Penghemat RAM Agen** mengembalikan sebagian RAM ke Windows saat agen menunggu. Windows menjalankan proses agen dalam mode hemat daya sampai agen kembali bekerja.
- **Hemat Token** meminta agen menjawab lebih singkat, menampilkan bagian kode yang berubah, dan membatasi keluaran perintah. Opsi ringkas otomatis membantu mengelola percakapan panjang saat mendekati batas konteks. Penghematan bergantung pada model dan tugas.

@en
## Benchmark

@image assets/benchmarks/benchmark-light.svg dark=assets/benchmarks/benchmark-dark.svg width=100% alt="Windows benchmark bars for FluxCode, Zed and VS Code. Values and test dates are in the table below."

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

@id
## Benchmark

@image assets/benchmarks/benchmark-light.svg dark=assets/benchmarks/benchmark-dark.svg width=100% alt="Grafik benchmark Windows untuk FluxCode, Zed, dan VS Code. Angka dan tanggal uji ada di tabel di bawah."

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

@en
## FluxCode vs Zed vs VS Code

@image assets/benchmarks/advantages-light.svg dark=assets/benchmarks/advantages-dark.svg width=100% alt="Comparison cards for performance, built-in tools, extension support and privacy."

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
@id
## FluxCode vs Zed vs VS Code

@image assets/benchmarks/advantages-id-light.svg dark=assets/benchmarks/advantages-id-dark.svg width=100% alt="Kartu perbandingan performa, fitur bawaan, dukungan ekstensi, dan privasi."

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

@en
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
@id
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
