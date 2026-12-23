# Mac Remote

## Introduction

An Apple TV is controlled today with the Siri Remote or an iPhone or iPad; macOS ships no equivalent. Mac Remote is a native macOS application, written in Rust, that lives in the menu bar. It finds the Apple TVs on the local network, pairs with them, and replaces the Siri Remote from a MacBook Pro: navigation, playback, volume, power, and typing with the Mac's keyboard. It speaks Companion Link, the protocol behind the iPhone's Control Center remote [[1]](#citations), so nothing is installed on the Apple TV.

## Definitions

- **Companion Link**: Apple's device-to-device protocol, advertised over Bonjour as `_companion-link._tcp`.
- **HAP**: HomeKit Accessory Protocol, whose pairing handshakes Companion Link reuses.
- **OPACK**: Apple's binary serialization format, which encodes every Companion Link message.
- **Pair-setup**: the one-time HAP handshake that turns a 4-digit code into long-term keys.
- **Pair-verify**: the HAP handshake that authenticates each connection with those keys.
- **TLV8**: the type-length-value format, with 1-byte lengths, that HAP handshakes use.

## Requirements

- **R1**: List every Apple TV on the local network that accepts code pairing within 5 seconds of launch.
- **R2**: Pair with an Apple TV by entering the 4-digit code it displays, and reject a wrong code with a prompt for the new one.
- **R3**: Reconnect to the last used Apple TV on launch, when the remote opens, and after a lost connection, without user input.
- **R4**: Send up, down, left, right, select, back, home, play/pause, volume up, and volume down. Holding a control holds the button on the Apple TV.
- **R5**: Turn a drag on the clickpad into a swipe.
- **R6**: Drive every R4 control from the keyboard.
- **R7**: Replace the contents of the focused tvOS text field with text typed on the Mac.
- **R8**: Show whether the Apple TV is awake, and wake it or put it to sleep.
- **R9**: Add no more than 20 ms at p99 between an input event and the matching network write.
- **R10**: Send no traffic outside the local network.
- **R11**: Run on macOS 13 and later, on Apple silicon and Intel.
- **R12**: Show and hide the remote with one click on an icon in the menu bar, and hide it with a click anywhere else outside the remote. Keep the application in front active.
- **R13**: Open on a Mac with the default security settings.
- **R14**: Look like a part of macOS, and follow its settings for Liquid Glass, transparency, contrast, and motion.
- **R15**: Ask on the first start whether to open at login, and only show the icon then.

## In Scope

- Discovery, pairing, and control of Apple TVs on the same local network.
- Several paired Apple TVs, controlled one at a time.
- An application bundle, signed, notarized, and published as a GitHub release.
- A sandboxed installer for manual upload to the Mac App Store.

## Out of Scope

- Siri and other voice input.
- Listing and launching apps, which the Home Screen of the Apple TV does.
- Now-playing artwork and metadata, which need a second protocol (AirPlay 2) and a second pairing.
- Apple TV (3rd generation) and earlier, HomePods, and televisions with AirPlay built in.
- The media keys and the Now Playing controls of macOS, which only carry playback commands to the application that plays.
- Automatic submission for App Review or release on the Mac App Store.

## Design

### Overview

A Cargo workspace holds a protocol library and the application. The library is synchronous and uses `std` threads and sockets: one connection carries tens of small messages a second, so an async runtime adds dependencies without a benefit.

The application runs two long-lived threads. The interface thread draws the window and never blocks. The controller thread owns the connection, the settings, and all state; it reads one queue fed by the interface, the discovery thread, and the connection's reader thread. Pairing and connecting can take seconds, so they run on short-lived threads that report back through the same queue. After each change it publishes a full snapshot of the state, and the interface draws the latest one.

```mermaid
flowchart LR
  subgraph Mac["MacBook Pro"]
    UI["Interface thread"] -- commands --> C["Controller thread"]
    C -- state snapshots --> UI
    D["Discovery thread"] -- "found, lost" --> C
    R["Reader thread"] -- events --> C
    C --> S[("settings.json")]
  end
  D <-- "mDNS, UDP 5353" --> TV["Apple TV"]
  C -- "Companion Link, TCP" --> TV
  TV --> R
```

### Frontend

One window of up to 244 × 548 pt, built with `egui`. It shows exactly one of the three screens below, chosen by the connection state. All controls carry accessibility labels.

#### Menu Bar

The application has an icon in the menu bar and none in the Dock. A click shows the window centered below the icon, without a title bar, or hides it. A right click opens a menu with one item, which quits.

The icon has the same highlight as the ones of macOS while the window is visible, because macOS draws it. Up to macOS 26, that is a property of the button. Since macOS 27, it belongs to a session that starts with a click on the icon and that the application ends [[9]](#citations). A right click also starts one, which the application leaves to the menu. During a session, macOS reports further clicks on the icon only as clicks on another application. It can also end a session on its own, which doesn't hide the remote. The remote opens without a click when the application starts, so the application draws a substitute then.

The window stays above the windows of other applications, also while the user turns to them with the keyboard. A click on the icon, on another application, or between the pieces of glass fades it out within 0.3 seconds. A click on the glass never does, whatever macOS reports it as. Hiding closes the connection, so the Apple TV releases every button and an idle Mac keeps no connection open. Showing the remote connects again, but it looks connected right away.

The application in front stays active while the remote is open, like with the Control Center. The remote only takes the keys. macOS allows that for an `NSPanel` that is created with a style for it, but not for other windows [[12]](#citations). `winit` 0.30 only creates plain windows, so the application steps in when macOS sets up the one of `winit`, and makes a panel out of it. `winit` 0.31 will have an option for that.

On its first start, the application asks with an alert of macOS whether to open at login [[11]](#citations). This comes before the search for Apple TVs, for which macOS asks for permission with an alert of its own. The user can change the answer in the system settings, so the application has no setting for it. Opened at login, the application only shows its icon, and returns the focus if macOS activates it.

#### Glass

The window is transparent and as small as its content, which floats over the desktop on separate pieces of glass, like the controls in the Control Center. The text also has the font, sizes, and weights of the Control Center: 12 pt titles in San Francisco Semibold, and 11 pt details in San Francisco Regular. The application reads the font from the system, because its license doesn't allow to distribute it.

macOS draws the glass. The interface reports the position, corner radius, and opacity of each piece after every frame, and the application moves an `NSGlassEffectView` there [[8]](#citations). These views are in a second window right behind the one that `egui` draws on. It never takes the keyboard focus, because macOS 27 draws clearer glass in the window that has it, and symbols are hard to read on that. It also leaves room for the shadows around the glass, and lets clicks through. These views follow the Liquid Glass setting of the system and its setting to reduce transparency. A faint shade under each piece keeps the glass darker than the symbols on it, even over a white window. Before macOS 26, an `NSVisualEffectView` blurs the desktop instead.

Glass reacts to a press like the interactive glass of macOS, which "subtly bounces when clicked" [[10]](#citations): it grows by 6 pt with its content while it is held, and a spring carries it there and back. Controls that share a piece of glass grow together, and only an area around the symbol of the used one lights up. The transparent margin of 10 pt around the content leaves room for that.

The interface draws the text, the symbols, the highlights, and the light on the edges of the glass, which macOS only draws in the window with the keyboard focus. The symbols are light in light and dark windows, like in the Control Center. The interface outlines every control if the system increases the contrast, and skips animations if the system reduces motion. macOS announces these two changes only to unsafe code, so the application checks them once a second while the window is visible.

#### Device List

One piece of glass, shown when no Apple TV is selected. Selecting a paired device connects; selecting an unpaired one starts pairing. A device that restricts pairing to its own home is listed, but disabled.

#### Pairing Prompt

One piece of glass with four digit boxes, which submit on the fourth digit. A wrong code restarts pair-setup, which makes the Apple TV show a new code.

#### Remote

```text
( ● Living Room ›     ) ( ⏻ )   leads to the device list; sleep, wake up
╭───────────────────────────╮
│             ⌃             │   edges: directions
│                           │
│  ‹        (     )       › │   center: select
│                           │
│             ⌄             │   drag: swipe
╰───────────────────────────╯
( ⏯ )      (   ‹   )      ( ▢ )   play/pause, back, home
(  −                     +  )   volume
( Type on Apple TV          )   only while a text field is focused
```

| Key | Control |
| --- | --- |
| Arrows | Directions |
| Return | Select |
| Escape, Delete | Back |
| H | Home |
| Space | Play/pause |
| `-`, `=` | Volume down, up |

The text field fades in and out. It takes keyboard focus when it appears, and keys go to it instead until Return or Escape gives them back. A pointer that moves more than 8 pt starts a swipe. One that stays still for 250 ms starts a hold, and one released earlier is a click. A swipe starts in the center of the touch surface, so it has the same room in every direction. Losing window focus releases every held button.

### Backend

The controller thread and the protocol library beneath it.

#### Discovery

Browses `_companion-link._tcp.local.` and keeps services whose `rpMd` starts with `AppleTV`. The `rpFl` bits decide whether the device accepts a code: `0x4000` means it does, and `0x04` means it only accepts members of its home [[2]](#citations).

#### Pairing

`PairSetup::start` makes the Apple TV show a code, and `PairSetup::finish` exchanges it for credentials. The controller saves the credentials only after pair-verify succeeds with them. The [appendix](#handshakes) lists the messages.

#### Session

```rust
impl Session {
    fn connect(&[SocketAddr], &Credentials, client_name: &str, on_event) -> Result<Session>;
    fn button(&mut self, Button, ButtonState) -> Result<()>;
    fn touch(&mut self, TouchPhase, TouchPoint) -> Result<()>;
    fn text_focus(&mut self) -> Result<TextFocus>;
    fn set_text(&mut self, &str) -> Result<TextFocus>;
    fn power_state(&mut self) -> Result<PowerState>;
}
```

Each request waits up to 5 seconds for the response with its transfer ID. The reader thread passes `Power`, `Text`, and `Disconnected` events to the controller. The Apple TV describes a text field that already has focus only when text input opens, so `text_focus` and `set_text` reopen it. The [appendix](#messages) lists the messages.

#### Controller

```mermaid
stateDiagram-v2
  [*] --> Idle
  Idle --> Connecting: select paired device
  Idle --> AwaitingCode: select unpaired device
  AwaitingCode --> AwaitingCode: wrong code
  AwaitingCode --> Connecting: credentials received
  Connecting --> Connected
  Connecting --> Idle: credentials rejected, device forgotten
  Connected --> Suspended: remote hidden
  Suspended --> Connecting: remote shown
  Connected --> Reconnecting: connection lost
  Reconnecting --> Connected
  Reconnecting --> Idle: user picks another device
```

Reconnection retries after 1, 2, 4, 8, and then every 15 seconds. After 15 idle seconds the controller sends `FetchAttentionState`; no reply within 5 seconds counts as a lost connection. Commands sent during an outage are discarded, so they never replay.

Connecting after a suspension usually takes less than a second. Until then, the snapshot shows the last known state, and the controller keeps commands for the Apple TV and sends them in order once it is connected. If the attempt fails or takes longer than 3 seconds, it discards them and shows that it is still connecting. A remote that was already offline when it was hidden shows that at once.

While the user types, a text edit that a later one replaces is skipped.

#### Data Model

One JSON file, `~/Library/Application Support/Mac Remote/settings.json`, mode `0600`, holds the credentials and is replaced atomically on change. A damaged file is renamed instead of overwritten. The [appendix](#settings-schema) has the schema. Devices are keyed by Bonjour name, the only advertised identifier that does not rotate [[1]](#citations). Renaming an Apple TV therefore requires pairing again.

#### Release

A version tag starts a workflow that builds the bundle for Apple silicon and Intel, signs it with a Developer ID and the hardened runtime, and sends it to the notary service of Apple [[7]](#citations). The answer is attached to the bundle, so that it also opens without a network connection. The workflow publishes the bundle only if macOS accepts it and it passes the smoke test. Other builds get an ad-hoc signature with the same runtime restrictions.

The manual Mac App Store workflow signs the universal app with Apple Distribution and creates an installer with Mac Installer Distribution. The sandbox allows incoming and outgoing network traffic for Bonjour discovery and control. It keeps settings in the app container, so users switching from the GitHub release may need to pair again.

### Alternatives Considered

- **Media Remote Protocol over AirPlay 2**: adds now-playing metadata, but needs an RTSP control channel, a protobuf data channel, and a second pairing for the same buttons.
- **Bundling `pyatv`**: complete and proven, but ships a Python runtime inside a Rust application. It is used as the reference and the interoperability peer instead.
- **AppKit through `objc2`**: a native look, at the cost of `unsafe` code throughout the interface. `egui` runs the same interface code headless in tests. Only the menu bar and the glass use AppKit, where `unsafe` is limited to the sessions of the icon, the type of a click, and the call that attaches the window with the glass.
- **Now Playing in Control Center**: `MPRemoteCommandCenter` carries playback commands to an application that plays something [[6]](#citations), but no arrows, selection, or text.
- **`srp` crate**: version 0.6.0 computes the client proof as `H(A | B | K)` [[3]](#citations), which HAP rejects because it omits the group, user name, and salt.
- **Keychain**: development builds have an ad-hoc signature that changes every time, so macOS would ask for the login password after each of them.

## Security

- The 4-digit code authenticates both sides through SRP-6a [[4]](#citations), so a passive listener learns nothing it can use to guess the code.
- Each connection derives new ChaCha20-Poly1305 keys from an X25519 exchange signed with the Ed25519 keys from pairing. A device that fails verification receives no commands.
- `settings.json` holds the private keys. **Risk**: any process running as the user can read it and control the paired Apple TVs. Mode `0600` keeps other users out, and removing the Mac under Settings › Remotes and Devices on the Apple TV revokes the key.
- Codes, keys, and typed text are never logged. The log accepts messages only from the application and the protocol library, not from the window toolkit.
- The signing certificate and the key for the notary service are secrets of the repository. The workflow reads them only after it compiled all dependencies. **Risk**: whoever can push a tag can sign a release. Apple can revoke the certificate and the notarization.
- The store job signs on a separate runner. Its environment limits access to `main`. Review workflow and packaging changes carefully because the App Store Connect team key can upload builds for every app on the team.
- Decoders bound every length and nesting depth, because the network is untrusted.
- macOS 15 and later ask for local network access on first launch [[5]](#citations). Denial leaves the device list empty, so the empty state names the setting.

## Testing

| Level | Covers | Requirements |
| --- | --- | --- |
| Unit | Codecs, SRP, and text archives against vectors generated by independent implementations | R2, R7 |
| Unit | Interface run headless: labels, clicks, holds, drags, keys, screens | R4, R5, R6 |
| Unit | When and where the window appears | R12 |
| Integration | Library and controller against an in-process fake Apple TV: pairing, wrong code, commands, dropped connection | R2–R8 |
| Integration | Time from command to receipt over loopback | R9 |
| Interoperability, manual | Application against the `pyatv` fake device, found over mDNS | R1–R8 |
| Smoke | On Apple silicon runners with macOS 26 and 27, the bundle finds an advertised Apple TV, and its window follows clicks on the icon and the desktop, fades out, and stays when the focus changes. The application in front stays active meanwhile. The first start asks whether to open at login, and only the icon appears then. Intel is built, not run | R1, R11, R12, R15 |
| Release | The signed bundle passes the assessment of macOS and the smoke test before it is published | R11, R13 |
| Review | Only discovery and the session open sockets | R10 |

Load testing does not apply: one user drives one connection.

## Metrics and Alarming

The application reports no telemetry (R10). It logs the measurements below to `~/Library/Logs/Mac Remote.log`.

| Metric | Target | Threshold | Response |
| --- | --- | --- | --- |
| Request round trip | p99 under 100 ms | 5 s | Reconnect |
| Connection setup | under 2 s | 5 s per address | Retry with backoff |
| Lost connections | under 1 per hour awake | 3 per hour | Read the log for the failing request |

## Open Questions

- Does every tvOS version behave as the reference documents? The design is verified against fake devices and one Apple TV, but the volume only against fake devices.
- Which tvOS version first accepts this pairing? The reference does not state one.
- Does tvOS limit how long an idle Companion Link connection stays open?

## Appendix

### Frames

| Bytes | Field |
| --- | --- |
| 1 | Type: 3 pair-setup start, 4 pair-setup next, 5 pair-verify start, 6 pair-verify next, 8 encrypted OPACK |
| 3 | Payload length, big endian, including the 16-byte tag when encrypted |
| n | Payload: OPACK |

Encrypted payloads use a 12-byte little-endian counter nonce for each direction, starting at 0, with the 4 header bytes as associated data. Keys come from HKDF-SHA512 over the pair-verify shared secret with an empty salt and the info strings `ClientEncrypt-main` and `ServerEncrypt-main` [[1]](#citations).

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

### Settings Schema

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

### Citations

1. [pyatv protocol documentation: Companion Link](https://pyatv.dev/documentation/protocols/#companion-link)
2. [pyatv 0.18.0 source: `protocols/companion/__init__.py`](https://github.com/postlund/pyatv/blob/v0.18.0/pyatv/protocols/companion/__init__.py)
3. [`srp` 0.6.0 source: `utils.rs`](https://docs.rs/srp/0.6.0/src/srp/utils.rs.html)
4. [RFC 5054: Using the Secure Remote Password Protocol for TLS Authentication](https://www.rfc-editor.org/rfc/rfc5054)
5. [Apple TN3179: Understanding local network privacy](https://developer.apple.com/documentation/technotes/tn3179-understanding-local-network-privacy)
6. [Apple developer documentation: `MPRemoteCommandCenter`](https://developer.apple.com/documentation/mediaplayer/mpremotecommandcenter)
7. [Apple developer documentation: Notarizing macOS software before distribution](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)
8. [Apple developer documentation: `NSGlassEffectView`](https://developer.apple.com/documentation/appkit/nsglasseffectview)
9. [Apple developer documentation: `expandedInterfaceDelegate`](https://developer.apple.com/documentation/appkit/nsstatusitem/expandedinterfacedelegate)
10. [WWDC26: Modernize your AppKit app](https://developer.apple.com/videos/play/wwdc2026/289/)
11. [Apple developer documentation: `SMAppService`](https://developer.apple.com/documentation/servicemanagement/smappservice)
12. [Apple developer documentation: `nonactivatingPanel`](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/nonactivatingpanel)
