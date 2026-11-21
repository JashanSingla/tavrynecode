# Windows packaging

`scripts/package-windows.ps1` builds the release binary and creates
`dist/TavryneCode-Windows-x64.zip` containing:

```
TavryneCode/
  tavryne.exe
  README.md
  LICENSE
  themes/
  assets/
  portable/            # empty; created on first portable run
```

The ZIP is portable: extract it anywhere and run `tavryne.exe`. Use
`tavryne.exe --portable` to force settings into `portable/`.

## Optional version resource

`tavryne.rc` is a standard Win32 version resource. It is not compiled by the
default Cargo build because that would require `windres`. To embed it:

```powershell
windres packaging/windows/tavryne.rc -O coff -o tavryne.res
# then link tavryne.res with your preferred Windows resource step
```

## Code signing

Sign the executable and installer in the release workflow with a trusted
certificate. Unsigned builds trigger SmartScreen warnings; portable mode is
still fully functional.
