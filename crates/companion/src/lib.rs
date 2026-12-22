//! Client for Companion Link, the protocol that controls an Apple TV.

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
pub mod tlv8;

pub use credentials::{Credentials, InvalidKey, Key};
pub use error::{Error, Result};
pub use pairing::{InvalidCode, PairSetup, PairingCode};
