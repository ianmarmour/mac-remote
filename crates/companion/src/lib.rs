//! Client for Companion Link, the protocol that controls an Apple TV.

mod command;
mod connection;
mod credentials;
mod crypto;
mod discovery;
mod error;
#[cfg(any(test, feature = "fake"))]
pub mod fake;
mod frame;
mod opack;
mod pairing;
mod session;
mod srp;
mod text_input;
mod tlv8;

pub use command::{App, BundleId, Button, ButtonState, PowerState, TouchPhase, TouchPoint};
pub use credentials::{Credentials, InvalidKey, Key};
pub use discovery::{Device, DeviceName, Discovery, DiscoveryEvent, PairingSupport};
pub use error::{Error, Result};
pub use pairing::{InvalidCode, PairSetup, PairingCode};
pub use session::{Event, Session};
pub use text_input::TextFocus;
