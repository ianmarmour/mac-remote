#!/bin/bash
# winit used to link private WindowServer APIs even when blur was disabled.
set -euo pipefail
binary=${1:?Specify the universal Mac Remote executable}
status=0
for arch in arm64 x86_64; do
  lipo "$binary" -verify_arch "$arch"
  imports=$(nm -arch "$arch" -u "$binary")
  if grep -E '_(CGSSetWindowBackgroundBlurRadius|CGSMainConnectionID)([[:space:]]|$)' <<<"$imports" >&2; then
    echo "Found private WindowServer imports in $arch" >&2
    status=1
  fi
done
exit "$status"
