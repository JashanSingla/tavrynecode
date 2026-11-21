# Icons

`tavryne.svg` is the application mark. It is used by the Linux `.desktop`
entry, the Debian package and the macOS bundle.

The mark is intentionally simple: a rounded dark tile, a purple-to-blue "T",
and a green status dot. Keep the SVG self-contained (no external fonts or
images) so packaging scripts can copy it without a rasterisation step.

For platform-specific formats:

- macOS: convert to `tavryne.icns` with `iconutil` or `png2icns`.
- Windows: convert to `tavryne.ico` with ImageMagick or `icotool`.
- Linux: the scalable SVG is installed directly into
  `/usr/share/icons/hicolor/scalable/apps/`.

Do not commit generated binaries to this directory unless a release workflow
requires them.
