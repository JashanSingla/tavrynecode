# macOS packaging

`scripts/package-macos.sh` builds both macOS targets, combines them with
`lipo`, and produces:

| File | Purpose |
| --- | --- |
| `TavryneCode-<version>-universal.dmg` | Universal disk image (recommended) |
| `TavryneCode-<version>-universal.zip` | Universal application archive |

The bundle uses `Info.plist` for metadata, `icon.icns` for the application
icon, and `entitlements.plist` for the hardened runtime. The app contains:

```
Tavryne Code.app/
  Contents/
    Info.plist
    MacOS/tavryne
    Resources/
      icon.icns
      README.md
      README-DMG.txt
      LICENSE
      install-cli.command
      themes/
      assets/
```

The DMG also contains `Install Command Line Tool.command` and `README.txt`.
The script installs `/usr/local/bin/tavrynecode`, a launcher that forwards
arguments to `Contents/MacOS/tavryne`. It prefers the copy in `/Applications`
and can be run later from the bundle's `Contents/Resources` folder. If
`/usr/local/bin` is not on PATH, the script prints the shell-profile line the
user needs.

## Signing and notarization

Set `CODESIGN_IDENTITY` to a Developer ID Application identity to sign the
bundle. Set `APPLE_ID`, `APPLE_TEAM_ID` and `APPLE_APP_PASSWORD` to notarize
and staple both the application and the disk image.

The release workflow imports `MACOS_CERTIFICATE_P12` (base64 `.p12`) into a
temporary keychain and removes it afterwards. Without these credentials the
app is built unsigned and not notarized; the release notes state that clearly.

Do not tell users to disable Gatekeeper globally. Unsigned builds can be opened
once through **System Settings → Privacy & Security → Open Anyway** after
verifying the SHA-256 checksum.
