# AppImage packaging

`scripts/package-linux.sh` creates
`TavryneCode-<version>-Linux-<arch>.AppImage` from an AppDir containing:

```
TavryneCode-<version>.AppDir/
  AppRun
  com.tavryne.tavrynecode.desktop
  tavryne.png
  .DirIcon
  usr/
    bin/tavryne
    bin/tavrynecode -> tavryne
    share/applications/com.tavryne.tavrynecode.desktop
    share/icons/hicolor/...
    share/metainfo/com.tavryne.tavrynecode.appdata.xml
    share/tavryne-code/themes/
    share/tavryne-code/assets/
```

The AppImage is built with `appimagetool`. Set `ARCH` to the AppImage
architecture name (`x86_64` or `aarch64`) when building on a non-x64 host; the
packaging script handles this automatically from `uname -m`.

AppImage requires FUSE 2 to mount itself. Users without FUSE can run:

```bash
APPIMAGE_EXTRACT_AND_RUN=1 ./TavryneCode-<version>-Linux-x64.AppImage
```

The AppImage is a secondary download. It contains `usr/bin/tavrynecode` inside
the image but does not install a `tavrynecode` command on the host PATH; use
the Debian package for a system-wide launcher. The editor still installs
CodeRun in user mode on first launch, and `AppRun` prepends `~/.local/bin` so
the managed `coderun` is visible to the integrated terminal. The Debian
package is the primary Linux installer.
