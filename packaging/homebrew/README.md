# Homebrew Cask

The cask template is rendered after a notarized DMG exists:

```bash
sha256sum dist/TavryneCode-1.1.1-universal.dmg
./scripts/generate-homebrew-cask.sh 1.1.1 <sha256>
```

The generated cask is written to `packaging/homebrew/Casks/tavryne-code.rb`.
For local testing:

```bash
brew install --cask ./packaging/homebrew/Casks/tavryne-code.rb
```

To publish, submit the cask to [Homebrew/homebrew-cask](https://github.com/Homebrew/homebrew-cask)
or host a tap. Homebrew is scheduled for the 1.1 release, after the macOS app
is signed and notarized; Homebrew will not accept an unsigned cask.
