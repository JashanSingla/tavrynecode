Name:           tavryne-code
Version:        1.0.1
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

%files
%license LICENSE
%doc README.md
%{_bindir}/tavryne
%{_bindir}/tavrynecode
%{_datadir}/applications/com.tavryne.tavrynecode.desktop
%{_datadir}/metainfo/com.tavryne.tavrynecode.metainfo.xml
%{_datadir}/icons/hicolor/*/apps/tavryne.*
%{_datadir}/tavryne-code

%changelog
* Sat Nov 21 2026 Tavryne contributors <maintainers@tavryne.dev> - 1.0.1-1
- Distribution release with Windows installer, universal macOS disk image,
  complete Debian metadata and GitHub Releases as the download source.
