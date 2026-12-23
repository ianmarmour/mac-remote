#!/bin/bash
# Builds the application for Apple silicon and Intel, and packs it into target/bundle/Mac-Remote.zip.
set -euo pipefail
cd "$(dirname "$0")/.."

output=target/bundle
contents="$output/Mac Remote.app/Contents"
iconset="$output/AppIcon.iconset"

rm -rf "$output"
mkdir -p "$contents/MacOS" "$contents/Resources" "$iconset"

MACOSX_DEPLOYMENT_TARGET=$(plutil -extract LSMinimumSystemVersion raw packaging/Info.plist)
export MACOSX_DEPLOYMENT_TARGET
rustup target add {aarch64,x86_64}-apple-darwin
cargo build --locked --release --package mac-remote --target={aarch64,x86_64}-apple-darwin
lipo -create -output "$contents/MacOS/mac-remote" \
  target/{aarch64,x86_64}-apple-darwin/release/mac-remote
packaging/check-macos-apis.sh "$contents/MacOS/mac-remote"

# macOS puts icons that it considers irregular on a gray tile, which happens to this one in smaller
# sizes. It derives them from the larger ones instead.
for size in 128 256 512; do
  sips --resampleHeightWidth $size $size packaging/icon.png \
    --out "$iconset/icon_${size}x$size.png" >/dev/null
  sips --resampleHeightWidth $((size * 2)) $((size * 2)) packaging/icon.png \
    --out "$iconset/icon_${size}x$size@2x.png" >/dev/null
done
iconutil --convert icns --output "$contents/Resources/AppIcon.icns" "$iconset"

version=$(cargo pkgid --package mac-remote | sed 's/.*[#@]//')
cp packaging/Info.plist "$contents/Info.plist"
plutil -insert CFBundleShortVersionString -string "$version" "$contents/Info.plist"
plutil -insert CFBundleVersion -string "$version" "$contents/Info.plist"

# Apple silicon only runs signed code. This signature names no developer, but it restricts the
# application like the one of a release.
codesign --force --options runtime --sign - "$output/Mac Remote.app"
codesign --verify --strict --verbose "$output/Mac Remote.app"
ditto -c -k --keepParent "$output/Mac Remote.app" "$output/Mac-Remote.zip"
