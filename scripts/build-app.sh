#!/bin/bash
# Builds Inkwell and assembles a signed (ad-hoc) Inkwell.app bundle.
#
# Usage:
#   scripts/build-app.sh            # release build (default)
#   scripts/build-app.sh debug      # debug build
set -euo pipefail

cd "$(dirname "$0")/.."

CONFIG="${1:-release}"
if [[ "$CONFIG" != "debug" && "$CONFIG" != "release" ]]; then
    echo "usage: $0 [debug|release]" >&2
    exit 2
fi

echo "Building Inkwell ($CONFIG)…"
swift build -c "$CONFIG" --product Inkwell

BIN_DIR="$(swift build -c "$CONFIG" --show-bin-path)"
APP_DIR="build/Inkwell.app"

rm -rf "$APP_DIR"
mkdir -p "$APP_DIR/Contents/MacOS" "$APP_DIR/Contents/Resources"
cp "$BIN_DIR/Inkwell" "$APP_DIR/Contents/MacOS/Inkwell"
cp "Resources/AppIcon.icns" "$APP_DIR/Contents/Resources/"
cp "Resources/Info.plist" "$APP_DIR/Contents/Info.plist"
printf 'APPL????' > "$APP_DIR/Contents/PkgInfo"

# A stable identity (scripts/setup-signing.sh) keeps permissions across rebuilds;
# otherwise fall back to an ad-hoc signature.
IDENTITY="-"
if security find-certificate -c "Inkwell Dev" >/dev/null 2>&1; then
    IDENTITY="Inkwell Dev"
fi
codesign --force --sign "$IDENTITY" "$APP_DIR" >/dev/null

echo "Built $APP_DIR"
