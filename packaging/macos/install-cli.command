#!/bin/bash
# Install the tavrynecode command-line launcher for Tavryne Code.
#
# Double-click this script from the disk image, or run it from
# /Applications/Tavryne Code.app/Contents/Resources/install-cli.command later.
set -euo pipefail

script_dir="$(cd "$(dirname "$0")" && pwd)"
app=""

# When run from Contents/Resources inside the bundle, use that bundle.
bundle="$(cd "$script_dir/../.." 2>/dev/null && pwd || true)"
if [[ "$bundle" == *.app && -x "$bundle/Contents/MacOS/tavryne" ]]; then
  app="$bundle"
fi

# Otherwise use the copy the user dragged into Applications.
if [[ -z "$app" && -x "/Applications/Tavryne Code.app/Contents/MacOS/tavryne" ]]; then
  app="/Applications/Tavryne Code.app"
fi

if [[ -z "$app" ]]; then
  echo "Tavryne Code.app was not found in /Applications."
  echo "Drag Tavryne Code into Applications, then run this script again."
  if [[ -t 0 ]]; then
    read -r -p "Press Return to close this window. " _ || true
  fi
  exit 1
fi

# Install CodeRun as the invoking user, before any sudo escalation. The editor
# also retries this automatically on first launch if GitHub is unreachable.
if [[ "${EUID:-$(id -u)}" -ne 0 ]]; then
  coderun_installer="$app/Contents/Resources/install-coderun.sh"
  if [[ -x "$coderun_installer" ]]; then
    echo "Installing CodeRun..."
    "$coderun_installer" --mode user --quiet \
      || echo "CodeRun could not be installed now. Open Tavryne Code to retry."
  fi
fi

launcher="/usr/local/bin/tavrynecode"

if [[ ! -w "$(dirname "$launcher")" ]]; then
  echo "Installing $launcher requires administrator privileges."
  exec sudo "$script_dir/$(basename "$0")" "$@"
fi

mkdir -p "$(dirname "$launcher")"
cat > "$launcher" <<EOF
#!/bin/sh
exec "$app/Contents/MacOS/tavryne" "\$@"
EOF
chmod 755 "$launcher"

echo "Installed $launcher"
case ":$PATH:" in
  *":/usr/local/bin:"*)
    echo "/usr/local/bin is already on PATH."
    ;;
  *)
    echo
    echo "/usr/local/bin is not on PATH. Add it to your shell profile, for example:"
    echo '  echo '\''export PATH="/usr/local/bin:$PATH"'\'' >> ~/.zshrc'
    ;;
esac

echo
"$launcher" --version || true

if [[ -t 0 ]]; then
  read -r -p "Press Return to close this window. " _ || true
fi
