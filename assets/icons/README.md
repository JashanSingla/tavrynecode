# Icons

`tavryne.svg` is the editable application mark. `tavryne-512.png` is its
512×512 raster master. Both are used by `scripts/generate-icons.py` to produce
the platform icons under `packaging/`.

The mark is a rounded dark tile with a warm orange orbital ring around a
central hexagonal node. Keep the SVG self-contained (no external fonts or
images) so packaging scripts can copy it without a rasterisation step.

Regenerate the platform icons after changing either master:

```bash
python3 scripts/generate-icons.py
```

This writes the Windows ICO, macOS ICNS and Linux hicolor PNGs. Commit the
generated files so packaging does not depend on Python or Pillow in CI.

Do not commit additional favicon, social-preview or generated PNG variants to
this directory; only the SVG source, the 512px raster master and this README
belong here.
