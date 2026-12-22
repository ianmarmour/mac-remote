//! SRP-6a, which proves that both parties know the pairing code without revealing it. HAP uses it
//! with the 3072-bit group of RFC 5054 and SHA-512.

use crypto_bigint::{U3072, const_monty_params, modular::ConstMontyForm};
use sha2::{Digest, Sha512};

use crate::error::{Error, Result};

/// The user name in every HAP pairing.
const USER_NAME: &str = "Pair-Setup";
/// The length of the group's elements, in bytes.
const ELEMENT_LENGTH: usize = U3072::BYTES;
/// The length of a hash, in bytes.
const HASH_LENGTH: usize = 64;
/// The generator of the group.
const GENERATOR: u32 = 5;

const_monty_params!(
    Prime,
    U3072,
    concat!(
        "FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74",
        "020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F1437",
        "4FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED",
        "EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE45B3DC2007CB8A163BF05",
        "98DA48361C55D39A69163FA8FD24CF5F83655D23DCA3AD961C62F356208552BB",
        "9ED529077096966D670C354E4ABC9804F1746C08CA18217C32905E462E36CE3B",
        "E39E772C180E86039B2783A2EC07A28FB5C55DF06F4C52C9DE2BCBF695581718",
        "3995497CEA956AE515D2261898FA051015728E5A8AAAC42DAD33170D04507A33",
        "A85521ABDF1CBA64ECFB850458DBEF0A8AEA71575D060C7DB3970F85A6E1E4C7",
        "ABF5AE8CDB0933D71E8C94E04A25619DCEE3D2261AD2EE6BF12FFA06D98A0864",
        "D87602733EC86A64521F2B18177B200CBBE117577A615D6C770988C0BAD946E2",
        "08E24FA074E5AB3143DB5BFCE0FD108E4B82D120A93AD2CAFFFFFFFFFFFFFFFF",
    ),
    "The prime that defines the group."
);

/// An element of the group.
type Element = ConstMontyForm<Prime, { U3072::LIMBS }>;

/// What both parties compute once they have each other's public key.
pub struct Outcome {
    /// Proves to the server that the client knows the code.
    pub client_proof: [u8; HASH_LENGTH],
    /// Proves to the client that the server knows the code.
    pub server_proof: [u8; HASH_LENGTH],
    /// The secret both parties now share.
    pub session_key: [u8; HASH_LENGTH],
}

/// The party that enters the code.
pub struct Client {
    /// The client's secret exponent.
    private: U3072,
    /// The public key derived from it.
    public: Element,
}

impl Client {
    /// Creates a client from random bytes.
    pub fn new(private: [u8; 32]) -> Self {
        let private = integer(&private);
        Self {
            private,
            public: generator().pow(&private),
        }
    }

    /// Returns the public key to send to the server.
    pub fn public_key(&self) -> Vec<u8> {
        bytes(&self.public).to_vec()
    }

    /// Combines the code with the server's salt and public key.
    pub fn finish(&self, code: &str, salt: &[u8], server_public: &[u8]) -> Result<Outcome> {
        let server_public = public_key(server_public)?;
        let password = password_exponent(code, salt);
        let scramble = scramble(&self.public, &server_public);
        let base = server_public - multiplier() * generator().pow(&password);
        let exponent = self.private.wrapping_add(&scramble.wrapping_mul(&password));
        Ok(outcome(
            &base.pow(&exponent),
            salt,
            &self.public,
            &server_public,
        ))
    }
}

/// The party that shows the code.
#[cfg(any(test, feature = "fake"))]
pub struct Server {
    /// The server's secret exponent.
    private: U3072,
    /// Lets the server check the code.
    verifier: Element,
    /// The salt of the verifier.
    salt: Vec<u8>,
    /// The public key derived from the secret exponent and the verifier.
    public: Element,
}

#[cfg(any(test, feature = "fake"))]
impl Server {
    /// Creates a server from random bytes, the code, and a random salt.
    pub fn new(private: [u8; 32], code: &str, salt: &[u8]) -> Self {
        let private = integer(&private);
        let verifier = generator().pow(&password_exponent(code, salt));
        Self {
            private,
            verifier,
            salt: salt.to_vec(),
            public: multiplier() * verifier + generator().pow(&private),
        }
    }

    /// Returns the public key to send to the client.
    pub fn public_key(&self) -> Vec<u8> {
        bytes(&self.public).to_vec()
    }

    /// Combines the verifier with the client's public key.
    pub fn finish(&self, client_public: &[u8]) -> Result<Outcome> {
        let client_public = public_key(client_public)?;
        let scramble = scramble(&client_public, &self.public);
        let base = client_public * self.verifier.pow(&scramble);
        Ok(outcome(
            &base.pow(&self.private),
            &self.salt,
            &client_public,
            &self.public,
        ))
    }
}

/// Derives the proofs and the session key from the secret group element.
fn outcome(secret: &Element, salt: &[u8], client: &Element, server: &Element) -> Outcome {
    let prime_hash = hash(&[&Prime::modulus()]);
    let mut group_hash = hash(&[&GENERATOR.to_be_bytes()[3..]]);
    for (byte, prime_byte) in group_hash.iter_mut().zip(prime_hash) {
        *byte ^= prime_byte;
    }
    let session_key = hash(&[significant(&bytes(secret))]);
    let client_proof = hash(&[
        &group_hash,
        &hash(&[USER_NAME.as_bytes()]),
        salt,
        significant(&bytes(client)),
        significant(&bytes(server)),
        &session_key,
    ]);
    let server_proof = hash(&[significant(&bytes(client)), &client_proof, &session_key]);
    Outcome {
        client_proof,
        server_proof,
        session_key,
    }
}

impl Prime {
    /// Returns the prime as bytes.
    fn modulus() -> [u8; ELEMENT_LENGTH] {
        use crypto_bigint::modular::ConstMontyParams;
        Self::PARAMS.modulus().get().to_be_bytes().into()
    }
}

/// Returns the generator as a group element.
fn generator() -> Element {
    Element::new(&U3072::from_u32(GENERATOR))
}

/// Returns the factor that mixes the verifier into the server's public key.
fn multiplier() -> Element {
    let hash = hash(&[&Prime::modulus(), &bytes(&generator())]);
    Element::new(&integer(&hash))
}

/// Returns the exponent derived from both public keys.
fn scramble(client: &Element, server: &Element) -> U3072 {
    integer(&hash(&[&bytes(client), &bytes(server)]))
}

/// Returns the exponent derived from the code.
fn password_exponent(code: &str, salt: &[u8]) -> U3072 {
    let identity = hash(&[USER_NAME.as_bytes(), b":", code.as_bytes()]);
    integer(&hash(&[salt, &identity]))
}

/// Parses a public key, and rejects zero because it would make the secret predictable.
fn public_key(encoded: &[u8]) -> Result<Element> {
    if encoded.len() > ELEMENT_LENGTH {
        return Err(Error::Protocol("a public key is too long"));
    }
    let element = Element::new(&integer(encoded));
    if element == Element::ZERO {
        return Err(Error::Protocol("a public key is zero"));
    }
    Ok(element)
}

/// Parses a big-endian integer of at most [`ELEMENT_LENGTH`] bytes.
fn integer(encoded: &[u8]) -> U3072 {
    let mut padded = [0; ELEMENT_LENGTH];
    padded[ELEMENT_LENGTH - encoded.len()..].copy_from_slice(encoded);
    U3072::from_be_slice(&padded)
}

/// Returns an element as a big-endian integer.
fn bytes(element: &Element) -> [u8; ELEMENT_LENGTH] {
    element.retrieve().to_be_bytes().into()
}

/// Returns an integer without its leading zeros.
fn significant(bytes: &[u8]) -> &[u8] {
    let zeros = bytes.iter().take_while(|byte| **byte == 0).count();
    &bytes[zeros..]
}

/// Hashes the concatenation of `parts`.
fn hash(parts: &[&[u8]]) -> [u8; HASH_LENGTH] {
    let mut hasher = Sha512::new();
    for part in parts {
        hasher.update(part);
    }
    hasher.finalize().into()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code in the test vector.
    const CODE: &str = "1234";
    /// The salt in the test vector.
    const SALT: [u8; 16] = [
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31,
    ];
    /// The server's public key in the test vector.
    const SERVER_PUBLIC: &str = concat!(
        "67fe8fbe20f78ca6c9d66472b1f5aac3690af1f49fe3ba42f6aea9c0c1379691",
        "a109005f95ed7a83a9e1fbbdefe499693b0570a40f536143acbfaeba0341ee9d",
        "bec9909a0f4f86f0972d4137c2fc9341d50bb361e79a245037a1256e8e93c62a",
        "d5fc90742c8085e4a88a2bfa18af941bbb8720304853edb7a393bb87bc4246c5",
        "92973aff3af4890cc7aae691e545812d6d384d727982e64d992cd11dadef4297",
        "0c732bda25b8c32ed0127404f7b809156702cfa46086678ccc14e092b6c335b0",
        "95396091e1f894d114cdc9a4750924fda256d9ce53ddd3e56716ac1500823ed2",
        "5f8568fb2e1ef5dc75e1870e162f368330fb8d7eb23dde1e1f643c2badcb4acd",
        "2e16fc1b340261480ee498ffa37d656aaf83d21e2155c7290ae2c1a32b0672ea",
        "3ddb210424202b576836bfdd7b2915dd40c34d6801586dc352100360a5fad051",
        "819dba5e3d43589d9987b3441fa8ee82adf77a9d86412fd42c8d7353cbe30abd",
        "a444fde9bfc12eb658636c47acf0a35615d8faf03dc6709520dc06bd16e3a3b3",
    );
    /// The client's proof in the test vector.
    const CLIENT_PROOF: &str = concat!(
        "cc030952201742462a83b8c85d9754428832bb52a3e7cb53ee774fc882131505",
        "d93b92a0faa0160304e7c51761c1e4d8582fb636b9dd7553d306b1bf0b824011",
    );
    /// The server's proof in the test vector.
    const SERVER_PROOF: &str = concat!(
        "59203b5bcb55fa57410de25704f22106aa1f452aeffe34df75b0891b4c511e66",
        "37343b04cbf0239c4de03a4e398b865f7638cd4f5dd638d8d34389f1129044c5",
    );
    /// The session key in the test vector.
    const SESSION_KEY: &str = concat!(
        "d5635502328681fcc160ceb1ec88ed7d736fd5c1bc4fceefb1c87ef15a75f723",
        "75d12b9a6ce4d4621203e51225ff31a4c48ac931fe60a6162f73bed3ec0993d4",
    );

    /// Formats bytes as hexadecimal digits.
    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|byte| format!("{byte:02x}")).collect()
    }

    /// Asserts that an outcome matches the test vector.
    fn assert_matches_vector(outcome: &Outcome) {
        assert_eq!(hex(&outcome.client_proof), CLIENT_PROOF);
        assert_eq!(hex(&outcome.server_proof), SERVER_PROOF);
        assert_eq!(hex(&outcome.session_key), SESSION_KEY);
    }

    #[test]
    fn both_parties_match_an_independent_implementation() {
        let client = Client::new([0x11; 32]);
        let server = Server::new([0x22; 32], CODE, &SALT);
        assert_eq!(hex(&server.public_key()), SERVER_PUBLIC);
        assert_matches_vector(&client.finish(CODE, &SALT, &server.public_key()).unwrap());
        assert_matches_vector(&server.finish(&client.public_key()).unwrap());
    }

    #[test]
    fn a_wrong_code_leads_to_different_proofs() {
        let client = Client::new([0x11; 32]);
        let server = Server::new([0x22; 32], CODE, &SALT);
        let outcome = client.finish("4321", &SALT, &server.public_key()).unwrap();
        assert_ne!(hex(&outcome.client_proof), CLIENT_PROOF);
    }

    #[test]
    fn unsafe_public_keys_are_rejected() {
        let client = Client::new([0x11; 32]);
        let zeros = [&[0; ELEMENT_LENGTH][..], &Prime::modulus()];
        for key in zeros {
            assert!(client.finish(CODE, &SALT, key).is_err());
        }
        assert!(
            client
                .finish(CODE, &SALT, &[1; ELEMENT_LENGTH + 1])
                .is_err()
        );
    }
}
