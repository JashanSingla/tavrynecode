# WinGet packaging

The manifests are templates because the installer SHA-256 is only known after
the release artifacts are built. Generate the real manifests after a release:

```bash
sha256sum dist/TavryneCode-Setup-1.1.5-x64.exe
./scripts/generate-winget-manifests.sh 1.1.5 <sha256>
```

The output lands in `packaging/winget/manifests/t/Tavryne/TavryneCode/<version>/`.
Submit that directory to [microsoft/winget-pkgs](https://github.com/microsoft/winget-pkgs)
with `wingetcreate submit` or a pull request. Users then install with:

```powershell
winget install Tavryne.TavryneCode
```

WinGet is scheduled for the 1.1 release, after the installer is code-signed.
