#!/usr/bin/env bash
# Creates a self-signed code-signing identity in the login keychain, once.
# A stable identity keeps the designated requirement stable across rebuilds,
# so macOS keeps Accessibility / Input Monitoring grants after each `just bundle`.
set -euo pipefail

NAME="${1:-Helm Dev}"
KEYCHAIN="${KEYCHAIN:-$HOME/Library/Keychains/login.keychain-db}"

# Without -v: self-signed identities show as untrusted there but still sign fine.
if grep -q "\"$NAME\"" <<<"$(security find-identity -p codesigning "$KEYCHAIN")"; then
    echo "identity \"$NAME\" already present"
    exit 0
fi

tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT

cat > "$tmp/cert.cnf" <<CNF
[req]
distinguished_name = dn
x509_extensions = ext
prompt = no
[dn]
CN = $NAME
[ext]
basicConstraints = critical, CA:false
keyUsage = critical, digitalSignature
extendedKeyUsage = critical, codeSigning
subjectKeyIdentifier = hash
CNF

openssl req -x509 -newkey rsa:2048 -nodes -days 3650 \
    -config "$tmp/cert.cnf" -keyout "$tmp/key.pem" -out "$tmp/cert.pem" 2>/dev/null

# macOS `security` only reads PKCS#12 with the legacy SHA1/3DES algorithms.
# OpenSSL 3 needs -legacy for them; LibreSSL (/usr/bin/openssl) uses them by default
# and rejects the flag.
legacy=(-legacy)
if [[ "$(openssl version)" == *LibreSSL* ]]; then
    legacy=()
fi
pass="hwyl-$RANDOM$RANDOM"
openssl pkcs12 -export ${legacy[@]+"${legacy[@]}"} -name "$NAME" \
    -inkey "$tmp/key.pem" -in "$tmp/cert.pem" -out "$tmp/id.p12" -passout "pass:$pass"

security import "$tmp/id.p12" -k "$KEYCHAIN" -P "$pass" -T /usr/bin/codesign
security find-identity -p codesigning "$KEYCHAIN" | grep "\"$NAME\""
echo "created identity \"$NAME\""
