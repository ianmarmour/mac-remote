//! What pairing produces and every later connection needs.

use std::fmt;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::crypto::KEY_LENGTH;

/// Proves to one Apple TV that it is paired with this Mac.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    /// The identifier the Apple TV signs with.
    pub(crate) device_id: String,
    /// Checks the Apple TV's signatures.
    pub(crate) device_public_key: Key,
    /// The identifier this Mac signs with.
    pub(crate) client_id: String,
    /// Creates this Mac's signatures.
    pub(crate) client_secret_key: Key,
}

/// A key, stored as hexadecimal digits and hidden from debug output.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Key(pub(crate) [u8; KEY_LENGTH]);

/// A stored key is not made of 64 hexadecimal digits.
#[derive(Debug, Error)]
#[error("a key must have {} hexadecimal digits", KEY_LENGTH * 2)]
pub struct InvalidKey;

impl fmt::Debug for Key {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Key(hidden)")
    }
}

impl From<Key> for String {
    fn from(key: Key) -> Self {
        hex(&key.0)
    }
}

impl TryFrom<String> for Key {
    type Error = InvalidKey;

    fn try_from(digits: String) -> Result<Self, InvalidKey> {
        if digits.len() != KEY_LENGTH * 2 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit())
        {
            return Err(InvalidKey);
        }
        let mut key = [0; KEY_LENGTH];
        for (index, byte) in key.iter_mut().enumerate() {
            *byte = u8::from_str_radix(&digits[index * 2..index * 2 + 2], 16)
                .map_err(|_| InvalidKey)?;
        }
        Ok(Self(key))
    }
}

/// Formats bytes as hexadecimal digits.
pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Formats random bytes as a version 4 UUID.
pub fn uuid(mut random: [u8; 16]) -> String {
    random[6] = random[6] & 0x0F | 0x40;
    random[8] = random[8] & 0x3F | 0x80;
    let digits = hex(&random).to_uppercase();
    [
        &digits[..8],
        &digits[8..12],
        &digits[12..16],
        &digits[16..20],
        &digits[20..],
    ]
    .join("-")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns credentials with recognizable keys.
    fn credentials() -> Credentials {
        Credentials {
            device_id: "device".to_owned(),
            device_public_key: Key([0xAB; KEY_LENGTH]),
            client_id: "client".to_owned(),
            client_secret_key: Key([0xCD; KEY_LENGTH]),
        }
    }

    #[test]
    fn credentials_survive_storage() {
        let stored = serde_json::to_string(&credentials()).unwrap();
        assert!(stored.contains(&"ab".repeat(KEY_LENGTH)));
        let restored: Credentials = serde_json::from_str(&stored).unwrap();
        assert_eq!(restored, credentials());
    }

    #[test]
    fn debug_output_hides_keys() {
        let output = format!("{:?}", credentials()).to_lowercase();
        assert!(!output.contains("cdcd") && !output.contains("205"));
    }

    #[test]
    fn malformed_keys_are_rejected() {
        for digits in ["", "ab", &"zz".repeat(KEY_LENGTH), &"é".repeat(KEY_LENGTH)] {
            assert!(Key::try_from(digits.to_owned()).is_err(), "{digits}");
        }
    }

    #[test]
    fn uuids_state_their_version() {
        assert_eq!(uuid([0xFF; 16]), "FFFFFFFF-FFFF-4FFF-BFFF-FFFFFFFFFFFF");
    }
}
