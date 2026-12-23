#!/bin/bash
# Uses the packaged application like a user: it must find an advertised Apple TV, show and hide the
# window with clicks, and keep the remote open when another application comes to the front.
set -euo pipefail
cd "$(dirname "$0")/../target/bundle"

name="Smoke Test"
patience=30
# The codes of keys.
enter=36
tab=48
escape=53
down=125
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

# Checks that the application $1 is still the active one.
expect_front() {
  local front
  front=$(osascript -l JavaScript <<'SCRIPT'
ObjC.import("AppKit");
$.NSWorkspace.sharedWorkspace.frontmostApplication.localizedName.js;
SCRIPT
  )
  if [[ $front != "$1" ]]; then
    echo "$front is active instead of $1"
    screencapture -x failure.png
    exit 1
  fi
}

# Opens the application for the first time, and answers its question with the button $1.
launch_first() {
  rm -f "$settings/settings.json"
  : >"$log"
  open --env "HOME=$home" "Mac Remote.app"
  expect "asking" "about the login item"
  sleep 1
  # The application may not be active yet, so keys could go to another one.
  osascript - "$1" <<'SCRIPT'
on run {answer}
  tell application "System Events" to tell process "Mac Remote" to click button answer of window 1
end run
SCRIPT
  expect found "$name"
}

# Opens the application again, which asks nothing, and brings another one to the front.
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

# Opens the menu of the icon.
open_menu() {
  local edges
  read -ra edges < <(icon)
  osascript -l JavaScript - "${edges[@]}" <<'SCRIPT'
ObjC.import("CoreGraphics");
function run(edges) {
  const [left, top, right, bottom] = edges.map(Number);
  const center = { x: (left + right) / 2, y: (top + bottom) / 2 };
  for (const type of [$.kCGEventMouseMoved, $.kCGEventRightMouseDown, $.kCGEventRightMouseUp]) {
    const event = $.CGEventCreateMouseEvent($(), type, center, $.kCGMouseButtonRight);
    $.CGEventPost($.kCGHIDEventTap, event);
    delay(0.1);
  }
}
SCRIPT
}

# Presses and releases the key with the code $1.
press_key() {
  osascript -l JavaScript - "$1" <<'SCRIPT'
ObjC.import("CoreGraphics");
function run([key]) {
  for (const isDown of [true, false]) {
    $.CGEventPost($.kCGHIDEventTap, $.CGEventCreateKeyboardEvent($(), Number(key), isDown));
    delay(0.1);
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

echo "The first start asks whether to open at login."
launch_first "Don’t Open"
expect "login item" "login item declined"
quit
sleep 1
# Comes last, because the application asks nothing once macOS opens it at login.
launch_first "Open at Login"
expect "login item" "login item added"
quit
sleep 1

echo "The test can tell which application is active."
osascript >/dev/null <<'SCRIPT'
tell application "Finder"
  make new Finder window
  set bounds of front window to {40, 60, 640, 460}
end tell
SCRIPT
launch
expect_front Finder
osascript -e 'tell application "System Events" to set frontmost of process "Mac Remote" to true'
sleep 1
expect_front "Mac Remote"
leave
expect_front Finder

echo "The icon toggles the window."
for visibility in Hidden Shown; do
  click_icon
  expect "window changed" $visibility
  sleep 1
done

echo "The remote takes the keys, but the other application stays active."
expect_front Finder
expect "focus changed" "has_keys=true is_active=false"
press_key "$tab"
press_key "$enter"
expect "pairing device" "$name"
expect_front Finder
click_icon
expect "window changed" Hidden
expect "focus changed" "has_keys=false is_active=false"
quit

echo "The remote of a paired Apple TV stays when another application comes to the front."
cat >"$settings/settings.json" <<SETTINGS
{
  "last_device": "$name",
  "login_decided": true,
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
click_icon
expect "window changed" Hidden

echo "Clicks on the glass keep the remote open, also where nothing is drawn on it."
sleep 1
click_icon
expect "window changed" Shown
sleep 1
click_window -45 388
click_window -60 100
sleep 1
expect "window changed" Shown
expect_front Finder
screencapture -x remote.png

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

echo "A click at the top of the remote shows the list, and the other application stays active."
click_icon
expect "window changed" Shown
sleep 1
click_window 0 30
sleep 1
expect "window changed" Shown
expect_front Finder
screencapture -x setup.png
quit

echo "At login, the application only shows its icon."
launch_at_login
for message in "opened at login" "icon moved"; do expect "$message" "$message"; done
expect_front Finder
click_icon
expect "window changed" Shown
sleep 1
click_icon
expect "window changed" Hidden
sleep 1

echo "The menu opens without the remote."
changes=$(grep -c "window changed" "$log")
open_menu
sleep 1
press_key "$escape"
sleep 1
if (($(grep -c "window changed" "$log") != changes)); then
  echo "a right click on the icon also shows the remote"
  exit 1
fi

echo "The menu quits the application, which doesn't crash."
open_menu
sleep 1
# Move through Support and Privacy Policy to Quit.
press_key "$down"
press_key "$down"
press_key "$down"
press_key "$enter"
trap 'cat "$log"; kill $advertisement' EXIT
SECONDS=0
while pgrep -f "$PWD/Mac Remote.app" >/dev/null; do
  if ((SECONDS > patience)); then
    echo "the application still runs"
    screencapture -x failure.png
    exit 1
  fi
  sleep 0.2
done
# macOS needs a moment to write a report.
sleep 5
if compgen -G "$HOME/Library/Logs/DiagnosticReports/mac-remote*" >/dev/null; then
  echo "the application crashed"
  cat "$HOME"/Library/Logs/DiagnosticReports/mac-remote* | head -100
  exit 1
fi
