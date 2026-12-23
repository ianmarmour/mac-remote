#!/bin/bash
# Uses the packaged application like a user: it must find an advertised Apple TV, show and hide the
# window with clicks, and keep the remote open when another application comes to the front.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"

name="Smoke Test"
patience=30
home=$(mktemp -d)
log="$home/Library/Logs/Mac Remote.log"
settings="$home/Library/Application Support/Mac Remote"
mkdir -p "$(dirname "$log")" "$settings"

# Waits until the last message in the log that contains $1 also contains $2.
expect() {
  SECONDS=0
  until [[ $(grep "$1" "$log" | tail -1) == *"$2"* ]]; do
    if ((SECONDS > patience)); then
      echo "the log doesn't say: $1 $2"
      screencapture -x failure.png
      exit 1
    fi
    sleep 0.2
  done
}

# Opens the application, and brings another one to the front.
launch() {
  : >"$log"
  open --env "HOME=$home" "Mac Remote.app"
  expect found "$name"
  sleep 2
  leave
}

# Opens the application like macOS does at login, which says so in the first event.
launch_at_login() {
  : >"$log"
  cat >"$home/login.swift" <<'SCRIPT'
import AppKit

let event = NSAppleEventDescriptor(
  eventClass: AEEventClass(kCoreEventClass),
  eventID: AEEventID(kAEOpenApplication),
  targetDescriptor: nil,
  returnID: AEReturnID(kAutoGenerateReturnID),
  transactionID: AETransactionID(kAnyTransactionID)
)
let reason = NSAppleEventDescriptor(enumCode: OSType(keyAELaunchedAsLogInItem))
event.setParam(reason, forKeyword: AEKeyword(keyAEPropData))
let configuration = NSWorkspace.OpenConfiguration()
configuration.appleEvent = event
configuration.environment = ["HOME": CommandLine.arguments[2]]
let application = URL(fileURLWithPath: CommandLine.arguments[1])
NSWorkspace.shared.openApplication(at: application, configuration: configuration) { _, error in
  if let error { print(error) }
  exit(error == nil ? 0 : 1)
}
dispatchMain()
SCRIPT
  swift "$home/login.swift" "$PWD/Mac Remote.app" "$home"
  expect found "$name"
  sleep 2
}

# Chooses the first item in the menu of the icon with the keyboard.
choose_first_item() {
  local edges
  read -ra edges < <(icon)
  osascript -l JavaScript - "${edges[@]}" <<'SCRIPT'
ObjC.import("CoreGraphics");
function run(edges) {
  const [left, top, right, bottom] = edges.map(Number);
  const center = { x: (left + right) / 2, y: (top + bottom) / 2 };
  const post = (event) => {
    $.CGEventPost($.kCGHIDEventTap, event);
    delay(0.1);
  };
  for (const type of [$.kCGEventMouseMoved, $.kCGEventRightMouseDown, $.kCGEventRightMouseUp]) {
    post($.CGEventCreateMouseEvent($(), type, center, $.kCGMouseButtonRight));
  }
  delay(1);
  const [arrowDown, enter] = [125, 36];
  for (const key of [arrowDown, enter]) {
    for (const isDown of [true, false]) post($.CGEventCreateKeyboardEvent($(), key, isDown));
  }
}
SCRIPT
}

# Quits the application, and prints its log.
quit() {
  cat "$log"
  pkill -f "$PWD/Mac Remote.app"
}

# Turns to another application.
leave() {
  osascript -e 'tell application "Finder" to activate'
  sleep 1
}

# Prints the left, top, right, and bottom edges of the icon, which are in the log.
icon() {
  sed -nE 's/.*icon=\[\[([0-9.-]+) ([0-9.-]+)\] - \[([0-9.-]+) ([0-9.-]+)\]\].*/\1 \2 \3 \4/p' "$log" |
    tail -1
}

# Clicks the icon.
click_icon() {
  local edges
  read -ra edges < <(icon)
  click "${edges[@]}"
}

# Clicks the window $1 points to the right of the center of the icon, and $2 points below the icon.
click_window() {
  local left right bottom
  read -r left _ right bottom < <(icon)
  click "$(bc <<<"$left + $1")" "$(bc <<<"$bottom + $2")" \
    "$(bc <<<"$right + $1")" "$(bc <<<"$bottom + $2")"
}

# Clicks the center of the area with the given left, top, right, and bottom edges.
click() {
  osascript -l JavaScript - "$@" <<'SCRIPT'
ObjC.import("CoreGraphics");
function run(edges) {
  const [left, top, right, bottom] = edges.map(Number);
  const center = { x: (left + right) / 2, y: (top + bottom) / 2 };
  for (const type of [$.kCGEventMouseMoved, $.kCGEventLeftMouseDown, $.kCGEventLeftMouseUp]) {
    const event = $.CGEventCreateMouseEvent($(), type, center, $.kCGMouseButtonLeft);
    $.CGEventPost($.kCGHIDEventTap, event);
    delay(0.1);
  }
}
SCRIPT
}

# Prints every new opacity of the window for a few seconds, from 0 to 1.
watch_opacity() {
  osascript -l JavaScript <<'SCRIPT'
ObjC.import("CoreGraphics");
function run() {
  const seen = [];
  const end = Date.now() + 4000;
  while (Date.now() < end) {
    const list = $.CGWindowListCopyWindowInfo($.kCGWindowListOptionOnScreenOnly, $.kCGNullWindowID);
    // The icon is a window, too.
    const window = ObjC.deepUnwrap(ObjC.castRefToObject(list)).find(
      (window) => window.kCGWindowOwnerName === "Mac Remote" && window.kCGWindowBounds.Height > 100,
    );
    const opacity = window ? window.kCGWindowAlpha.toFixed(2) : "gone";
    if (seen.at(-1) !== opacity) seen.push(opacity);
    delay(0.01);
  }
  return seen.join(" ");
}
SCRIPT
}

# The system of the runner may reduce motion, which skips the animations.
defaults write com.apple.universalaccess reduceMotion -bool false || true

dns-sd -R "$name" _companion-link._tcp local 49152 rpMd=AppleTV14,1 rpFl=0x36782 >/dev/null &
advertisement=$!
trap 'quit; kill $advertisement' EXIT

echo "The icon toggles the window."
launch
screencapture -x setup.png
for visibility in Hidden Shown Hidden; do
  click_icon
  expect "window changed" $visibility
  sleep 1
done
quit

echo "The remote of a paired Apple TV stays when another application comes to the front."
cat >"$settings/settings.json" <<SETTINGS
{
  "last_device": "$name",
  "devices": {
    "$name": {
      "device_id": "00000000-0000-0000-0000-000000000001",
      "device_public_key": "$(printf "22%.0s" {1..32})",
      "client_id": "00000000-0000-0000-0000-000000000002",
      "client_secret_key": "$(printf "11%.0s" {1..32})"
    }
  }
}
SETTINGS
launch
for visibility in Hidden Shown; do
  click_icon
  expect "window changed" $visibility
  sleep 1
done
leave
expect "window changed" Shown
screencapture -x remote.png
click_icon
expect "window changed" Hidden

echo "Clicks on the glass keep the remote open, also where nothing is drawn on it."
sleep 1
click_icon
expect "window changed" Shown
sleep 1
click_window -60 100
click_window -45 388
sleep 1
expect "window changed" Shown

echo "A click between the pieces of glass hides the remote."
click_window 0 55
expect "window changed" Hidden

echo "A click on the desktop fades the remote out."
sleep 1
click_icon
expect "window changed" Shown
watch_opacity >opacity.txt &
watcher=$!
sleep 1
click 0 300 200 500
expect "window changed" Hidden
wait $watcher
cat opacity.txt
if [[ $(grep "appearance changed" "$log" | tail -1) == *"motion: Reduced"* ]]; then
  echo "The system still reduces motion, so there is no animation."
  grep -x "1.00 gone" opacity.txt
else
  grep -E "^1.00 0\..* gone$" opacity.txt
fi
quit

echo "At login, the application only shows its icon."
launch_at_login
for message in "opened at login" "icon moved"; do expect "$message" "$message"; done
click_icon
expect "window changed" Shown
sleep 1
click_icon
expect "window changed" Hidden
sleep 1

echo "The menu changes whether the application opens at login."
changes=$(grep -c "window changed" "$log")
for choice in Open StayClosed; do
  choose_first_item
  expect "login item" "login item changed choice=$choice"
  sleep 1
done
if (($(grep -c "window changed" "$log") != changes)); then
  echo "a right click on the icon also shows the remote"
  exit 1
fi
