# Mac Remote app

[`mac-remote`](src/main.rs) runs the macOS menu bar app. It uses [`companion`](../companion/README.md) for Apple TV discovery, pairing, and control.

## How input reaches the TV

The [interface](src/interface.rs) draws the device list, pairing prompt, or remote from the latest `Snapshot`. It turns clicks and keystrokes into `Command` values. The [controller](src/controller.rs) processes those commands on a separate thread and requests a repaint when it publishes a new snapshot.

| To change | Start here |
| --- | --- |
| Swipes and keyboard shortcuts | [Clickpad](src/interface/clickpad.rs) and [keys](src/interface/keys.rs) |
| Pairing, reconnects, and device selection | [Controller state machine](src/controller/machine.rs) |
| Window placement, focus, and visibility | [Menu bar](src/menu_bar.rs) and [panel](src/panel.rs) |
| Right-click menu and login prompt | [Status icon](src/status_icon.rs) and [login](src/login.rs) |
| Saved pairings and preferences | [Settings](src/settings.rs) |

## Run and test

Launch the app from the workspace on macOS.

```sh
cargo run --locked -p mac-remote --release
```

The [controller tests](tests/controller.rs) use a simulated Apple TV and temporary settings. You can run them without pairing a device.

```sh
cargo test --locked -p mac-remote --lib --bins
cargo test --locked -p mac-remote --test controller
```

[Setup and controls](../../README.md) · [Design notes](../../docs/design.md)
