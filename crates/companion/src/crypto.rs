//! Key derivation and authenticated encryption.

use chacha20poly1305::{
    ChaCha20Poly1305, KeyInit,
    aead::{Aead, Payload},
};
use hkdf::Hkdf;
use sha2::Sha512;

use crate::error::{Error, Result};

/// The length of every key, in bytes.
pub const KEY_LENGTH: usize = 32;
/// The bytes that encryption adds to a message.
pub const TAG_LENGTH: usize = 16;
/// The length of a nonce, in bytes.
const NONCE_LENGTH: usize = 12;

/// The error for a message that was not encrypted with the expected key.
const TAMPERED: Error = Error::Protocol("a message can't be decrypted");

/// Returns `N` random bytes.
pub fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).expect("the operating system always provides random bytes");
    bytes
}

/// Derives a key for one purpose from a shared secret.
pub fn derive_key(secret: &[u8], salt: &str, info: &str) -> [u8; KEY_LENGTH] {
    let mut key = [0; KEY_LENGTH];
    Hkdf::<Sha512>::new(Some(salt.as_bytes()), secret)
        .expand(info.as_bytes(), &mut key)
        .expect("the key is shorter than the longest HKDF output");
    key
}

/// Encrypts the messages of one direction of a connection, or decrypts those of the other.
pub struct StreamCipher {
    /// The underlying cipher.
    cipher: ChaCha20Poly1305,
    /// The number of messages processed so far, which makes each nonce unique.
    counter: u64,
}

impl StreamCipher {
    /// Starts a stream.
    pub fn new(key: [u8; KEY_LENGTH]) -> Self {
        Self {
            cipher: ChaCha20Poly1305::new(&key.into()),
            counter: 0,
        }
    }

    /// Encrypts the next message, and protects `header` from changes.
    pub fn seal(&mut self, header: &[u8], message: &[u8]) -> Vec<u8> {
        let nonce = self.next_nonce();
        let payload = Payload {
            msg: message,
            aad: header,
        };
        self.cipher
            .encrypt(&nonce.into(), payload)
            .expect("messages are far below the cipher's length limit")
    }

    /// Decrypts the next message.
    pub fn open(&mut self, header: &[u8], message: &[u8]) -> Result<Vec<u8>> {
        let nonce = self.next_nonce();
        let payload = Payload {
            msg: message,
            aad: header,
        };
        self.cipher
            .decrypt(&nonce.into(), payload)
            .map_err(|_| TAMPERED)
    }

    /// Returns the nonce of the next message.
    fn next_nonce(&mut self) -> [u8; NONCE_LENGTH] {
        let mut nonce = [0; NONCE_LENGTH];
        nonce[..8].copy_from_slice(&self.counter.to_le_bytes());
        self.counter += 1;
        nonce
    }
}

/// Encrypts a handshake message, which has a name in place of a counter.
pub fn seal_named(key: [u8; KEY_LENGTH], name: &[u8; 8], message: &[u8]) -> Vec<u8> {
    ChaCha20Poly1305::new(&key.into())
        .encrypt(&named_nonce(name).into(), message)
        .expect("messages are far below the cipher's length limit")
}

/// Decrypts a handshake message, which has a name in place of a counter.
pub fn open_named(key: [u8; KEY_LENGTH], name: &[u8; 8], message: &[u8]) -> Result<Vec<u8>> {
    ChaCha20Poly1305::new(&key.into())
        .decrypt(&named_nonce(name).into(), message)
        .map_err(|_| TAMPERED)
}

/// Returns the nonce for a named message.
fn named_nonce(name: &[u8; 8]) -> [u8; NONCE_LENGTH] {
    let mut nonce = [0; NONCE_LENGTH];
    nonce[4..].copy_from_slice(name);
    nonce
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message header.
    const HEADER: &[u8] = &[8, 0, 0, 19];

    #[test]
    fn streams_decrypt_in_order_only() {
        let mut sender = StreamCipher::new([1; KEY_LENGTH]);
        let first = sender.seal(HEADER, b"one");
        let second = sender.seal(HEADER, b"two");
        assert_eq!(first.len(), 3 + TAG_LENGTH);

        let mut receiver = StreamCipher::new([1; KEY_LENGTH]);
        assert_eq!(receiver.open(HEADER, &first).unwrap(), b"one");
        assert_eq!(receiver.open(HEADER, &second).unwrap(), b"two");
        assert!(receiver.open(HEADER, &first).is_err());
    }

    #[test]
    fn changed_headers_are_rejected() {
        let sealed = StreamCipher::new([1; KEY_LENGTH]).seal(HEADER, b"one");
        let mut receiver = StreamCipher::new([1; KEY_LENGTH]);
        assert!(receiver.open(&[7, 0, 0, 19], &sealed).is_err());
    }

    #[test]
    fn named_messages_only_open_under_their_name() {
        let sealed = seal_named([2; KEY_LENGTH], b"PS-Msg05", b"hello");
        assert_eq!(
            open_named([2; KEY_LENGTH], b"PS-Msg05", &sealed).unwrap(),
            b"hello"
        );
        assert!(open_named([2; KEY_LENGTH], b"PS-Msg06", &sealed).is_err());
    }
}
