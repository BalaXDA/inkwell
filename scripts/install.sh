#!/bin/bash
# Builds Inkwell and installs it into /Applications.
set -euo pipefail
cd "$(dirname "$0")/.."
scripts/build-app.sh
pkill -f "Inkwell.app/Contents/MacOS" || true
sleep 1
rm -rf /Applications/Inkwell.app
ditto build/Inkwell.app /Applications/Inkwell.app
open /Applications/Inkwell.app
echo "Installed /Applications/Inkwell.app"
