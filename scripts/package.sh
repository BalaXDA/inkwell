#!/bin/bash
# Makes build/Inkwell-<version>.dmg.
#
# To notarize (needs a paid Apple Developer account), set:
#   SIGN_IDENTITY="Developer ID Application: Your Name (TEAMID)"
#   NOTARY_PROFILE=name saved with `xcrun notarytool store-credentials`
set -euo pipefail
cd "$(dirname "$0")/.."

scripts/build-app.sh
APP=build/Inkwell.app
VERSION=$(/usr/libexec/PlistBuddy -c "Print CFBundleShortVersionString" "$APP/Contents/Info.plist")
DMG="build/Inkwell-$VERSION.dmg"

if [[ -n "${SIGN_IDENTITY:-}" ]]; then
    codesign --force --options runtime --timestamp --sign "$SIGN_IDENTITY" "$APP"
fi

STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
ditto "$APP" "$STAGE/Inkwell.app"
ln -s /Applications "$STAGE/Applications"
rm -f "$DMG"
hdiutil create -quiet -volname Inkwell -srcfolder "$STAGE" -format UDZO "$DMG"

if [[ -n "${SIGN_IDENTITY:-}" && -n "${NOTARY_PROFILE:-}" ]]; then
    codesign --force --timestamp --sign "$SIGN_IDENTITY" "$DMG"
    xcrun notarytool submit "$DMG" --keychain-profile "$NOTARY_PROFILE" --wait
    xcrun stapler staple "$DMG"
else
    echo "Not notarized: other Macs will show a security warning."
fi
echo "Built $DMG"
