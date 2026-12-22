//! TLV8, the type-length-value format inside pairing messages.

use crate::error::{Error, Result};

/// The longest value a single item can hold. Longer values span several items.
const MAX_ITEM_LENGTH: usize = 255;

/// What an item means.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Tag {
    /// The kind of pairing to perform.
    Method = 0x00,
    /// The name a party signs with.
    Identifier = 0x01,
    /// The salt of the password verifier.
    Salt = 0x02,
    /// A public key.
    PublicKey = 0x03,
    /// Evidence that a party knows the password.
    Proof = 0x04,
    /// Items that only the other party can read.
    EncryptedData = 0x05,
    /// The step of the handshake.
    State = 0x06,
    /// Why the handshake failed.
    Error = 0x07,
    /// A signature.
    Signature = 0x0A,
    /// Details about the device.
    Info = 0x11,
}

/// A list of items, in order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Items(Vec<(u8, Vec<u8>)>);

impl Items {
    /// Adds an item.
    pub fn with(mut self, tag: Tag, value: impl Into<Vec<u8>>) -> Self {
        self.0.push((tag as u8, value.into()));
        self
    }

    /// Returns an item, if it is present.
    pub fn get(&self, tag: Tag) -> Option<&[u8]> {
        self.0
            .iter()
            .find(|(candidate, _)| *candidate == tag as u8)
            .map(|(_, value)| value.as_slice())
    }

    /// Returns an item that the protocol requires.
    pub fn require(&self, tag: Tag) -> Result<&[u8]> {
        self.get(tag)
            .ok_or(Error::Protocol("a pairing message is incomplete"))
    }

    /// Returns the encoded items.
    pub fn encode(&self) -> Vec<u8> {
        let mut output = Vec::new();
        for (tag, value) in &self.0 {
            if value.is_empty() {
                output.extend([*tag, 0]);
            }
            for chunk in value.chunks(MAX_ITEM_LENGTH) {
                output.extend([*tag, chunk.len() as u8]);
                output.extend(chunk);
            }
        }
        output
    }

    /// Decodes items, joining values that span several of them.
    pub fn decode(mut input: &[u8]) -> Result<Self> {
        let mut items: Vec<(u8, Vec<u8>)> = Vec::new();
        while let [tag, length, rest @ ..] = input {
            let (value, rest) = rest
                .split_at_checked(usize::from(*length))
                .ok_or(Error::Protocol("a pairing message ends early"))?;
            match items.iter_mut().find(|(candidate, _)| candidate == tag) {
                Some((_, existing)) => existing.extend(value),
                None => items.push((*tag, value.to_vec())),
            }
            input = rest;
        }
        if !input.is_empty() {
            return Err(Error::Protocol("a pairing message ends early"));
        }
        Ok(Self(items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_match_a_captured_message() {
        let items = Items::default()
            .with(Tag::Method, [0])
            .with(Tag::State, [1]);
        assert_eq!(items.encode(), b"\x00\x01\x00\x06\x01\x01");
        assert_eq!(Items::decode(b"\x00\x01\x00\x06\x01\x01").unwrap(), items);
    }

    #[test]
    fn long_values_span_several_items() {
        let items = Items::default().with(Tag::PublicKey, vec![7; 384]);
        let encoded = items.encode();
        assert_eq!(encoded.len(), 384 + 4);
        assert_eq!(encoded[..2], [3, 255]);
        assert_eq!(encoded[257..259], [3, 129]);
        assert_eq!(Items::decode(&encoded).unwrap(), items);
    }

    #[test]
    fn truncated_items_are_rejected() {
        assert!(Items::decode(b"\x06").is_err());
        assert!(Items::decode(b"\x06\x02\x01").is_err());
    }
}
