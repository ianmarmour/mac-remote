#!/bin/bash
# Signs the app and its installer on a disposable macOS runner.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${MAC_APP_CERTIFICATE:?}" "${MAC_INSTALLER_CERTIFICATE:?}" "${MAC_CERTIFICATE_PASSWORD:?}"
: "${APPLE_TEAM_ID:?}" "${GITHUB_RUN_NUMBER:?}" "${GITHUB_RUN_ATTEMPT:?}"
[[ $APPLE_TEAM_ID =~ ^[A-Z0-9]{10}$ ]]
app="target/bundle/Mac Remote.app"
pkg=target/bundle/Mac-Remote.pkg
plist="$app/Contents/Info.plist"
codesign --verify --strict "$app"
test "$(plutil -extract CFBundleIdentifier raw "$plist")" = io.github.ianmarmour.mac-remote
plutil -replace CFBundleVersion -string "$GITHUB_RUN_NUMBER.$GITHUB_RUN_ATTEMPT" "$plist"

umask 077
work=$(mktemp -d "$RUNNER_TEMP/signing.XXXXXXXX")
keychain="$work/store.keychain-db"
cleanup() {
  security delete-keychain "$keychain" || true
  rm -f "$work/certificate.p12"
  rmdir "$work"
}
trap cleanup EXIT
password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security unlock-keychain -p "$password" "$keychain"
for certificate in "$MAC_APP_CERTIFICATE" "$MAC_INSTALLER_CERTIFICATE"; do
  printf '%s' "$certificate" | base64 --decode > "$work/certificate.p12"
  security import "$work/certificate.p12" -k "$keychain" -P "$MAC_CERTIFICATE_PASSWORD" \
    -T /usr/bin/codesign -T /usr/bin/productbuild
  rm -f "$work/certificate.p12"
done
unset certificate MAC_APP_CERTIFICATE MAC_INSTALLER_CERTIFICATE MAC_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null

# Match the certificate names used by Apple, including the legacy installer prefix.
identities=$(security find-identity -v -p basic "$keychain" | cut -d '"' -f 2)
application=$(grep -E "^Apple Distribution: .* \($APPLE_TEAM_ID\)$" <<<"$identities")
installer=$(grep -E "^(3rd Party Mac Developer Installer|Mac Installer Distribution): .* \($APPLE_TEAM_ID\)$" <<<"$identities")
codesign --force --keychain "$keychain" --sign "$application" --options runtime \
  --entitlements packaging/app-store.entitlements "$app"
codesign --verify --strict --verbose "$app"
productbuild --keychain "$keychain" --sign "$installer" --component "$app" /Applications "$pkg"
pkgutil --check-signature "$pkg"
