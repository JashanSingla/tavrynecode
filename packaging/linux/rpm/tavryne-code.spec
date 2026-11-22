Name:           tavryne-code
Version:        1.4.0
Release:        1%{?dist}
Summary:        A lightweight, native, Rust-first code editor
License:        MIT
URL:            https://github.com/pjprogrammers/tavrynecode
Source0:        %{name}-%{version}.tar.gz

BuildRequires:  cargo
BuildRequires:  rust
BuildRequires:  pkgconfig(xkbcommon)
BuildRequires:  pkgconfig(wayland-client)
BuildRequires:  pkgconfig(x11)
BuildRequires:  pkgconfig(xcursor)
BuildRequires:  pkgconfig(xrandr)
BuildRequires:  pkgconfig(xi)
BuildRequires:  pkgconfig(gl)

Requires:       xdg-utils
Requires:       curl
Recommends:     git

%description
Tavryne Code is a native desktop code editor written in Rust. It provides a
rope-backed editor with multiple cursors, embedded syntax highlighting for 16
languages, workspace search, a native formatting engine, an integrated
terminal and first-class CodeRun integration.

The application is Rust-first: there is no Electron, Chromium, Node.js or
Python runtime requirement.

%prep
%autosetup -n %{name}-%{version}

%build
cargo build --release --locked

%install
install -Dm755 target/release/tavryne %{buildroot}%{_bindir}/tavryne
ln -s tavryne %{buildroot}%{_bindir}/tavrynecode
install -Dm644 packaging/linux/desktop/com.tavryne.tavrynecode.desktop \
  %{buildroot}%{_datadir}/applications/com.tavryne.tavrynecode.desktop
install -Dm644 packaging/linux/metainfo/com.tavryne.tavrynecode.metainfo.xml \
  %{buildroot}%{_datadir}/metainfo/com.tavryne.tavrynecode.metainfo.xml
install -Dm644 packaging/linux/icons/hicolor/scalable/apps/tavryne.svg \
  %{buildroot}%{_datadir}/icons/hicolor/scalable/apps/tavryne.svg
for size in 16 24 32 48 64 128 256 512; do
  install -Dm644 "packaging/linux/icons/hicolor/${size}x${size}/apps/tavryne.png" \
    "%{buildroot}%{_datadir}/icons/hicolor/${size}x${size}/apps/tavryne.png"
done
mkdir -p %{buildroot}%{_datadir}/tavryne-code
cp -r themes assets %{buildroot}%{_datadir}/tavryne-code/
install -Dm755 packaging/coderun/install-coderun.sh \
  %{buildroot}%{_libexecdir}/tavryne-code/install-coderun.sh
install -Dm644 packaging/coderun/release.env \
  %{buildroot}%{_libexecdir}/tavryne-code/release.env

%post
if [ -x %{_libexecdir}/tavryne-code/install-coderun.sh ]; then
  CODERUN_DOWNLOAD_TIMEOUT=60 %{_libexecdir}/tavryne-code/install-coderun.sh \
    --mode system --quiet || :
fi

%preun
if [ "$1" -eq 0 ]; then
  link=%{_bindir}/coderun
  target=%{_libexecdir}/tavryne-code/coderun
  if [ -L "$link" ] && [ "$(readlink "$link")" = "$target" ]; then
    rm -f "$link"
  fi
  rm -f "$target" %{_libexecdir}/tavryne-code/coderun.path
fi

%files
%license LICENSE
%doc README.md
%{_bindir}/tavryne
%{_bindir}/tavrynecode
%{_datadir}/applications/com.tavryne.tavrynecode.desktop
%{_datadir}/metainfo/com.tavryne.tavrynecode.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/tavryne.*
%{_datadir}/tavryne-code
%{_libexecdir}/tavryne-code/install-coderun.sh
%{_libexecdir}/tavryne-code/release.env

%changelog
* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.4.0-1
- Add file-type icons across the Explorer, tabs, breadcrumbs and status bar.
- Add a resizable Source Control graph with branch, tag and remote refs.
- Rebuild Search with inline options, replace and preserve case.
- Use the shipped application icon in the title bar.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.3.1-1
- Fix discarding staged renames through symlinked or canonicalized workspace
  paths.
- Make the Git integration tests deterministic across platforms.
- Allow CDLA-Permissive-2.0 in the dependency license policy.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.3.0-1
- Add full Git Source Control integration through the installed git CLI.
- Check GitHub Releases from Settings and install verified updates.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.2.1-1
- Add a VS Code-style command bar with application menus, navigation arrows,
  a workspace search field, layout controls and window buttons.
- Open Welcome on every launch when the startup preference is enabled.
- Publish Linux releases as a versioned Debian package, portable AppImage and
  portable tarball with signed SHA256SUMS.txt.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.2.0-1
- Add a real Clone Git Repository workflow with a native destination picker.
- Add five interactive walkthroughs in one Walkthroughs tab.
- Open walkthroughs directly from their Welcome cards.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.5-1
- Add a native Welcome tab with start actions and recent projects.
- Persist the startup preference and open recent projects in a new window.
- Move Open File and Open Folder from the empty editor pane to Welcome.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.4-1
- Open the terminal at half height with an easy, visible resize handle.
- Keep the terminal inside the editor area and stop it collapsing.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.3-1
- Stop watching ignored build trees, which froze the window at launch.
- Bound recursive watches and follow the explorer's visibility rules.
- Watch directories created after startup and refresh the icon set.

* Sun Nov 22 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.2-1
- Match the Obsidian hero editor layout and make Obsidian the default theme.
- Restore sessions and command-line paths incrementally after the first frame.
- Skip highlighting, autosave and watcher reloads for very large files.

* Sat Nov 21 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.1-1
- Keep renamed tabs attached to their files on macOS.
- Reject CodeRun output paths that reach the source through a symlink.
- Tolerate canonical path variants in the file tree, search, git status
  and file watcher.

* Sat Nov 21 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.1.0-1
- Install CodeRun from the latest verified GitHub release.
- Add the Run button and Ctrl+J terminal toggle.
