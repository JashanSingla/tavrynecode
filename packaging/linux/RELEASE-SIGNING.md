# Release signing

Release checksums are signed with a dedicated Tavryne Code release key. The
private key and passphrase are stored only as GitHub Actions secrets
(`RELEASE_GPG_PRIVATE_KEY`, `RELEASE_GPG_PASSPHRASE`) and in the maintainer's
local keyring. They are never committed to this repository.

## Public key

- File: `packaging/linux/tavryne-release-key.asc`
- User ID: `Tavryne Code Release Signing <maintainers@tavryne.dev>`
- Fingerprint: `5D2E 9C8E 6C90 5AD1 B98C 07E4 EE23 726D F539 83A4`
- Created: 2026-11-22
- Expires: 2029-11-21

## Verify a release

```bash
gpg --import tavryne-release-key.asc
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
```

## Sign a release locally

```bash
sha256sum tavryne-code_<version>_amd64.deb \
  TavryneCode-<version>-Linux-x64.AppImage \
  TavryneCode-<version>-Linux-x64.tar.gz \
  TavryneCode-*.exe TavryneCode-*.zip TavryneCode-*.dmg > SHA256SUMS.txt
gpg --armor --detach-sign --output SHA256SUMS.txt.asc SHA256SUMS.txt
gpg --verify SHA256SUMS.txt.asc SHA256SUMS.txt
```

Do not upload a private key, passphrase, revocation certificate or local
keyring to GitHub or any public location. Rotate the key before its expiry and
publish the new public key with the release that starts using it.
