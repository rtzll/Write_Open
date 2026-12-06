#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
profile=release
if [[ "${1:-}" == "--debug" ]]; then
    profile=debug
elif [[ $# -gt 0 ]]; then
    echo "Usage: $0 [--debug]" >&2
    exit 2
fi

export CARGO_TARGET_DIR="$PWD/target"
if [[ "$profile" == release ]]; then
    cargo build --locked --release
else
    cargo build --locked
fi

bundle="$CARGO_TARGET_DIR/$profile/Write_Open.app"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$CARGO_TARGET_DIR/$profile/write-open" "$bundle/Contents/MacOS/write-open"
install -m 644 macos/Info.plist "$bundle/Contents/Info.plist"
install -m 644 assets/fonts/openmono/OFL.txt "$bundle/Contents/Resources/OpenMono-OFL.txt"
nerd_notices="$bundle/Contents/Resources/OpenMonoNerd"
mkdir -p "$nerd_notices/licenses"
install -m 644 assets/fonts/openmono-nerd/{OFL.txt,NERD-FONTS.md} "$nerd_notices/"
install -m 644 assets/fonts/openmono-nerd/licenses/*.txt "$nerd_notices/licenses/"
sounds="$bundle/Contents/Resources/sounds"
mkdir -p "$sounds"
install -m 644 assets/sounds/LICENSE assets/sounds/*.wav "$sounds/"

codesign --force --sign - "$bundle"
printf '%s\n' "$bundle"
