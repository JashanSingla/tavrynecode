# Windows packaging

`scripts/package-windows.ps1` builds the release binary and produces:

| File | Purpose |
| --- | --- |
| `TavryneCode-Setup-<version>-x64.exe` | Inno Setup installer (recommended) |
| `TavryneCode-<version>-Windows-x64.zip` | Portable archive |

The installer is defined in `installer/tavryne.iss`. It supports current-user
and all-users installation, Start Menu and optional desktop shortcuts, an
optional `tavrynecode` command-line launcher (enabled by default) with PATH
integration, optional "Open with" associations and an uninstaller that leaves
settings in `%APPDATA%` untouched.

The installer places `tavrynecode.cmd` in `<install>\bin` and adds that folder
to the current-user or all-users PATH. The launcher forwards every argument to
`<install>\tavryne.exe`; the application directory itself is not added to PATH.

The portable ZIP contains:

```
TavryneCode-<version>-Windows-x64/
  tavryne.exe
  tavrynecode.cmd
  README.md
  LICENSE
  themes/
  assets/
  portable/README.txt
```

Extract it anywhere and run `tavryne.exe`, or use `tavrynecode.cmd` from a
terminal in that folder. Add the folder to PATH manually if you want the
command available everywhere. Pass `--portable` to keep settings in
`portable/` beside the executable.

## Version resource and icon

`tavryne.rc` is compiled automatically on Windows by `crates/tavryne/build.rs`
through `embed-resource`. The build script passes the `packaging/windows`
directory as an include path so the icon and version resource are embedded in
`tavryne.exe`. `icon.ico` is a committed design asset; update it together with
the other platform icons when the application mark changes.

## Code signing

Set `WINDOWS_CERTIFICATE_PFX` (base64-encoded `.pfx`) and
`WINDOWS_CERTIFICATE_PASSWORD` to sign both `tavryne.exe` and the setup
executable with SHA-256 and an RFC 3161 timestamp. Without them the build is
unsigned and the release notes say so. Do not describe an unsigned build as
signed.
