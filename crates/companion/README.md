# Companion Link client

[`companion`](src/lib.rs) is the Rust library [Mac Remote](../../README.md) uses to discover, pair with, and control an Apple TV over the local network.

## From discovery to a session

1. [`Discovery::start`](src/discovery.rs) browses for Apple TVs over Bonjour. Keep the returned handle alive to receive updates as devices appear, change, or disappear.
2. [`PairSetup::start`](src/pairing.rs) asks an unpaired TV to display a code. Pass the code to `finish` and save the resulting pairing for future connections.
3. [`Session::connect`](src/session.rs) verifies the pairing and opens an encrypted connection. Send button presses, swipes, and text edits through the session. Its callback reports changes in power and text focus, plus disconnections.

Pairing and connection calls block. The [app controller](../mac-remote/src/controller/machine.rs) runs them off the UI thread and handles reconnection.

## Test without an Apple TV

The [session tests](tests/session.rs) show the full pairing and control flow against [`FakeAppleTv`](src/fake.rs), an in-process device that listens on loopback. Cargo enables the `fake` feature for these tests.

```sh
cargo test --locked -p companion --lib
cargo test --locked -p companion --test session
```

See the [design notes](../../docs/design.md) for the protocol and message formats.
