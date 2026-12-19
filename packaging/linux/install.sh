#!/bin/sh
# Install Tavryne Code for the current user (no root needed):
#   ./install.sh              install or update
#   ./install.sh --uninstall  remove it (settings in ~/.config stay)
#
# The binary lives in ~/.local/share/tavrynecode so Tavryne Code can update itself there;
# ~/.local/bin/tavrynecode links to it.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
data=${XDG_DATA_HOME:-$HOME/.local/share}
app="$data/tavrynecode"
bin="$HOME/.local/bin"
desktop="$data/applications/tavrynecode.desktop"
icon="$data/icons/hicolor/512x512/apps/tavrynecode.png"

if [ "${1:-}" = "--uninstall" ]; then
  rm -rf "$app" "$bin/tavrynecode" "$desktop" "$icon"
  command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" || true
  echo "Tavryne Code removed."
  exit 0
fi

mkdir -p "$app" "$bin" "$(dirname "$desktop")" "$(dirname "$icon")"
install -m 755 "$here/tavrynecode" "$app/tavrynecode.new"
mv -f "$app/tavrynecode.new" "$app/tavrynecode"
ln -sf "$app/tavrynecode" "$bin/tavrynecode"
install -m 644 "$here/tavrynecode.png" "$icon"
sed "s|^Exec=.*|Exec=$app/tavrynecode %F|" "$here/tavrynecode.desktop" > "$desktop"
command -v update-desktop-database >/dev/null 2>&1 && update-desktop-database "$data/applications" || true
command -v gtk-update-icon-cache >/dev/null 2>&1 && gtk-update-icon-cache -q "$data/icons/hicolor" || true

echo "Installed Tavryne Code to $app"
case ":$PATH:" in
  *":$bin:"*) echo "Run it from your app menu or with: tavrynecode" ;;
  *) echo "Run it from your app menu. To start it from a terminal, add $bin to PATH." ;;
esac
