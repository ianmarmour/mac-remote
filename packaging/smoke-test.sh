#!/bin/bash
# Launches the packaged application, and checks that it finds an advertised Apple TV and stays up.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"

name="Smoke Test"
log="$HOME/Library/Logs/Mac Remote.log"
patience=30

dns-sd -R "$name" _companion-link._tcp local 49152 rpMd=AppleTV14,1 rpFl=0x36782 >/dev/null &
advertisement=$!
trap 'kill $advertisement; pkill -x mac-remote' EXIT

open "Mac Remote.app"
SECONDS=0
until grep --quiet "found.*$name" "$log"; do
  if ((SECONDS > patience)); then
    echo "the application didn't find the Apple TV"
    screencapture -x window.png
    cat "$log"
    exit 1
  fi
  sleep 1
done
sleep 2
screencapture -x window.png
pgrep -x mac-remote
cat "$log"
