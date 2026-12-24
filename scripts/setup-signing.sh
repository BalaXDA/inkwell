#!/bin/bash
# Creates a self-signed "Inkwell Dev" code-signing certificate in your login
# Keychain, so macOS keeps Inkwell's permissions across rebuilds. Run once.
set -euo pipefail

NAME="Inkwell Dev"
if security find-certificate -c "$NAME" >/dev/null 2>&1; then
    echo "\"$NAME\" already exists."
    exit 0
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
PASS="$(/usr/bin/openssl rand -hex 16)"

/usr/bin/openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -keyout "$TMP/key.pem" -out "$TMP/cert.pem" -subj "/CN=$NAME" \
    -addext "keyUsage=critical,digitalSignature" \
    -addext "extendedKeyUsage=critical,codeSigning"
/usr/bin/openssl pkcs12 -export -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
    -out "$TMP/identity.p12" -passout "pass:$PASS"
security import "$TMP/identity.p12" -P "$PASS" -T /usr/bin/codesign

echo "Created \"$NAME\". Now run scripts/build-app.sh and choose Always Allow if asked."
