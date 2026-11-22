# RPM packaging

`tavryne-code.spec` is the starting point for Fedora, RHEL and openSUSE
packages. It is scheduled for the 1.2 release; the 1.0/1.1 channels are the
Windows installer, macOS DMG, Debian package, AppImage and tarball.

To build locally:

```bash
VERSION=1.1.2
git archive --format=tar.gz --prefix="tavryne-code-$VERSION/" \
  -o "tavryne-code-$VERSION.tar.gz" HEAD
rpmbuild -ta "tavryne-code-$VERSION.tar.gz"
```

The spec builds with `cargo build --release --locked` and installs both
`/usr/bin/tavryne` and the `/usr/bin/tavrynecode` symlink. Distribution
packaging guidelines that require vendored crates should add a vendor tarball
and build with `--offline`, as Fedora's Rust packaging macros expect.
