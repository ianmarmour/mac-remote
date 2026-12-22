# companion

Client for Companion Link, the protocol that controls an Apple TV.

## Usage

```rust
// The Apple TV shows a code.
let pairing = PairSetup::start(&addresses)?;
let credentials = pairing.finish(&"1234".parse()?, "MacBook Pro")?;

let mut session = Session::connect(&addresses, &credentials, "MacBook Pro", |event| {
    println!("{event:?}");
})?;
session.button(Button::PlayPause, ButtonState::Pressed)?;
session.button(Button::PlayPause, ButtonState::Released)?;
```

`Discovery` finds the addresses of the Apple TVs on the local network. The `fake` feature adds an Apple TV that runs inside a test.

## Dependencies

| Dependency | Version | Platform | Needed for |
| --- | --- | --- | --- |
| Xcode Command Line Tools | 15+ | macOS | Linking |
