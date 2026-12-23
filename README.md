# Mac Remote

Controls the Apple TVs on the local network from the menu bar of a Mac.

<img src="docs/images/remote.png" alt="The remote under its icon in the menu bar" width="500">

## Installation

1. Download `Mac-Remote.zip` from the [latest release](https://github.com/ianmarmour/mac-remote/releases/latest), open it, and move Mac Remote to the Applications folder.
2. Open Mac Remote, and allow it to find devices on the local network when macOS asks.

It needs macOS 13 or later, and an Apple TV HD or Apple TV 4K.

## Usage

Click the icon in the menu bar to show or hide the remote. The first time, select an Apple TV and enter the code it shows. After that, the remote connects by itself. It stays above other windows until you click the icon again or anything else outside the remote.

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

Mac Remote asks on its first start whether to open at login. To change that later, open System Settings › General › Login Items. To quit, right-click the icon.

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

Pushing a tag such as `v1.2.3` that matches the version publishes a release, with the message of the tag as its notes. The release is signed and notarized, which needs a membership in the Apple Developer Program and these secrets in the repository:

| Secret | Content |
| --- | --- |
| `SIGNING_CERTIFICATE` | Developer ID Application certificate with its private key, as a `.p12` file in Base64 |
| `SIGNING_CERTIFICATE_PASSWORD` | Password of the `.p12` file |
| `NOTARY_KEY` | Content of the `.p8` file of an App Store Connect team key with the Developer role |
| `NOTARY_KEY_ID` | ID of the team key |
| `NOTARY_ISSUER_ID` | Issuer ID of the team keys |

### Mac App Store

Run [Mac App Store](https://github.com/ianmarmour/mac-remote/actions/workflows/mac-app-store.yml) from `main`. The default `package` action signs the sandboxed app and saves `Mac-Remote.pkg` as an artifact. Choose `validate` to check it with Apple or `upload` to validate and then send it to App Store Connect. Each run uses the Cargo version and a separate build number. Only the upload option delivers a build. Choose the build and submit it for review in App Store Connect.

Before validation or upload, register `io.github.ianmarmour.mac-remote` and create its macOS app record in App Store Connect. For a new version, update the workspace version in `Cargo.toml` and the lockfile.

Restrict the `mac-app-store` GitHub environment to the `main` branch. Set its `APPLE_TEAM_ID` variable and store these values as environment secrets.

| Secret | Content |
| --- | --- |
| `MAC_APP_CERTIFICATE` | Apple Distribution identity with its private key, exported as a Base64-encoded `.p12` |
| `MAC_APP_PROFILE` | Base64-encoded Mac App Store Connect `.provisionprofile` matching the bundle ID and Apple Distribution certificate |
| `MAC_INSTALLER_CERTIFICATE` | Mac Installer Distribution identity with its private key, exported as a Base64-encoded `.p12` |
| `MAC_CERTIFICATE_PASSWORD` | Shared export password for these two files |
| `APP_STORE_KEY` | Contents of the App Store Connect Developer team key's `.p8` file |
| `APP_STORE_KEY_ID` | Key ID |
| `APP_STORE_ISSUER_ID` | Issuer ID |

The last three secrets are only used for validation and upload. Keep all credentials outside the checkout. Renew the distribution profile with the app certificate so builds remain eligible for [TestFlight](https://developer.apple.com/documentation/technotes/tn3125-inside-code-signing-provisioning-profiles).

## Dependencies

| Dependency | Version | Platform | Needed for |
| --- | --- | --- | --- |
| Rust | 1.97.0 | macOS | Compiling |
| Xcode Command Line Tools | 15+ | macOS | Linking, signing |
