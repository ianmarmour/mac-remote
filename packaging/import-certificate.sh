#!/bin/bash
# Imports the signing certificate on a CI runner, into a keychain that only holds this certificate.
# SIGNING_CERTIFICATE is a PKCS #12 file in Base64, and SIGNING_CERTIFICATE_PASSWORD protects it.
set -euo pipefail

keychain="$RUNNER_TEMP/signing.keychain-db"
certificate="$RUNNER_TEMP/certificate.p12"
password=$(uuidgen)

umask 077
base64 --decode <<<"$SIGNING_CERTIFICATE" >"$certificate"
trap 'rm -f "$certificate"' EXIT

security create-keychain -p "$password" "$keychain"
# Without options, this keeps the keychain unlocked.
security set-keychain-settings "$keychain"
security unlock-keychain -p "$password" "$keychain"
security import "$certificate" -k "$keychain" -P "$SIGNING_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
# Lets codesign use the key without asking.
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
security list-keychains -d user -s "$keychain" login.keychain-db
