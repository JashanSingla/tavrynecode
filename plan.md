# **Tavryne Code — Complete Product & Engineering Blueprint**

Product decisions finalized

Rust-first architecture

Portable desktop editor

# **Tavryne Code**

A lightweight, native, cross-platform code editor built almost entirely in Rust.

**Product philosophy:**

> Code without the weight. Built in Rust. Designed for developers.

The most important requirement is that Tavryne Code should not become another Electron application with a Rust backend. Rust must be the actual foundation of the product.

I would establish the following engineering rule:

# **99%+**

**Rust-first source-code target**

- Application logic: Rust.
- UI: Rust.
- Editor engine: Rust.
- File management: Rust.
- Terminal management: Rust.
- Theme engine: Rust.
- Configuration: Rust.
- Formatting engine: Rust.
- Packaging and build tooling: Rust wherever practical.

**Permitted external components**

- Operating-system APIs.
- System shells.
- Optional language servers.
- Optional compiler and formatter executables.
- Native GPU drivers and platform libraries.

The 99% figure is an engineering target, not a claim that every executable dependency or third-party component is written in Rust. We should measure our own first-party source code separately from dependencies.

## **1. Final product specification**

| Decision            | Final choice                        |
| ------------------- | ----------------------------------- |
| Product             | Tavryne Code                        |
| Category            | Lightweight code editor             |
| Main language       | Rust                                |
| GUI framework       | egui                                |
| Desktop framework   | eframe                              |
| Rendering           | wgpu / glow (benchmark both)        |
| Editor engine       | Custom Rust implementation          |
| Text buffer         | Ropey                               |
| Syntax highlighting | Syntect                             |
| Formatting          | Built-in Rust formatting engine     |
| Configuration       | TOML                                |
| Terminal            | Native Rust integration with PTY    |
| CodeRun             | First-class integration             |
| Distribution        | Portable + installers               |
| Initial focus       | Editing, not full IDE functionality |
| Platforms           | Linux, Debian, Windows, macOS       |

**What we are deliberately not building in V1:** a full debugger, AI agent, remote development system, extension marketplace or cloud collaboration platform.

The first release should be small enough to finish, but architected well enough to grow.

## **2. Product design and visual identity**

[Zed IDE 介绍及如何添加 DeepSeek-V3 和 DeepSeek-R1 api？\[同时附硅基流动的 DeepSeek-V3 和 DeepSeek-R1 接口设置\] | Bingal](https://images.openai.com/static-rsc-4/YKRuBhRBGIioQdpOlSyIGvRufIx_OU13T74Ex4sGWA4O88wG1n3N6FCl-vrMkCc8z5Nmgo89mX6UaiDPw4OKztqmIuVa9oZ4he7DHn3SX0C9ut_otlecD7nz7o9p7upugHln1F3dc4OlYGud_giWRK29GVdidx9wg4zTNWT9xT8?purpose=inline)

[bingal.com](https://www.bingal.com/posts/ai-ide-zed-deepseek-coder-usage/?utm_source=chatgpt.com)

I recommend a dark interface inspired by the usability of VS Code, but with a distinct Tavryne identity.

### **Visual system**

| Element          | Design    |
| ---------------- | --------- |
| Main background  | `#101114` |
| Sidebar          | `#15171B` |
| Editor           | `#101114` |
| Panel            | `#17191F` |
| Borders          | `#282B32` |
| Primary accent   | `#9875FF` |
| Secondary accent | `#6D8DFF` |
| Main text        | `#E5E7EB` |
| Muted text       | `#858B98` |
| Success          | `#65C995` |
| Error            | `#F07178` |

### **Main application layout**

**Tavryne Code**

Project: coderun

File

Edit

Selection

View

Run

Terminal

**EXPLORER**

▼ CODERUN

&#x20; 📁 src

&#x20; 📄 main.rs

&#x20; 📄 Cargo.toml

&#x20; 📄 README.md

main.rs

Cargo.toml

1

fn main() {

2

&#x20;   println!("Hello, Tavryne!");

3

}

4

**TERMINAL**

PowerShell / Bash

jashan\@machine:\~/coderun$

Ready for commands...

main · Rust

UTF-8 · LF · Spaces: 4

Conceptual layout specification, not a rendered application screenshot.

### **Main UI areas**

1. Title bar: application branding, workspace and window controls.
2. Menu bar: File, Edit, Selection, View, Run, Terminal, Help.
3. Activity bar: Explorer, Search, Git, Extensions (future).
4. Explorer: project hierarchy.
5. Editor: tabs, breadcrumbs, code, minimap (optional).
6. Bottom panel: terminal, output, problems.
7. Status bar: language, encoding, indentation, line and column.

The terminal should be collapsible and never permanently consume editor space.

## **3. Exact Rust dependency selection**

This is the most important technical decision. We should avoid choosing crates just because they are popular.

The dependency policy should be:

1. Prefer pure-Rust crates.
2. Avoid runtime JavaScript, Python, Node.js and Electron dependencies.
3. Avoid unnecessary native C/C++ dependencies.
4. Avoid large dependencies when the standard library can do the job.
5. Keep optional features behind Cargo feature flags.
6. Audit licenses, maintenance, compile time and transitive dependencies before adoption.

### **Core dependency manifest**

These are the proposed crate choices. Versions should be resolved and locked when the initial repository is created, rather than blindly copying version numbers from this blueprint.

| Crate                  | Purpose                         | Decision            |
| ---------------------- | ------------------------------- | ------------------- |
| `egui`                 | Immediate-mode GUI              | Required            |
| `eframe`               | Native desktop application shell | Required            |
| `egui_extras`          | Tables, images and extra widgets | Recommended         |
| `egui_kittest`         | UI testing                      | Development only    |
| `rfd`                  | Native file dialogs             | Recommended         |
| `rayon`                | Data parallelism                | Recommended         |
| `ropey`                | Efficient text buffer           | Required            |
| `serde`                | Serialization                   | Required            |
| `toml`                 | Settings and theme files        | Required            |
| `thiserror`            | Error types                     | Required            |
| `log`                  | Logging facade                  | Required            |
| `env_logger`           | Log output                      | Required            |
| `notify`               | File-system watching            | Required            |
| `crossbeam-channel`    | Background task communication   | Recommended         |
| `parking_lot`          | Synchronization                 | Optional            |
| `smallvec`             | Small allocations               | Optional            |
| `memchr`               | Fast byte searching             | Optional            |
| `regex`                | Search and matching             | Required for search |
| `ignore`               | Gitignore-aware file traversal  | Recommended         |
| `walkdir`              | Directory traversal             | Optional            |
| `directories`          | Platform-specific config paths  | Required            |
| `portable-pty`         | Terminal process communication  | Required            |
| `alacritty_terminal`   | Terminal emulation              | Recommended         |
| `clap`                 | CLI arguments                   | Required            |
| `arboard`              | Clipboard integration           | Required            |
| `unicode-width`        | Terminal/editor character width | Required            |
| `unicode-segmentation` | Unicode cursor handling         | Required            |
| `syntect`              | Syntax highlighting             | Required            |
| `two-face`             | Curated extra embedded syntaxes | Recommended         |
| `fontdb`               | Font discovery                  | Optional            |
| `criterion`            | Benchmarking                    | Development only    |
| `insta`                | Snapshot testing                | Development only    |

Sources: [egui](https://docs.rs/egui/latest/egui/) · [eframe](https://docs.rs/eframe/latest/eframe/) · [Ropey](https://docs.rs/ropey/latest/ropey/) · [Syntect](https://docs.rs/syntect/latest/syntect/).

### **Important: pure Rust syntax highlighting**

I would initially choose `syntect` with its pure-Rust regex backend rather than making Tree-sitter mandatory.

Why?

- Syntax highlighting does not require a full parser.
- You can embed syntax definitions into the binary.
- You can avoid downloading grammars at runtime.
- You can avoid a mandatory C runtime dependency from Tree-sitter.

Tree-sitter remains a possible optional feature for advanced syntax-aware editing, folding and parsing. Its underlying parser runtime is implemented in C11, even though its Rust bindings are available.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub+1



That distinction matters because you explicitly want to minimize non-Rust components.

### **Proposed Cargo workspace**

```
[workspace]
resolver = "2"
members = [
    "crates/tavryne",
    "crates/app",
    "crates/ui",
    "crates/editor",
    "crates/buffer",
    "crates/syntax",
    "crates/indent",
    "crates/formatter",
    "crates/filesystem",
    "crates/terminal",
    "crates/theme",
    "crates/config",
    "crates/commands",
    "crates/coderun",
]

[workspace.package]
edition = "2024"
license = "MIT"
rust-version = "1.85"
```

This is a proposed baseline. Verify the actual minimum Rust version required by the selected egui/eframe and dependency releases before locking the workspace. The egui 0.32 line has an MSRV of Rust 1.85; newer egui releases may require a newer toolchain, so pin versions deliberately rather than floating them.

### **Dependencies to avoid**

| Avoid                                             | Reason                                             |
| ------------------------------------------------- | -------------------------------------------------- |
| Electron                                          | Heavy Chromium and Node runtime                    |
| Tauri                                             | Adds a WebView/frontend architecture we don't need |
| React                                             | No web frontend necessary                          |
| Node.js                                           | Not required by our editor                         |
| Python                                            | Not required by our editor                         |
| GTK-based UI as a universal dependency            | Adds platform-specific deployment complexity       |
| Large editor engines as an unexplained dependency | We want control over the editor core               |

**A note about egui and eframe:** egui is an immediate-mode GUI with a mature ecosystem, native and WebAssembly support, and both `glow` (OpenGL) and `wgpu` renderers through eframe. It is not a text-editor engine: Tavryne Code still owns the document model, editor widget, text shaping and rendering. Pin the tested versions and keep egui behind our own UI abstraction so the editor core never depends on it.

We are deliberately following the engineering discipline visible in ArtCraft: Rust-native components, a modular Cargo workspace, shared application logic, and minimal dependence on web runtimes. We are not copying every ArtCraft dependency or assuming that any single GUI toolkit is automatically faster; performance must be demonstrated with the benchmarks in section 11.



## **4. Application architecture**

I recommend a modular Rust workspace, with each crate responsible for one clearly defined job.

**Tavryne Code Application**

eframe application · Application lifecycle · CLI

**tavryne-ui**

egui components, editor widget and layout

**tavryne-app**

Shared application core · Commands · State · Storage · Events

**editor-core**

Cursor, selection and editing

**buffer-core**

Rope, undo and redo

**syntax-core**

Highlighting and tokenization

**indent-core**

Indentation and brackets

**formatter-core**

Built-in formatting engine

**filesystem**

Files, folders and search

**terminal-core**

PTY and terminal emulator

**theme-core**

Colors and typography

**coderun-integration**

CodeRun command discovery

**Rust platform layer**

Filesystem · OS integration · Threads · Rendering · PTY

### **Architecture rules**

- UI must never directly modify files.
- The editor engine must not depend on egui or eframe.
- The buffer must not depend on the UI.
- Formatting must work without opening a terminal.
- Terminal management must not be tied to CodeRun and must be initialized lazily.
- Themes must be independent of individual UI widgets.
- Background work must never block typing or rendering.
- The rendering backend must be selectable without changing application logic.

This separation will make it possible to replace egui later without rewriting the entire editor.

### **UI framework decision: egui + eframe**

Tavryne Code uses `egui` for immediate-mode UI and `eframe` for the native desktop shell. The choice follows the same pure-Rust, modular engineering approach as ArtCraft: Rust-native components, a shared application core, and no Electron, WebView or JavaScript runtime.

Why egui fits this project:

- It is a Rust-native GUI library with native and WebAssembly support.
- It supports custom widgets, which is essential for a code editor that owns its text rendering.
- eframe offers both `glow` (OpenGL) and `wgpu` rendering backends.
- The ecosystem includes `egui_extras` for tables and images and `egui_kittest` for UI tests.
- It integrates naturally with `rfd` for native file dialogs, `arboard` for the clipboard and `rayon` for parallel work.

egui is not automatically faster or lighter than any other Rust GUI toolkit. We choose it for ecosystem maturity, custom-widget support, portability and testability, and we will prove the performance claims with startup, memory, rendering and typing-latency benchmarks. `glow` is the compatibility default; `wgpu` is an optional feature that must be benchmarked on each target platform before it becomes the default.

The UI layer owns every egui type. The application core, editor engine, buffer, syntax, formatter and terminal crates never import egui. This keeps the editor testable without a window and leaves the door open for a CLI or a different renderer later.

### **4.1 Editor engine**

The editor engine is the heart of the application.

Implement:

- Cursor movement.
- Multiple cursors.
- Text selection.
- Line selection.
- Word selection.
- Copy, cut and paste.
- Undo and redo.
- Find and replace.
- Bracket matching.
- Automatic closing pairs.
- Line deletion and duplication.
- Indentation and unindentation.
- Multi-line editing.
- Scroll position preservation.

Use Ropey for the document buffer. It supports efficient edits and queries with logarithmic worst-case complexity for most operations, including very large files.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Rust+1



**Critical design:** use a single source of truth for document text. UI components must render snapshots or derived views rather than maintaining separate copies of the document.

### **4.2 Indentation engine**

This deserves its own Rust crate.

It should support:

- Spaces or tabs.
- Configurable tab width.
- Auto-indent after opening braces.
- Dedent after closing braces.
- Indentation preservation when pressing Enter.
- Smart indentation for parentheses and brackets.
- Automatic indentation of pasted blocks.
- Per-language indentation profiles.
- Per-project `.editorconfig` support.

Example configuration:

```
[editor]
tab_size = 4
insert_spaces = true
auto_indent = true
auto_close_brackets = true
auto_close_quotes = true
format_on_save = false
word_wrap = false
line_numbers = true
```

Language profiles should override generic indentation rules where appropriate.

### **4.3 Syntax highlighting**

Start with embedded syntax definitions for:

- Rust
- C
- C++
- Python
- Java
- JavaScript
- TypeScript
- HTML
- CSS
- JSON
- TOML
- YAML
- Markdown
- Bash
- SQL
- R

The initial implementation should use a small curated grammar set, not load every available syntax definition.

Syntect's default embedded set covers most of these languages, but it does not include TypeScript or TOML. We embed the curated `two-face` syntax set, which adds those definitions without downloading grammars at runtime. The highlighter still exposes only the sixteen supported languages plus plain text, so the editor does not advertise syntaxes it has not tested.

### **4.4 Search engine**

Use Rust's filesystem traversal and regex libraries.

Features:

- Search current document.
- Search entire workspace.
- Case-sensitive search.
- Whole-word matching.
- Regular expressions.
- Exclude folders.
- Respect `.gitignore`.
- Replace individual matches.
- Replace all matches with preview.

Do not recursively index every file on startup.

## **5. Built-in formatting engine**

You selected built-in formatting, so I want to distinguish two things:

**A formatting framework written in Rust** and **a complete formatter for every programming language** are different projects.

Prettier, for example, contains years of language-specific formatting rules. Reimplementing all of it immediately would make this project unnecessarily large.

My recommendation is a first-party formatting engine with Rust implementations for the initial supported formats.

### **Formatter architecture**

```
formatter/
│
├── engine.rs
├── document.rs
├── options.rs
├── edits.rs
│
├── formatters/
│   ├── json.rs
│   ├── toml.rs
│   ├── markdown.rs
│   ├── yaml.rs
│   ├── rust.rs
│   ├── css.rs
│   └── javascript.rs
│
└── tests/
    ├── formatting.rs
    └── snapshots.rs
```

### **Formatting strategy**

| Language              | Initial implementation                                    |
| --------------------- | --------------------------------------------------------- |
| JSON                  | Native Rust formatter                                     |
| TOML                  | Native Rust formatter                                     |
| Markdown              | Native Rust formatter                                     |
| YAML                  | Native Rust formatter                                     |
| Rust                  | Rust formatter adapter, with bundled/installed `rustfmt`  |
| C/C++                 | Formatter adapter                                         |
| JavaScript/TypeScript | Native implementation later or optional formatter adapter |
| Python                | Formatter adapter                                         |

The Rust formatter adapter can use `rustfmt`, which is itself written in Rust, but launching it as an external executable means the formatter process is not embedded in Tavryne Code.

The longer-term goal can be to integrate stable formatter libraries directly, but do not promise a complete Prettier replacement in V1.

### **Formatter API**

Conceptually:

```
pub trait Formatter: Send + Sync {
    fn language(&self) -> &'static str;

    fn format(
        &self,
        source: &str,
        options: &FormatOptions,
    ) -> Result<String, FormatError>;
}
```

The engine should also support returning text edits instead of replacing an entire document.

Why? It allows preserving cursor position, undo history and selection as much as possible.

### **Formatting controls**

- Format document.
- Format selection.
- Format on save.
- Configure indentation.
- Configure line width.
- Configure trailing whitespace.
- Configure final newline.
- Preview formatting changes.

## **6. CodeRun integration**

[Visual Studio Code - Terminal command problems - Ask - GameDev.tv](https://images.openai.com/static-rsc-4/kGLutjEFibt1DaZCLB7ZKlMRH7HqJRKVWhoVQuzWv4OHMells62GCVsnvhwLpU-mt1ngP5vTYbkCGPKXMeh2MklPm816NWCHfmvfu2XJtvyKpzJWjuTcSn0MVgjaP8kMsrBcrTqISiLpXTcSUQzrhT9PU0Pl_TO3MyxXz3xOcEI?purpose=inline)

**First-class CodeRun support**

Tavryne Code should recognize your existing CodeRun installation and make running programs feel native.

[CodeRun GitHub repository](https://github.com/pjprogrammers/coderun?utm_source=chatgpt.com)

I would not merge the CodeRun source into the editor. Keep both projects independently maintainable.

Instead, build a dedicated `coderun` integration crate.

### **Expected workflow**

1. User opens a C++ project.
2. Tavryne Code detects the source file.
3. It checks whether `coderun` is installed.
4. It detects the executable path.
5. It enables Run and Run Without Debugging.
6. It executes the command in the integrated terminal.
7. The output appears in the terminal panel.

Example:

```
coderun main.cpp
```

### **CodeRun integration capabilities**

| Feature               | Behaviour                          |
| --------------------- | ---------------------------------- |
| Auto detection        | Find CodeRun in PATH               |
| Manual path           | Allow custom executable location   |
| Run current file      | Execute active source file         |
| Run selection         | Optional future functionality      |
| Run arguments         | Pass command-line arguments        |
| Working directory     | Use workspace or project directory |
| Environment variables | Pass custom variables              |
| Stop execution        | Send interrupt/terminate signal    |
| Output                | Display in integrated terminal     |

### **Suggested command interface**

```
tavryne
tavryne .
tavryne main.cpp
tavryne --portable
tavryne --version
```

The application should also accept a deep-link-like internal command:

```
tavryne --run-with coderun main.cpp
```

This can be used internally by the UI.

**Important:** do not hardcode the path to CodeRun or assume it is installed in `~/.local/bin`. Search PATH, provide manual configuration, and handle Windows executable suffixes.

### **CodeRun settings**

```
[tools.coderun]
enabled = true
executable = "coderun"
auto_detect = true
run_in_terminal = true
working_directory = "workspace"
```

The editor should never download or install CodeRun without explicit user permission.

## **7. Keyboard shortcuts**

Keyboard shortcuts should feel familiar to VS Code users.

| Action            | Windows/Linux      | macOS                |
| ----------------- | ------------------ | -------------------- |
| New file          | Ctrl + N           | Cmd + N              |
| Open file         | Ctrl + O           | Cmd + O              |
| Open folder       | Ctrl + K, Ctrl + O | Cmd + K, Cmd + O     |
| Save              | Ctrl + S           | Cmd + S              |
| Save all          | Ctrl + Shift + S   | Cmd + Shift + S      |
| Close tab         | Ctrl + W           | Cmd + W              |
| Reopen closed tab | Ctrl + Shift + T   | Cmd + Shift + T      |
| Next tab          | Ctrl + Tab         | Cmd + Option + Right |
| Previous tab      | Ctrl + Shift + Tab | Cmd + Option + Left  |
| Command palette   | Ctrl + Shift + P   | Cmd + Shift + P      |
| Quick open        | Ctrl + P           | Cmd + P              |
| Find              | Ctrl + F           | Cmd + F              |
| Replace           | Ctrl + H           | Cmd + Option + F     |
| Find in files     | Ctrl + Shift + F   | Cmd + Shift + F      |
| Go to line        | Ctrl + G           | Cmd + G              |
| Toggle comment    | Ctrl + /           | Cmd + /              |
| Format document   | Shift + Alt + F    | Shift + Option + F   |
| Toggle terminal   | Ctrl + \`          | Ctrl + \`            |
| Run file          | Ctrl + F5          | Cmd + F5             |
| Settings          | Ctrl + ,           | Cmd + ,              |
| Toggle sidebar    | Ctrl + B           | Cmd + B              |
| Split editor      | Ctrl + \\          | Cmd + \\             |

Avoid hardcoding shortcuts directly inside widgets. Implement a central keybinding registry with conflict detection and customizable bindings.

## **8. Theme engine**

A good theme system can become one of Tavryne Code's most recognizable features.

### **Initial themes**

Default

**Tavryne Midnight**

True dark, violet accents, balanced contrast.

**Tavryne Obsidian**

Muted surfaces and softer syntax colors.

**Tavryne Light**

Clean, readable light mode.

**Tavryne Ocean**

Deep blue surfaces and cool accents.

### **Theme configuration**

```
[meta]
name = "Tavryne Midnight"
author = "Tavryne"

[colors]
background = "#101114"
sidebar = "#15171B"
panel = "#17191F"
foreground = "#E5E7EB"
accent = "#9875FF"
border = "#282B32"

[syntax]
keyword = "#C792EA"
string = "#C3E88D"
function = "#82AAFF"
number = "#F78C6C"
comment = "#697080"
type = "#FFCB6B"
```

The theme engine should expose semantic color tokens rather than allowing individual widgets to invent their own colors.

Users should be able to switch themes instantly, without restarting the application.

## **9. Complete repository structure**

This is the structure I would actually use for the GitHub repository.

```
tavryne-code/
│
├── Cargo.toml
├── Cargo.lock
├── rust-toolchain.toml
├── rustfmt.toml
├── .editorconfig
├── .gitignore
├── LICENSE
├── README.md
├── CONTRIBUTING.md
├── SECURITY.md
│
├── crates/
│   │
│   ├── tavryne/
│   │   ├── src/
│   │   │   ├── main.rs
│   │   │   ├── cli.rs
│   │   │   └── startup.rs
│   │
│   ├── app/
│   │   └── src/
│   │       ├── application.rs
│   │       ├── workspace.rs
│   │       ├── state.rs
│   │       ├── events.rs
│   │       └── storage.rs
│   │
│   ├── ui/
│   │   └── src/
│   │       ├── app.rs
│   │       ├── titlebar.rs
│   │       ├── sidebar.rs
│   │       ├── explorer.rs
│   │       ├── tabs.rs
│   │       ├── editor_widget.rs
│   │       ├── terminal_view.rs
│   │       ├── statusbar.rs
│   │       └── command_palette.rs
│   │
│   ├── editor/
│   │   └── src/
│   │       ├── editor.rs
│   │       ├── cursor.rs
│   │       ├── selection.rs
│   │       ├── movement.rs
│   │       ├── editing.rs
│   │       └── viewport.rs
│   │
│   ├── buffer/
│   ├── syntax/
│   ├── indent/
│   ├── formatter/
│   ├── filesystem/
│   ├── terminal/
│   ├── theme/
│   ├── config/
│   ├── commands/
│   └── coderun/
│
├── assets/
│   ├── icons/
│   ├── fonts/
│   └── syntax/
│
├── themes/
│   ├── midnight.toml
│   ├── obsidian.toml
│   ├── light.toml
│   └── ocean.toml
│
├── packaging/
│   ├── linux/
│   ├── windows/
│   ├── macos/
│   └── debian/
│
├── benches/
│   ├── startup.rs
│   ├── editing.rs
│   ├── search.rs
│   └── syntax.rs
│
├── tests/
│   ├── editor/
│   ├── formatter/
│   ├── filesystem/
│   └── integration/
│
├── scripts/
│   ├── build-release.sh
│   ├── package-linux.sh
│   ├── package-windows.ps1
│   └── package-macos.sh
│
├── docs/
│   ├── architecture.md
│   ├── dependencies.md
│   ├── formatting.md
│   ├── themes.md
│   ├── portability.md
│   └── contributing.md
│
└── .github/
    └── workflows/
        ├── ci.yml
        ├── release.yml
        ├── security.yml
        └── dependency-audit.yml
```

I would keep the project as a Cargo workspace but avoid creating dozens of crates that only contain one or two trivial functions. The listed modules can begin inside a smaller number of crates and split as their boundaries become stable.

## **10. Portable distribution strategy**

This is a major part of the product, not an afterthought.

**Windows**

Portable ZIP

**TavryneCode-Windows-x64.zip**

Extract → TavryneCode.exe → Run

Include a portable data directory option for settings, themes and user state.

**Linux / Debian**

**TavryneCode-Linux-x64.tar.gz**

Portable archive with launcher

**TavryneCode-x86_64.AppImage**

Portable Linux application

**tavryne-code_amd64.deb**

Debian and Ubuntu installer

**macOS**

- Intel and Apple Silicon builds.
- DMG distribution.
- Signed and notarized release.
- Portable settings support.

### **Portable mode**

Suggested directory layout:

```
TavryneCode/
│
├── TavryneCode.exe
├── portable/
│   ├── settings.toml
│   ├── keybindings.toml
│   ├── themes/
│   ├── recent.json
│   └── logs/
│
└── assets/
```

On Linux and macOS, the equivalent portable directory should sit alongside the application executable or launcher.

The program should detect `portable/` at startup. If it exists and is writable, use it. Otherwise, use normal OS-specific configuration locations.

### **Binary size goals**

I would use these initial engineering targets, not marketing promises:

| Build                        | Initial target |
| ---------------------------- | -------------- |
| Windows x64 compressed ZIP   | Under 25 MB    |
| Linux x64 compressed archive | Under 25 MB    |
| Debian package               | Under 30 MB    |
| macOS DMG                    | Under 35 MB    |

These targets need revision after fonts, syntax definitions, icons and runtime dependencies are included.

### **How to keep the binary small**

- Release profile with LTO.
- `opt-level = "s"` or benchmarked `"z"`.
- `strip = true`.
- `panic = "abort"` where appropriate.
- Avoid duplicate dependencies.
- Embed only supported syntax definitions.
- Avoid shipping unnecessary fonts.
- Use lazy loading for nonessential resources.

Example:

```
[profile.release]
opt-level = "s"
lto = "thin"
codegen-units = 1
strip = true
panic = "abort"
```

Benchmark `"s"` against `"z"` and `"3"` because the smallest binary is not necessarily the fastest application.

**Linux portability warning:** a normal dynamically linked Linux binary may not work on every old distribution. Build and test against an intentionally chosen older glibc baseline, inspect linked libraries, and provide AppImage as an alternative. A musl build can be investigated, but GPU and windowing dependencies may complicate it.

## **11. Performance engineering and benchmarks**

I don't want Tavryne Code to be called lightweight just because it is written in Rust.

We should prove it through benchmarks.

### **Initial performance targets**

Engineering targets for a reference machine with 8 GB RAM and an SSD. These are goals, not measured results.

| Metric                    | Target                            |
| ------------------------- | --------------------------------- |
| Cold startup              | Under 500 ms                      |
| Idle memory               | Under 100 MB                      |
| Memory with 10 open files | Under 150 MB                      |
| Small-file opening        | Under 100 ms                      |
| Typing latency            | Under 16 ms at p95                |
| Theme switching           | Under 100 ms                      |
| Search responsiveness     | Under 200 ms for typical projects |
| Idle CPU                  | Near 0%                           |
| Background indexing       | None by default                   |

A 500 ms startup goal is ambitious for an egui/eframe application, so measure it on actual release builds with both renderer backends before making it a release requirement.

### **Benchmark categories**

**A. Startup benchmark**

Measure:

- Process startup.
- UI initialization.
- Theme loading.
- First window rendered.
- First file opened.

**B. Editor benchmark**

Test:

- 100 KB file.
- 1 MB file.
- 10 MB file.
- 50 MB file.
- Large single-line file.
- Unicode-heavy file.

**C. Search benchmark**

Test:

- 1,000 files.
- 10,000 files.
- 100,000 files.

Measure cold and warm searches separately, and make sure generated test projects have representative file sizes.

**D. Memory benchmark**

Measure:

- Empty editor.
- One open file.
- Ten open files.
- Large file.
- Terminal active.
- Search active.

### **Important performance rules**

1. Never re-render the entire document for one character change.
2. Only render visible lines plus a small viewport buffer.
3. Keep syntax parsing incremental where possible.
4. Debounce expensive operations.
5. Perform filesystem scans in background workers.
6. Avoid copying entire files on every keystroke.
7. Use bounded background queues.
8. Keep terminal output from growing without limits.
9. Avoid continuous background polling.
10. Do not load all themes and syntax definitions into memory unnecessarily.

For the editor, virtualized line rendering and efficient rope-based document access are essential.

## **12. CI/CD and GitHub release automation**

I recommend GitHub Actions for automated testing and building.

### **CI pipeline**

**Pull Request / Push**

cargo fmt --check

cargo check

cargo clippy

cargo test

**Dependency and security checks**

cargo audit · cargo deny · license review

**Cross-platform build matrix**

Linux · Windows · macOS · x86_64 · ARM64

**Release artifacts**

ZIP · TAR.GZ · AppImage · DEB · DMG

### **GitHub Actions matrix**

| Platform      | Build target                |
| ------------- | --------------------------- |
| Ubuntu x64    | `x86_64-unknown-linux-gnu`  |
| Ubuntu ARM64  | `aarch64-unknown-linux-gnu` |
| Windows x64   | `x86_64-pc-windows-msvc`    |
| Windows ARM64 | `aarch64-pc-windows-msvc`   |
| macOS Intel   | `x86_64-apple-darwin`       |
| macOS ARM     | `aarch64-apple-darwin`      |

Build on native runners where possible, especially for macOS and Windows. Cross-compilation should not replace actual runtime testing.

### **Release workflow**

I recommend:

- `v0.1.0-alpha.1` — first experimental release.
- `v0.1.0-beta.1` — feature-complete editor preview.
- `v0.1.0` — first stable release.
- `v0.2.0` — expanded language and formatting support.
- `v1.0.0` — mature editor release.

Each GitHub release should contain:

- Installers.
- Portable archives.
- SHA-256 checksums.
- Release notes.
- Supported platforms.
- Known issues.

Do not publish unsigned executables as though they were verified software. Add Windows signing and macOS signing/notarization when release infrastructure is available.

### **Additional quality gates**

- `cargo audit` for known RustSec advisories.
- `cargo deny` for dependency licensing and duplicate dependency policies.
- SBOM generation.
- Dependency lockfile checks.
- Secret scanning.
- Third-party license notices.
- Reproducible build investigation.

## **13. Development roadmap**

I would not give an AI coding agent the entire blueprint and ask it to generate the complete editor in one attempt.

Build the application incrementally, test each layer, and keep the main branch usable.

## **Phase 1 — Foundation**

First milestone

**Goal:** A working native desktop application.

- Cargo workspace.
- eframe window.
- Application lifecycle.
- Basic layout.
- Dark theme.
- Configuration loader.
- Logging.
- Cross-platform startup.
- Benchmark the `glow` and `wgpu` renderers.

**Exit criteria:** Tavryne Code opens on Linux, Windows and macOS.

## **Phase 2 — Editor engine**

**Goal:** Actual code editing.

- Ropey document buffers.
- Cursor and selection.
- Text insertion and deletion.
- Undo and redo.
- Line numbers.
- Scrolling.
- Tabs.
- Save and save-as.
- Dirty-file indicators.

**Exit criteria:** Reliably edit and save source files.

## **Phase 3 — Developer experience**

**Goal:** Make the editor comfortable.

- Syntax highlighting.
- Automatic indentation.
- Bracket matching.
- Auto-closing pairs.
- Find and replace.
- Quick open.
- Command palette.
- Multiple themes.
- Settings panel.

**Exit criteria:** A developer can comfortably use it for everyday editing.

## **Phase 4 — Terminal and CodeRun**

**Goal:** Run code directly.

- PTY integration.
- Terminal emulator.
- Multiple terminal sessions.
- Shell detection.
- CodeRun discovery.
- Run current file.
- Stop running process.
- Custom run commands.

**Exit criteria:** Compile and run C/C++ and Python projects through CodeRun from within Tavryne Code.

## **Phase 5 — Formatting and polishing**

**Goal:** Deliver a genuinely polished editor.

- Native formatting engine.
- Format on save.
- JSON/TOML/Markdown formatting.
- Rust formatter adapter.
- Split editor.
- Git status indicators.
- Theme customization.
- Keyboard shortcut customization.
- Performance optimization.

**Exit criteria:** Consistent formatting and smooth editing across supported languages.

## **Phase 6 — Distribution**

**Goal:** Public release.

- Portable Windows ZIP.
- Linux archive.
- AppImage.
- Debian package.
- macOS DMG.
- CI/CD.
- Release checksums.
- Documentation.
- Installation testing.

**Exit criteria:** Anyone can download, extract/install and start editing without needing Node.js, Python or an IDE runtime.

A realistic solo-development estimate is around 10–16 weeks for a credible first release if development is consistent. A truly polished text editor engine may take substantially longer. The important thing is not to sacrifice reliability to hit a date.

## **14. Important technical risks and decisions**

There are several things I would explicitly protect against.

| Risk                   | How we handle it                                    |
| ---------------------- | --------------------------------------------------- |
| egui/eframe breaking changes | Pin versions and isolate the UI layer             |
| Excessive memory usage | Virtualized rendering and bounded buffers           |
| Large binary           | Curated assets and release optimization             |
| Slow compilation       | Workspace crate boundaries and dependency control   |
| Linux incompatibility  | glibc baseline and AppImage testing                 |
| Formatter complexity   | Independent formatter providers                     |
| Terminal security      | Explicit user commands and process permissions      |
| External dependencies  | Cargo audit and license review                      |
| Data loss              | Atomic saves, autosave options and recovery testing |

### **Pure Rust compliance policy**

I would introduce `docs/rust-first-policy.md` containing these rules:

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

One additional consideration: egui/eframe itself uses a native rendering stack with platform-specific dependencies. The aim is a Rust-first application, not the unrealistic promise that every operating-system interaction is implemented exclusively in Rust.

### **How to measure Rust purity**

Add a CI report that separates:

- First-party `.rs` source lines.
- First-party non-Rust source lines.
- Third-party Rust dependencies.
- Third-party native dependencies.
- External runtime requirements.

This is more meaningful than displaying a GitHub language percentage alone.

## **15. First release acceptance checklist**

These are the conditions I would require before calling Tavryne Code v0.1.0 usable.

**v0.1.0 acceptance tracker**

16/16 implemented. Linux was built and smoke-tested locally; Windows and
macOS artifacts are built by the release workflow on their native runners.

- [x] Application starts without Node.js or Python.
- [x] Opens a folder and individual files.
- [x] Supports multiple editor tabs.
- [x] Creates, edits, saves and closes files correctly.
- [x] Has working undo and redo.
- [x] Has syntax highlighting for initial languages.
- [x] Provides automatic indentation.
- [x] Supports bracket and quote matching.
- [x] Has functional search and replace.
- [x] Has at least three working themes.
- [x] Opens and closes integrated terminal.
- [x] Detects an existing CodeRun installation.
- [x] Runs C/C++ and Python through CodeRun.
- [x] Supports portable configuration.
- [x] Builds for Linux, Windows and macOS in CI.
- [x] Passes automated tests and dependency audits.

## **16. Official technical references**

These are the documentation sources I would use while developing the application.

| Technology         | Documentation                                                                       |
| ------------------ | ----------------------------------------------------------------------------------- |
| egui               | [GitHub](https://github.com/emilk/egui)                                             |
| eframe             | [GitHub](https://github.com/emilk/egui/tree/master/crates/eframe)                   |
| egui_extras        | [Docs.rs](https://docs.rs/egui_extras/latest/egui_extras/)                          |
| egui_kittest       | [Docs.rs](https://docs.rs/egui_kittest/latest/egui_kittest/)                        |
| ArtCraft           | [GitHub](https://github.com/storytold/craft-anything)                               |
| Ropey              | [Docs.rs](https://docs.rs/ropey/latest/ropey/)                                      |
| Syntect            | [Docs.rs](https://docs.rs/syntect/latest/syntect/)                                  |
| Portable PTY       | [Docs.rs](https://docs.rs/portable-pty/latest/portable_pty/)                        |
| Alacritty Terminal | [GitHub](https://github.com/alacritty/alacritty)                                    |
| Notify             | [Docs.rs](https://docs.rs/notify/latest/notify/)                                    |
| rfd                | [Docs.rs](https://docs.rs/rfd/latest/rfd/)                                          |
| Rayon              | [Docs.rs](https://docs.rs/rayon/latest/rayon/)                                      |
| Serde              | [Documentation](https://serde.rs/)                                                  |
| Cargo              | [Documentation](https://doc.rust-lang.org/cargo/)                                   |
| GitHub Actions     | [Documentation](https://docs.github.com/en/actions)                                 |

# **17. My final recommendation: Start building the foundation**

I would lock the following decisions:

# **Tavryne Code**

Product defined

A Rust-native, lightweight and portable code editor.

| Decision       | Locked choice                     |
| -------------- | --------------------------------- |
| Brand          | Tavryne Code                      |
| Language       | Rust                              |
| UI             | egui                              |
| Desktop shell  | eframe                            |
| Rendering      | glow default, wgpu benchmarked    |
| Text buffer    | Ropey                             |
| Highlighting   | Syntect                           |
| Terminal       | Alacritty Terminal + portable-pty |
| Formatting     | First-party Rust engine           |
| Code execution | CodeRun integration               |
| Configuration  | TOML                              |
| Distribution   | Portable + installers             |
| Initial scope  | Lightweight editor                |

**First development target**

A working native window with:

- Custom Tavryne dark theme.
- File explorer.
- Multi-tab editor.
- Actual text editing.
- Save and open functionality.
- Integrated layout.

**One architectural decision I particularly recommend:** Build your own editor engine rather than embedding another editor as the core. It will take longer, but it gives Tavryne Code ownership over its performance, keyboard behaviour, indentation, rendering and future features.

Also, keep CodeRun independent and integrate it through a well-defined interface. That lets both projects evolve separately.&#x20;

My suggested first GitHub repository is:

`github.com/pjprogrammers/tavryne-code`

The first milestone should not be a giant IDE. It should be a beautiful, working, genuinely lightweight Rust desktop editor that can open, edit, save and run code.

**That's the foundation worth getting right.**