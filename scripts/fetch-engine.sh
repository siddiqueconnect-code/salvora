#!/usr/bin/env bash
# Linux/macOS development: Salvora uses the system PhotoRec.
#   Debian/Ubuntu: sudo apt install testdisk
#   Fedora:        sudo dnf install testdisk
#   macOS:         brew install testdisk
set -e
if command -v photorec >/dev/null; then
  echo "Found: $(command -v photorec)"; photorec /version | head -1
else
  echo "photorec not found. Install the 'testdisk' package for your system." >&2; exit 1
fi
