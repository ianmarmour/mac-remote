//! Frames, which carry one message each over the connection.

use std::io::{Read, Write};

use tracing::debug;

use crate::{
    crypto::{KEY_LENGTH, StreamCipher, TAG_LENGTH},
    error::{Error, Result},
    opack::{Dictionary, Value},
};

/// The length of a frame's type and payload length, in bytes.
const HEADER_LENGTH: usize = 4;
/// The largest payload accepted from the network.
const MAX_PAYLOAD_LENGTH: usize = 1024 * 1024;

/// What a frame carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum FrameType {
    /// The first message of pair-setup.
    PairSetupStart = 3,
    /// Any later message of pair-setup.
    PairSetupNext = 4,
    /// The first message of pair-verify.
    PairVerifyStart = 5,
    /// Any later message of pair-verify.
    PairVerifyNext = 6,
    /// An encrypted request, response, or event.
    Message = 8,
}

impl FrameType {
    /// Returns the frame type with a given number, if it is supported.
    fn from_number(number: u8) -> Option<Self> {
        [
            Self::PairSetupStart,
            Self::PairSetupNext,
            Self::PairVerifyStart,
            Self::PairVerifyNext,
            Self::Message,
        ]
        .into_iter()
        .find(|frame_type| *frame_type as u8 == number)
    }
}

/// Receives frames.
pub struct FrameReader<R> {
    /// Where frames come from.
    source: R,
    /// Decrypts payloads, once the connection is encrypted.
    cipher: Option<StreamCipher>,
}

impl<R: Read> FrameReader<R> {
    /// Starts receiving unencrypted frames.
    pub fn new(source: R) -> Self {
        Self {
            source,
            cipher: None,
        }
    }

    /// Expects every later frame to be encrypted.
    pub fn decrypt_with(&mut self, key: [u8; KEY_LENGTH]) {
        self.cipher = Some(StreamCipher::new(key));
    }

    /// Waits for the next supported frame, and skips any others.
    pub fn read(&mut self) -> Result<(FrameType, Dictionary)> {
        loop {
            let mut header = [0; HEADER_LENGTH];
            self.source.read_exact(&mut header)?;
            let [number, length @ ..] = header;
            let length = length
                .iter()
                .fold(0, |length, byte| length << 8 | usize::from(*byte));
            if length > MAX_PAYLOAD_LENGTH {
                return Err(Error::Protocol("a message is too large"));
            }
            let mut payload = vec![0; length];
            self.source.read_exact(&mut payload)?;
            if payload.is_empty() {
                continue;
            }
            if let Some(cipher) = &mut self.cipher {
                payload = cipher.open(&header, &payload)?;
            }
            let Some(frame_type) = FrameType::from_number(number) else {
                debug!(number, "skipped an unsupported frame");
                continue;
            };
            match Value::decode(&payload)? {
                Value::Dictionary(content) => return Ok((frame_type, content)),
                _ => return Err(Error::Protocol("a message is not a dictionary")),
            }
        }
    }
}

/// Sends frames.
pub struct FrameWriter<W> {
    /// Where frames go.
    sink: W,
    /// Encrypts payloads, once the connection is encrypted.
    cipher: Option<StreamCipher>,
}

impl<W: Write> FrameWriter<W> {
    /// Starts sending unencrypted frames.
    pub fn new(sink: W) -> Self {
        Self { sink, cipher: None }
    }

    /// Encrypts every later frame.
    pub fn encrypt_with(&mut self, key: [u8; KEY_LENGTH]) {
        self.cipher = Some(StreamCipher::new(key));
    }

    /// Sends one frame.
    pub fn write(&mut self, frame_type: FrameType, content: Dictionary) -> Result<()> {
        let mut payload = Value::Dictionary(content).encode();
        let length = match self.cipher {
            Some(_) => payload.len() + TAG_LENGTH,
            None => payload.len(),
        };
        if length > MAX_PAYLOAD_LENGTH {
            return Err(Error::Protocol("a message is too large"));
        }
        let mut frame = (length as u32).to_be_bytes();
        frame[0] = frame_type as u8;
        if let Some(cipher) = &mut self.cipher {
            payload = cipher.seal(&frame, &payload);
        }
        self.sink.write_all(&[&frame[..], &payload].concat())?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns a message to send.
    fn message() -> Dictionary {
        Dictionary::from([("a", 1.into())])
    }

    #[test]
    fn frames_state_their_type_and_length() {
        let mut bytes = Vec::new();
        FrameWriter::new(&mut bytes)
            .write(FrameType::PairSetupStart, message())
            .unwrap();
        assert_eq!(bytes, b"\x03\x00\x00\x04\xe1\x41a\x09");
        assert_eq!(
            FrameReader::new(&bytes[..]).read().unwrap(),
            (FrameType::PairSetupStart, message())
        );
    }

    #[test]
    fn encrypted_frames_count_their_tag() {
        let mut bytes = Vec::new();
        let mut writer = FrameWriter::new(&mut bytes);
        writer.encrypt_with([3; 32]);
        writer.write(FrameType::Message, message()).unwrap();
        writer.write(FrameType::Message, message()).unwrap();
        assert_eq!(bytes[..4], [8, 0, 0, 20]);

        let mut reader = FrameReader::new(&bytes[..]);
        reader.decrypt_with([3; 32]);
        for _ in 0..2 {
            assert_eq!(reader.read().unwrap(), (FrameType::Message, message()));
        }
        assert!(matches!(reader.read(), Err(Error::Disconnected)));
    }

    #[test]
    fn unsupported_and_empty_frames_are_skipped() {
        let bytes = b"\x01\x00\x00\x00\x12\x00\x00\x01\xff\x08\x00\x00\x04\xe1\x41a\x09";
        assert_eq!(
            FrameReader::new(&bytes[..]).read().unwrap(),
            (FrameType::Message, message())
        );
    }

    #[test]
    fn oversized_frames_are_rejected() {
        let bytes = b"\x08\xff\xff\xff";
        assert!(matches!(
            FrameReader::new(&bytes[..]).read(),
            Err(Error::Protocol(_))
        ));
    }
}
