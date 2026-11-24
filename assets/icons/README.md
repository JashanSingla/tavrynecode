# Icons

`tavryne.svg` is the editable application mark. `tavryne-512.png` is its
512×512 raster master. `tavryne-128.png` is the window icon decoded at launch;
window managers request at most 128 px, so using the master there only cost
startup time. The platform icons under `packaging/` are committed design
assets derived from these masters.

The mark is a rounded dark tile with a warm orange orbital ring around a
central hexagonal node. Keep the SVG self-contained (no external fonts or
images) so packaging scripts can copy it without a rasterisation step.

The repository does not ship an icon generator. When the mark changes, update
the Windows ICO, macOS ICNS and Linux hicolor PNGs deliberately with an
external raster tool and commit the results. Normal builds never regenerate
icons and require no Python or Pillow installation.

Do not commit additional favicon, social-preview or generated PNG variants to
this directory; only the SVG source, the 512px raster master, the 128px runtime
window icon and this README belong here.
