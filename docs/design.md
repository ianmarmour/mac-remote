# How Mac Remote works

[Mac Remote](../README.md) runs in the macOS menu bar. The [app crate](../crates/mac-remote/README.md) owns the interface and connection state. The [Companion Link client](../crates/companion/README.md) discovers nearby Apple TVs, pairs with them, and exchanges commands over the local network.

A Mac can remember several TVs. Only one TV receives commands at a time, and nothing needs to be installed on the TV.

```mermaid
flowchart LR
  UI["Menu bar and remote"] -->|Commands| C["Controller"]
  C -->|Snapshots| UI
  D["Bonjour discovery"] -->|Device changes| C
  C <--> S[("Local settings")]
  C <--> P["Companion Link client"]
  P <-->|Encrypted TCP session| TV["Apple TV"]
  TV -->|Service announcements| D
```

## From a click to a command

1. The [clickpad](../crates/mac-remote/src/interface/clickpad.rs) distinguishes a press, a hold, and a swipe. The [keyboard handler](../crates/mac-remote/src/interface/keys.rs) maps shortcuts to the same button events and releases held buttons when focus changes.
2. The [controller](../crates/mac-remote/src/controller/machine.rs) processes commands on its own thread. Pairing and connecting run on short-lived workers so a slow TV cannot block the interface.
3. The [session](../crates/companion/src/session.rs) sends the command. A reader thread routes replies by transfer ID and reports power changes, text focus, and disconnects. A request times out after five seconds.
4. The controller publishes a snapshot and asks the interface to repaint. The interface renders the TV picker, code prompt, or remote from that snapshot.

The clickpad treats movement beyond eight points as a swipe. Holding for 250 milliseconds without crossing that threshold starts a button hold. The [message reference](#messages) lists the requests and events behind each control.

## Discovery and pairing

[Discovery](../crates/companion/src/discovery.rs) browses `_companion-link._tcp.local.` over Bonjour and looks for an `rpMd` model beginning with `AppleTV`. In the `rpFl` flags, `0x4000` allows code pairing and `0x04` restricts access to the TV’s home. The picker explains when pairing is off. If no TVs appear, it points to [local network access](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy).

Selecting an unpaired TV starts [pair setup](../crates/companion/src/pairing.rs). The TV displays a four-digit code. An incorrect code restarts setup with a new code. The controller saves the pairing only after it verifies a connection with the new credentials.

The [handshakes](#handshakes) use HomeKit-style pairing messages carried over Companion Link. Each connection establishes fresh encryption keys. The TV receives remote commands only after the session authenticates.

## Reconnection and text input

| Event | What happens |
| --- | --- |
| Hide the remote | The controller closes the session and clears text focus. |
| Reopen after a healthy connection | The remote initially shows the previous state. The controller queues commands for up to three seconds and sends them in order if the connection returns in time. |
| Connection fails or resume takes too long | The queue is discarded. The interface shows the connection state, and stale inputs cannot replay later. |
| Unexpected disconnect | The controller retries after 1, 2, 4, and 8 seconds, then every 15 seconds. |
| Idle connection | After 15 seconds of inactivity, a power query checks that the TV still responds. |
| TV rejects a saved pairing | The controller forgets that pairing so the user can pair again. |

When the TV reports a focused text field, the [remote](../crates/mac-remote/src/interface/remote.rs) focuses **Type on Apple TV**. The editor mirrors the TV’s text while allowing local edits to run ahead of the connection. The controller skips edits superseded by newer ones. The session reopens text input to read the state of a field that already has focus.

## macOS integration

- **Menu bar.** The [status item](../crates/mac-remote/src/status_icon.rs) toggles the remote. Its right-click menu offers Support, Privacy Policy, and Quit. On macOS 27 the app also tracks the status item’s [expanded interface session](https://developer.apple.com/documentation/appkit/nsstatusitem/expandedinterfacedelegate).
- **Focus.** A [nonactivating panel](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/nonactivatingpanel) lets the remote receive keys while the previous app stays active. The [window adapter](../crates/mac-remote/src/overlay.rs) handles this for the window created by winit 0.30. Revisit the adapter when updating winit.
- **Appearance.** The transparent egui window sits above a second window that draws [glass](../crates/mac-remote/src/glass.rs). On macOS 26 and later it uses [NSGlassEffectView](https://developer.apple.com/documentation/appkit/nsglasseffectview). Earlier systems use NSVisualEffectView. The interface follows the system’s contrast, transparency, and motion preferences.
- **Login.** On first launch the [login prompt](../crates/mac-remote/src/login.rs) asks before registering the app with [SMAppService](https://developer.apple.com/documentation/servicemanagement/smappservice). A login launch leaves the remote hidden until the user clicks its icon.

## Local data

[Settings](../crates/mac-remote/src/settings.rs) include the last TV, the login decision, and pairing credentials keyed by the TV’s Bonjour name. Renaming a TV can require a new pairing. The app writes an owner-only settings file atomically and preserves unreadable JSON separately.

| Data | Location relative to the app’s home directory |
| --- | --- |
| Saved pairings | `Library/Application Support/Mac Remote/settings.json` |
| Latest session log | `Library/Logs/Mac Remote.log` |

The Mac App Store build uses its sandbox container. The GitHub build uses the user’s home directory. Switching channels can therefore require pairing again.

The settings file contains private keys. Anyone with access to those keys may control a paired TV. Remove the Mac from **Settings › Remotes and Devices** on the TV to revoke its pairing. The local log may contain device names and addresses. The app sends no telemetry. See the [privacy policy](https://mac-remote.app/#privacy) for details.

## Scope and testing

The remote supports Apple TV HD and Apple TV 4K. It uses Companion Link for navigation, playback, volume, power, and text entry. It does not bundle Python, run an app on tvOS, or require a separate AirPlay session for artwork or now-playing metadata.

The [test guide](../CONTRIBUTING.md) covers the headless interface, simulated device, and packaged app. The simulator can exercise a dropped connection or a rejected pairing consistently. The controller tests also measure time from a button command to receipt on loopback, with a 20 ms limit at the 99th percentile.

Real hardware is still needed to confirm discovery, behavior across tvOS versions, and volume control with a particular audio setup. See the [release guide](releasing.md) for signing and distribution checks.

## Protocol reference

The implementation draws on the [pyatv protocol notes](https://pyatv.dev/documentation/protocols/#companion-link) and [Companion Link implementation](https://github.com/postlund/pyatv/blob/v0.18.0/pyatv/protocols/companion/__init__.py). OPACK encodes message dictionaries. TLV8 encodes the pairing data inside them.

### Frames

| Bytes | Field |
| --- | --- |
| 1 | Frame type (`3` starts pair-setup, `4` continues it, `5` starts pair-verify, `6` continues it, `8` carries encrypted OPACK) |
| 3 | Payload length, big endian, including the 16-byte tag when encrypted |
| n | OPACK payload |

Encrypted payloads use a 12-byte little-endian counter nonce for each direction, starting at 0, with the 4 header bytes as associated data. Keys come from HKDF-SHA512 over the pair-verify shared secret with an empty salt and the info strings `ClientEncrypt-main` and `ServerEncrypt-main`.

### Handshakes

Every message is an OPACK dictionary whose `_pd` entry holds TLV8 data.

| Step | Sender | Pair-setup | Pair-verify |
| --- | --- | --- | --- |
| M1 | Mac | Method | X25519 public key |
| M2 | Apple TV | Salt, SRP public key | X25519 public key, encrypted identifier and signature |
| M3 | Mac | SRP public key, proof | Encrypted identifier and signature |
| M4 | Apple TV | Proof | Empty, or an error |
| M5 | Mac | Encrypted identifier, Ed25519 public key, signature, name | |
| M6 | Apple TV | Encrypted identifier, Ed25519 public key, signature | |

### Messages

Every message has an identifier `_i`, a type `_t` (1 event, 2 request, 3 response), a transfer ID `_x`, and content `_c`. A failed response carries `_em`.

| Identifier | Type | Content | Purpose |
| --- | --- | --- | --- |
| `_systemInfo` | Request | Client name, model, identifiers | Introduce the client |
| `_touchStart` | Request | `_width` 1000, `_height` 1000 | Register the touch surface |
| `_sessionStart` | Request | `_srvT` `com.apple.tvremoteservices`, `_sid` | Open a remote session |
| `TVRCSessionStart` | Request | `ProtocolVersionKey` `1.2` | Enable power queries |
| `_interest` | Event | `_regEvents` | Subscribe to power events |
| `_hidC` | Request | `_hidC` button, `_hBtS` 1 down, 2 up | Press or release a button |
| `_hidT` | Event | `_cx`, `_cy`, `_ns`, `_tPh` 1 press, 3 move, 4 release | Report a touch |
| `_tiStart`, `_tiStop` | Request | Empty | Open or close text input |
| `_tiStarted`, `_tiStopped` | Event | `_tiD` archive | Text field gained or lost focus |
| `_tiC` | Event | `_tiD` archive | Clear or insert text |
| `FetchAttentionState` | Request | Empty | Read the power state |
| `SystemStatus`, `TVSystemStatus` | Event | `state` 1 asleep, 2 screen saver, 3 awake, 4 idle | Power state changed |

### Settings schema

```json
{
  "last_device": "Living Room",
  "login_decided": true,
  "devices": {
    "Living Room": {
      "device_id": "UUID chosen by the Apple TV",
      "device_public_key": "Ed25519, 64 hex digits",
      "client_id": "UUID chosen by the Mac",
      "client_secret_key": "Ed25519, 64 hex digits"
    }
  }
}
```
