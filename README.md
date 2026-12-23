# Mac Remote

Controls the Apple TVs on the local network from the menu bar of a Mac.

<img src="docs/images/remote.png" alt="The remote" width="320">

## Installation

1. Download `Mac-Remote.zip` from the [latest release](https://github.com/ianmarmour/mac-remote/releases/latest), open it, and move Mac Remote to the Applications folder.
2. Open Mac Remote. macOS blocks it the first time, because Apple has not notarized it.
3. In System Settings › Privacy & Security, click Open Anyway.
4. When macOS asks, allow Mac Remote to find devices on the local network.

It needs macOS 13 or later, and an Apple TV HD or Apple TV 4K.

## Usage

Click the icon in the menu bar to show or hide the remote. The first time, select an Apple TV and enter the code it shows. After that, the remote connects by itself. It stays open until you click the icon again; if it is behind another window, the first click brings it to the front.

| Action | Pointer | Keyboard |
| --- | --- | --- |
| Move | Click the edge of the clickpad | Arrow keys |
| Select | Click the center of the clickpad | Return |
| Swipe | Drag on the clickpad | |
| Back | ‹ | Escape or Delete |
| Home | Television | H |
| Play or pause | ⏯ | Space |
| Change the volume | − and + | `-` and `=` |
| Sleep or wake up | Power symbol | |

Hold a control to hold the button on the remote. When a text field has focus on the Apple TV, type on the Mac to fill it in.

An Apple TV that is missing or can't be paired has one of these causes:

- Local network access is off for Mac Remote in System Settings › Privacy & Security › Local Network.
- The AirPlay settings of the Apple TV only let people in its home connect.
- The Apple TV has a new name. Pair it again.

To keep the icon in the menu bar after a restart, add Mac Remote in System Settings › General › Login Items. To quit, right-click the icon.

To remove a Mac, open Remotes and Devices in the settings of the Apple TV.

## Development

Run the application:

```sh
cargo run --release
```

Build the application bundle:

```sh
packaging/bundle.sh
```

Pushing a tag such as `v1.2.3` that matches the version publishes a release, with the message of the tag as its notes.

## Dependencies

| Dependency | Version | Platform | Needed for |
| --- | --- | --- | --- |
| Rust | 1.97.0 | macOS | Compiling |
| Xcode Command Line Tools | 15+ | macOS | Linking, signing |
