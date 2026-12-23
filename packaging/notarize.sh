#!/bin/bash
# Reuse the main-only App Store Connect team key without giving it to the build or tests.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"
: "${APP_STORE_KEY:?}" "${APP_STORE_ISSUER_ID:?}" "${RUNNER_TEMP:?}"
[[ $APPLE_TEAM_ID =~ ^[A-Z0-9]{10}$ && $APP_STORE_KEY_ID =~ ^[A-Z0-9]+$ ]]
app="Mac Remote.app"
archive=Mac-Remote.zip
codesign --verify --strict --all-architectures --verbose \
  -R="anchor apple generic and identifier \"io.github.ianmarmour.mac-remote\" and certificate leaf[subject.OU] = \"$APPLE_TEAM_ID\" and certificate leaf[field.1.2.840.113635.100.6.1.13] exists" "$app"

umask 077
work=$(mktemp -d "$RUNNER_TEMP/notarize.XXXXXXXX")
key="$work/AuthKey_$APP_STORE_KEY_ID.p8"
trap 'rm -f "$key"; rmdir "$work"' EXIT
printf '%s\n' "$APP_STORE_KEY" > "$key"
unset APP_STORE_KEY
credentials=(--key "$key" --key-id "$APP_STORE_KEY_ID" --issuer "$APP_STORE_ISSUER_ID")
result=$(xcrun notarytool submit "$archive" "${credentials[@]}" --wait --timeout 30m --output-format plist)
status=$(plutil -extract status raw - <<<"$result")
echo "Apple notarization status: $status"
if [[ $status != Accepted ]]; then
  xcrun notarytool log "$(plutil -extract id raw - <<<"$result")" "${credentials[@]}"
  exit 1
fi
xcrun stapler staple "$app"
ditto -c -k --keepParent "$app" "$archive"
