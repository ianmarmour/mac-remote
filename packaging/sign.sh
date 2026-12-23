#!/bin/bash
# Signs the packaged application with a Developer ID, lets Apple notarize it, and packs it again.
# NOTARY_KEY_FILE, NOTARY_KEY_ID, and NOTARY_ISSUER_ID name a team key for App Store Connect.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"

application="Mac Remote.app"
archive=Mac-Remote.zip
credentials=(--key "$NOTARY_KEY_FILE" --key-id "$NOTARY_KEY_ID" --issuer "$NOTARY_ISSUER_ID")

codesign --force --options runtime --timestamp --sign "Developer ID Application" "$application"
codesign --verify --strict --verbose "$application"
ditto -c -k --keepParent "$application" "$archive"

result=$(xcrun notarytool submit "$archive" "${credentials[@]}" --wait --timeout 30m --output-format plist)
status=$(plutil -extract status raw - <<<"$result")
if [ "$status" != Accepted ]; then
  echo "Apple's answer: $status"
  xcrun notarytool log "$(plutil -extract id raw - <<<"$result")" "${credentials[@]}"
  exit 1
fi

# Attaches Apple's answer, so that the application also opens without a network connection.
xcrun stapler staple "$application"
spctl --assess --type execute --verbose "$application"
ditto -c -k --keepParent "$application" "$archive"
