<p align="center">
  <img src="docs/images/header.png" alt="Mac Remote - For Apple TV" width="100%">
</p>

<p align="center">
  <strong>Control your Apple TV from the Mac menu bar.</strong><br>
  Pause a movie, swipe through apps, or type a search with your Mac keyboard.
</p>

<p align="center">
  <img src="docs/images/choose-a-tv.jpg" alt="Choose a TV lists an Apple TV 4K discovered on the local network" width="49%">
  <img src="docs/images/remote.jpg" alt="Connected Apple TV remote with clickpad, playback, power, and volume controls" width="49%">
</p>

<p align="center">
  <a href="https://mac-remote.app/#download">Downloads</a> ·
  <a href="#controls">Controls</a> ·
  <a href="https://mac-remote.app/#support">Support</a> ·
  <a href="https://mac-remote.app/#privacy">Privacy</a>
</p>

## Get started

You need **macOS 13 or later** on an Apple silicon or Intel Mac, and an **Apple TV HD or Apple TV 4K** on the same local network.

1. Check [download availability](https://mac-remote.app/#download) or [build from source](#build-from-source). For a GitHub release, unzip `Mac-Remote.zip` and move **Mac Remote** into Applications.
2. Open Mac Remote. Choose whether to open it at login and allow local network access when prompted.
3. Click the remote icon in the menu bar. Under **Choose a TV**, select your Apple TV and enter the four-digit code it displays.

Mac Remote remembers your pairing. It connects directly to the TV without an account, a cloud service, or a companion app on the TV.

## Controls

| Action | Mouse or trackpad | Keyboard |
| --- | --- | --- |
| Navigate | Click an edge of the clickpad or drag to swipe | Arrow keys |
| Select | Click the center | Return |
| Go back | Click the back arrow | Esc or Delete |
| Home | Click the TV button | H |
| Play or pause | Click the play/pause button | Space |
| Adjust volume | Click − or + | `-` or `=` |
| Sleep or wake | Click the power button | — |

To search, select a text field on the TV. When **Type on Apple TV** appears, type on your Mac. Press Return or Esc to go back to remote shortcuts. Volume control depends on your audio setup.

**TV missing?** Check that both devices are on the same network. On macOS 15 or later, check **System Settings › Privacy & Security › Local Network**. The [support guide](https://mac-remote.app/#support) covers pairing restrictions and login preferences.

## Build from source

On a Mac with Xcode Command Line Tools and [rustup](https://rustup.rs/), run this command from the repository root. The [toolchain file](rust-toolchain.toml) pins Rust.

```sh
cargo run --locked --release -p mac-remote
```

To build a universal app for local use, run `packaging/bundle.sh`. It writes `target/bundle/Mac Remote.app` and a ZIP with an ad hoc signature. [GitHub releases](https://github.com/ianmarmour/mac-remote/releases) use Developer ID signing and Apple notarization.

## Project guide

- [Contributing](CONTRIBUTING.md) covers setup, tests, and bug reports.
- [App](crates/mac-remote/README.md) and [Companion Link](crates/companion/README.md) explain the two Rust crates.
- [Design](docs/design.md) follows a command from the menu bar to the TV.
- [Release guide](docs/releasing.md) covers GitHub downloads and Mac App Store builds.

[MIT license](LICENSE) · Mac Remote is an independent project and is unaffiliated with Apple Inc.
