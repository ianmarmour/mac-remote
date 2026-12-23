#!/bin/bash
# Signs the app and its installer on a disposable macOS runner.
set -euo pipefail
cd "$(dirname "$0")/.."

: "${MAC_APP_CERTIFICATE:?}" "${MAC_INSTALLER_CERTIFICATE:?}" "${MAC_CERTIFICATE_PASSWORD:?}"
: "${MAC_APP_PROFILE:?}" "${APPLE_TEAM_ID:?}" "${GITHUB_RUN_NUMBER:?}" "${GITHUB_RUN_ATTEMPT:?}"
[[ $APPLE_TEAM_ID =~ ^[A-Z0-9]{10}$ ]]
app="target/bundle/Mac Remote.app"
pkg=target/bundle/Mac-Remote.pkg
plist="$app/Contents/Info.plist"
codesign --verify --strict "$app"
bundle_id=$(plutil -extract CFBundleIdentifier raw "$plist")
test "$bundle_id" = io.github.ianmarmour.mac-remote
plutil -replace CFBundleVersion -string "$GITHUB_RUN_NUMBER.$GITHUB_RUN_ATTEMPT" "$plist"

umask 077
work=$(mktemp -d "$RUNNER_TEMP/signing.XXXXXXXX")
keychain="$work/store.keychain-db"
search_list=()
while IFS= read -r entry; do
  search_list+=("$entry")
done < <(security list-keychains -d user | sed -E 's/^[[:space:]]*"//; s/"[[:space:]]*$//')
cleanup() {
  security list-keychains -d user -s "${search_list[@]}"
  security delete-keychain "$keychain" || true
  rm -f "$work/certificate.p12" "$work/profile.plist" "$work/entitlements.plist"
  rmdir "$work"
}
trap cleanup EXIT

# TestFlight needs a distribution profile. Claim just the identifiers it
# authorizes for this app, without copying its wildcard keychain access.
profile="$app/Contents/embedded.provisionprofile"
printf '%s' "$MAC_APP_PROFILE" | base64 --decode > "$profile"
unset MAC_APP_PROFILE
# The profile ships in the root-owned app and must be readable by every user.
chmod 644 "$profile"
security cms -D -i "$profile" -o "$work/profile.plist"
entitlements="$work/entitlements.plist"
cp packaging/app-store.entitlements "$entitlements"
for name in com.apple.application-identifier com.apple.developer.team-identifier; do
  value=$(/usr/libexec/PlistBuddy -c "Print :Entitlements:$name" "$work/profile.plist")
  if [ "$name" = com.apple.application-identifier ]; then
    test "$value" = "$APPLE_TEAM_ID.$bundle_id"
  else
    test "$value" = "$APPLE_TEAM_ID"
  fi
  /usr/libexec/PlistBuddy -c "Add :$name string $value" "$entitlements"
done

password=$(uuidgen)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings "$keychain"
security unlock-keychain -p "$password" "$keychain"
security list-keychains -d user -s "$keychain" "${search_list[@]}"
for certificate in "$MAC_APP_CERTIFICATE" "$MAC_INSTALLER_CERTIFICATE"; do
  printf '%s' "$certificate" | base64 --decode > "$work/certificate.p12"
  security import "$work/certificate.p12" -k "$keychain" -P "$MAC_CERTIFICATE_PASSWORD" \
    -T /usr/bin/codesign -T /usr/bin/productbuild
  rm -f "$work/certificate.p12"
done
unset certificate MAC_APP_CERTIFICATE MAC_INSTALLER_CERTIFICATE MAC_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple: -s -k "$password" "$keychain" >/dev/null

# Resolve the team's signing identity in the temporary keychain. Pass the
# fingerprint to codesign, which looks up keys in the user's search list.
application=$(security find-identity -v -p codesigning "$keychain" |
  grep -E "\"Apple Distribution: .* \($APPLE_TEAM_ID\)\"" | awk '{print $2}')
[[ $application =~ ^[A-Fa-f0-9]{40}$ ]]
identities=$(security find-identity -v -p basic "$keychain" | cut -d '"' -f 2)
installer=$(grep -E "^(3rd Party Mac Developer Installer|Mac Installer Distribution): .* \($APPLE_TEAM_ID\)$" <<<"$identities")
codesign --force --sign "$application" --options runtime \
  --entitlements "$entitlements" "$app"
codesign --verify --all-architectures --strict --verbose \
  -R="anchor apple generic and certificate leaf[subject.OU] = \"$APPLE_TEAM_ID\" and identifier \"$bundle_id\"" "$app"
test -z "$(find "$app" -type f ! -perm -004 -print)"
productbuild --keychain "$keychain" --sign "$installer" --component "$app" /Applications "$pkg"
pkgutil --check-signature "$pkg"
