Tavryne Code
============

1. Drag "Tavryne Code" into the Applications folder.
2. Launch it from Launchpad or Spotlight.

Optional command-line launcher
------------------------------

Double-click "Install Command Line Tool.command" to install:

    /usr/local/bin/tavrynecode

Then open a terminal anywhere and run:

    tavrynecode
    tavrynecode .
    tavrynecode file.cpp
    tavrynecode folder/
    tavrynecode --new-window
    tavrynecode --version
    tavrynecode --help

If macOS blocks the script, right-click it and choose Open. You can also run
the installer later from:

    /Applications/Tavryne Code.app/Contents/Resources/install-cli.command

If /usr/local/bin is not on your PATH, add it to your shell profile:

    echo 'export PATH="/usr/local/bin:$PATH"' >> ~/.zshrc

Then open a new terminal window.

Tavryne Code is signed with a Developer ID and notarized only when the release
signing credentials are configured. If macOS reports an unidentified
developer, verify the SHA-256 checksum and use System Settings > Privacy &
Security > Open Anyway for that copy. Do not disable Gatekeeper globally.
