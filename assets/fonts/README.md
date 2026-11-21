# Fonts

Tavryne Code does not bundle a font in the first release. egui's default font
stack is used for chrome, and the editor requests a monospace family. The
default theme family list is:

```
JetBrains Mono, Fira Code, Source Code Pro, monospace
```

egui falls back to its built-in monospace font when none of the preferred
families are available, so the editor remains usable on a clean system.

## Adding a bundled font

1. Confirm the license permits redistribution (SIL OFL, Apache-2.0, MIT, or
   similar) and add the license file here.
2. Drop the `.ttf`/`.otf` into this directory.
3. Register it in `tavryne-ui` during startup with `egui::Context::set_fonts`.
4. Update the theme `font.family` list.
5. Measure the binary size impact; release builds use `opt-level = "s"`.

Fonts are loaded from disk only for bundled assets. User fonts are not
installed or modified.
