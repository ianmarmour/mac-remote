//! Client for Companion Link, the protocol that controls an Apple TV.

mod command;
pub mod connection;
mod credentials;
pub mod crypto;
mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
pub mod frame;
pub mod opack;
pub mod pairing;
pub mod srp;
mod text_input;
pub mod tlv8;

pub use command::{App, BundleId, Button, ButtonState, PowerState, TouchPhase, TouchPoint};
pub use credentials::{Credentials, InvalidKey, Key};
pub use error::{Error, Result};
pub use pairing::{InvalidCode, PairSetup, PairingCode};
pub use text_input::TextFocus;
