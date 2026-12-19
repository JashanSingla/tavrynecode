Tavryne Code for Linux (x86_64)

Install
  tar -xzf Tavryne Code-v*-linux-x64.tar.gz
  cd Tavryne Code-v*-linux-x64
  ./install.sh

It installs for your user only: the binary in ~/.local/share/tavrynecode (Tavryne Code
updates itself there), a link in ~/.local/bin, and an app menu entry.
Uninstall: ./install.sh --uninstall

Needs: glibc 2.35 or newer (Ubuntu 22.04, Debian 12, Fedora 36 and later),
a Vulkan driver, and X11 or Wayland with libxkbcommon. Most desktops have them.
git and curl are used when present (Source Control, updates, GitHub sign-in).

Without installing: ./tavrynecode also runs straight from this folder.

What changed: https://github.com/JashanSingla/tavrynecode/blob/main/CHANGELOG.md
Report a problem: https://github.com/JashanSingla/tavrynecode/issues

Tavryne Code is free software under GPL-3.0-or-later (see LICENSE in the source).
Copyright (C) 2026 Jashan Singla and contributors. https://github.com/JashanSingla/tavrynecode
