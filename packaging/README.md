# Packaging

Templates and platform metadata for release artifacts.

| Directory | Used for |
| --- | --- |
| `linux/` | Portable tarball, `.desktop` entry, AppImage metadata |
| `debian/` | `.deb` metadata, changelog and copyright |
| `windows/` | Portable ZIP layout and optional version resource |
| `macos/` | `.app` bundle `Info.plist` and DMG layout |

Scripts in `../scripts/` build the artifacts:

```bash
./scripts/build-release.sh
./scripts/package-linux.sh
./scripts/package-macos.sh
pwsh ./scripts/package-windows.ps1
```

All scripts write into `dist/` and never package the `target/` directory.
They are intentionally thin: Cargo builds the binary, and the scripts add
platform metadata, icons and archives.

## Release checklist

- [ ] `cargo test --workspace` and `cargo clippy --workspace --all-targets
      -- -D warnings` pass.
- [ ] `cargo audit` and `cargo deny check` pass.
- [ ] The version is updated in `Cargo.toml`, `Info.plist`,
      `packaging/debian/changelog` and the Windows resource.
- [ ] The portable archive contains `themes/`, `assets/`, `README.md` and
      `LICENSE`.
- [ ] macOS bundles are signed and notarised.
- [ ] Windows executables are signed.
- [ ] The AppImage is tested on a clean distribution.
- [ ] SHA-256 checksums are attached to the release.
