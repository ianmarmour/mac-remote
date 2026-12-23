#!/bin/bash
# Sign the universal app on a fresh runner that never compiles or runs the app.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"
: "${SIGNING_CERTIFICATE:?}" "${SIGNING_CERTIFICATE_PASSWORD:?}" "${RUNNER_TEMP:?}"
[[ $APPLE_TEAM_ID =~ ^[A-Z0-9]{10}$ ]]
app="Mac Remote.app"
codesign --verify --all-architectures --strict "$app"
test "$(plutil -extract CFBundleIdentifier raw "$app/Contents/Info.plist")" = io.github.ianmarmour.mac-remote

umask 077
work=$(mktemp -d "$RUNNER_TEMP/developer-id.XXXXXXXX")
keychain="$work/signing.keychain-db"
search_list=()
while IFS= read -r previous; do
  search_list+=("$previous")
done < <(security list-keychains -d user | sed -E 's/^[[:space:]]*"//; s/"[[:space:]]*$//')
cleanup() {
  security list-keychains -d user -s "${search_list[@]}"
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -f "$work/certificate.p12"
  rmdir "$work"
}
trap cleanup EXIT
password=$(uuidgen)
printf '%s' "$SIGNING_CERTIFICATE" | base64 --decode > "$work/certificate.p12"
unset SIGNING_CERTIFICATE
security create-keychain -p "$password" "$keychain"
security set-keychain-settings "$keychain"
security unlock-keychain -p "$password" "$keychain"
# codesign resolves the fingerprint through the user's search list.
security list-keychains -d user -s "$keychain" "${search_list[@]}"
security import "$work/certificate.p12" -k "$keychain" -P "$SIGNING_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
unset SIGNING_CERTIFICATE_PASSWORD
rm -f "$work/certificate.p12"
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null
identity=$(security find-identity -v -p codesigning "$keychain" |
  grep -E "\"Developer ID Application: .* \\($APPLE_TEAM_ID\\)\"$" | awk '{print $2}')
[[ $identity =~ ^[A-Fa-f0-9]{40}$ ]]
codesign --force --options runtime --timestamp --sign "$identity" "$app"
codesign --verify --all-architectures --strict --verbose "$app"
ditto -c -k --keepParent "$app" Mac-Remote.zip
