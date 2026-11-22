# Portability

Tavryne Code ships as a portable archive and as platform installers. The same
binary supports both modes.

## Portable mode

`ConfigPaths::resolve` chooses directories in this order:

1. `--portable` forces a `portable/` directory beside the executable,
   creating it when needed.
2. `--no-portable` always uses the platform directories.
3. Without a flag, a `portable/` directory beside the executable is used when
   it exists and is writable. This is the default `Auto` policy.

A portable layout looks like this:

```
TavryneCode/
  tavryne            # or TavryneCode.exe
  portable/
    settings.toml
    keybindings.toml
    recent.toml
    themes/
      midnight.toml
    logs/
      tavryne.log
```

Everything the editor writes stays inside `portable/`, which makes the folder
safe to move between machines and easy to delete.

## Platform directories

Without portable mode:

| Platform | Root |
| --- | --- |
| Linux | `~/.config/tavryne-code/` |
| macOS | `~/Library/Application Support/com.tavryne.code/` |
| Windows | `%APPDATA%\Tavryne\Tavryne Code\` |

The root contains `settings.toml`, `keybindings.toml`, `recent.toml`,
`themes/`, `logs/` and a `cache/` directory. Missing directories are created at
startup. If a directory cannot be created, the editor logs the error and
continues with defaults rather than refusing to start.

## CLI

```
tavryne --portable
tavryne --no-portable
tavryne --log-level debug
tavryne --run-with coderun main.cpp
```

`--portable` and `--no-portable` conflict and `clap` rejects using both.

## Packaging

| Target | Artifact |
| --- | --- |
| Linux | `tavryne-code_<version>_amd64.deb`, `TavryneCode-<version>-Linux-x64.AppImage`, `TavryneCode-<version>-Linux-x64.tar.gz` |
| Windows | `TavryneCode-Windows-x64.zip` |
| macOS | `.dmg` containing `Tavryne Code.app` |

Build scripts live in `scripts/` and templates in `packaging/`. The Linux
archive includes the `tavryne` binary, `themes/`, `assets/`, `README.md`,
`LICENSE` and a `.desktop` launcher. The Windows ZIP includes the `.exe` and
the same data files. The macOS bundle uses `packaging/macos/Info.plist`.

## Reproducibility notes

- Release builds use `opt-level = "s"`, thin LTO, one codegen unit, stripped
  symbols and `panic = "abort"`.
- The release workflow builds on native runners for each target.
- Archives are created from a clean `dist/` directory; the build scripts never
  package `target/`.
- Portable mode never reads or writes outside its own directory except for
  explicitly opened files and external tools such as the shell, CodeRun and
  formatters.
