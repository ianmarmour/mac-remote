//! The HAP handshakes: pair-setup, which happens once, and pair-verify, which starts every
//! connection.

use std::{fmt, net::SocketAddr, str::FromStr};

use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use thiserror::Error;
use x25519_dalek::{PublicKey, StaticSecret};

use crate::{
    connection::Connection,
    credentials::{Credentials, Key, uuid},
    crypto::{KEY_LENGTH, derive_key, open_named, random_bytes, seal_named},
    error::{Error, Result},
    frame::FrameType,
    opack::{Dictionary, Value},
    srp,
    tlv8::{Items, Tag},
};

/// The number of digits in a pairing code.
const CODE_LENGTH: usize = 4;
/// Marks pair-setup messages as using a code.
const PASSWORD_TYPE: Option<(&str, u64)> = Some(("_pwTy", 1));
/// Marks pair-verify messages as coming from a paired client.
const AUTHENTICATION_TYPE: Option<(&str, u64)> = Some(("_auTy", 4));
/// The pairing method that uses a code.
const METHOD_CODE: u8 = 0;

/// The code an Apple TV shows during pairing, hidden from debug output.
#[derive(Clone, PartialEq, Eq)]
pub struct PairingCode(String);

impl fmt::Debug for PairingCode {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("PairingCode(hidden)")
    }
}

/// A pairing code is not made of 4 digits.
#[derive(Debug, Error)]
#[error("a pairing code has {CODE_LENGTH} digits")]
pub struct InvalidCode;

impl FromStr for PairingCode {
    type Err = InvalidCode;

    fn from_str(digits: &str) -> std::result::Result<Self, InvalidCode> {
        if digits.len() != CODE_LENGTH || !digits.bytes().all(|digit| digit.is_ascii_digit()) {
            return Err(InvalidCode);
        }
        Ok(Self(digits.to_owned()))
    }
}

/// A pairing in progress. Dropping it cancels the pairing.
pub struct PairSetup {
    /// The connection to the Apple TV.
    connection: Connection,
    /// The salt of the code.
    salt: Vec<u8>,
    /// The Apple TV's public key.
    server_public: Vec<u8>,
}

impl PairSetup {
    /// Asks an Apple TV to show a code.
    pub fn start(addresses: &[SocketAddr]) -> Result<Self> {
        let mut connection = Connection::open(addresses)?;
        let request = Items::default()
            .with(Tag::Method, [METHOD_CODE])
            .with(Tag::State, [1]);
        let response = exchange_setup(&mut connection, FrameType::PairSetupStart, &request)?;
        Ok(Self {
            connection,
            salt: response.require(Tag::Salt)?.to_vec(),
            server_public: response.require(Tag::PublicKey)?.to_vec(),
        })
    }

    /// Completes the pairing with the code on the screen. `client_name` is how the Apple TV lists
    /// this Mac.
    pub fn finish(mut self, code: &PairingCode, client_name: &str) -> Result<Credentials> {
        let client = srp::Client::new(random_bytes());
        let outcome = client.finish(&code.0, &self.salt, &self.server_public)?;
        let request = Items::default()
            .with(Tag::State, [3])
            .with(Tag::PublicKey, client.public_key())
            .with(Tag::Proof, outcome.client_proof);
        let response = exchange_setup(&mut self.connection, FrameType::PairSetupNext, &request)?;
        if response.require(Tag::Proof)? != outcome.server_proof {
            return Err(Error::Protocol("the Apple TV's proof is wrong"));
        }

        let signing_key = SigningKey::from_bytes(&random_bytes());
        let client_id = uuid(random_bytes());
        let public_key = signing_key.verifying_key().to_bytes();
        let signature = signing_key.sign(&setup_statement(
            &outcome.session_key,
            SetupRole::Controller,
            &client_id,
            &public_key,
        ));
        let info = Value::Dictionary(Dictionary::from([("name", client_name.into())]));
        let identity = Items::default()
            .with(Tag::Identifier, client_id.as_bytes())
            .with(Tag::PublicKey, public_key)
            .with(Tag::Signature, signature.to_bytes())
            .with(Tag::Info, info.encode());
        let key = setup_key(&outcome.session_key);
        let request = Items::default().with(Tag::State, [5]).with(
            Tag::EncryptedData,
            seal_named(key, b"PS-Msg05", &identity.encode()),
        );
        let response = exchange_setup(&mut self.connection, FrameType::PairSetupNext, &request)?;

        // The code already authenticates this message, and pair-verify proves that the Apple TV
        // holds the matching private key, so its signature adds nothing.
        let sealed = response.require(Tag::EncryptedData)?;
        let identity = Items::decode(&open_named(key, b"PS-Msg06", sealed)?)?;
        Ok(Credentials {
            device_id: text(identity.require(Tag::Identifier)?)?,
            device_public_key: Key(key_bytes(identity.require(Tag::PublicKey)?)?),
            client_id,
            client_secret_key: Key(signing_key.to_bytes()),
        })
    }
}

/// Authenticates both sides of a connection, then encrypts it.
pub fn pair_verify(connection: &mut Connection, credentials: &Credentials) -> Result<()> {
    let secret = StaticSecret::from(random_bytes());
    let client_public = PublicKey::from(&secret).to_bytes();
    let request = Items::default()
        .with(Tag::State, [1])
        .with(Tag::PublicKey, client_public);
    connection.send_items(FrameType::PairVerifyStart, &request, AUTHENTICATION_TYPE)?;
    let response = receive_verify(connection)?;

    let server_public = key_bytes(response.require(Tag::PublicKey)?)?;
    let shared = secret.diffie_hellman(&PublicKey::from(server_public));
    if !shared.was_contributory() {
        return Err(Error::Protocol("a public key is weak"));
    }
    let key = verify_key(shared.as_bytes());
    let sealed = response.require(Tag::EncryptedData)?;
    let identity = Items::decode(&open_named(key, b"PV-Msg02", sealed)?)?;
    let device_id = identity.require(Tag::Identifier)?;
    let statement = verify_statement(&server_public, device_id, &client_public);
    let is_known = device_id == credentials.device_id.as_bytes()
        && is_signed(
            &credentials.device_public_key.0,
            &statement,
            identity.require(Tag::Signature)?,
        );
    if !is_known {
        return Err(Error::CredentialsRejected);
    }

    let client_id = credentials.client_id.as_bytes();
    let signature = SigningKey::from_bytes(&credentials.client_secret_key.0)
        .sign(&verify_statement(&client_public, client_id, &server_public));
    let identity = Items::default()
        .with(Tag::Identifier, client_id)
        .with(Tag::Signature, signature.to_bytes());
    let request = Items::default().with(Tag::State, [3]).with(
        Tag::EncryptedData,
        seal_named(key, b"PV-Msg03", &identity.encode()),
    );
    connection.send_items(FrameType::PairVerifyNext, &request, None)?;
    receive_verify(connection)?;

    connection.encrypt(client_key(shared.as_bytes()), server_key(shared.as_bytes()));
    Ok(())
}

/// Sends a pair-setup message and waits for the answer.
fn exchange_setup(
    connection: &mut Connection,
    frame_type: FrameType,
    request: &Items,
) -> Result<Items> {
    connection.send_items(frame_type, request, PASSWORD_TYPE)?;
    let (frame_type, response) = connection.receive_items()?;
    if frame_type != FrameType::PairSetupNext {
        return Err(Error::Protocol("a pairing message is out of order"));
    }
    match response.get(Tag::Error) {
        Some(code) => Err(setup_error(code)),
        None => Ok(response),
    }
}

/// Waits for a pair-verify message.
fn receive_verify(connection: &mut Connection) -> Result<Items> {
    let (frame_type, response) = connection.receive_items()?;
    if frame_type != FrameType::PairVerifyNext {
        return Err(Error::Protocol("a pairing message is out of order"));
    }
    match response.get(Tag::Error) {
        Some(_) => Err(Error::CredentialsRejected),
        None => Ok(response),
    }
}

/// Explains why the Apple TV ended pair-setup.
fn setup_error(code: &[u8]) -> Error {
    match code {
        [2] => Error::WrongCode,
        [3] => Error::PairingRefused("it wants you to wait before trying again"),
        [4] => Error::PairingRefused("it is paired with too many devices"),
        [5] => Error::PairingRefused("too many wrong codes were entered"),
        [6] => Error::PairingRefused("pairing is turned off"),
        [7] => Error::PairingRefused("it is pairing with another device"),
        _ => Error::PairingRefused("it gave no reason"),
    }
}

/// Who signs a pair-setup statement.
#[derive(Debug, Clone, Copy)]
pub enum SetupRole {
    /// The party that enters the code.
    Controller,
    /// The party that shows the code.
    #[cfg(any(test, feature = "fake"))]
    Accessory,
}

/// Returns what a party signs to introduce its long-term key.
pub fn setup_statement(
    session_key: &[u8],
    role: SetupRole,
    identifier: &str,
    public_key: &[u8; KEY_LENGTH],
) -> Vec<u8> {
    let role = match role {
        SetupRole::Controller => "Controller",
        #[cfg(any(test, feature = "fake"))]
        SetupRole::Accessory => "Accessory",
    };
    let binding = derive_key(
        session_key,
        &format!("Pair-Setup-{role}-Sign-Salt"),
        &format!("Pair-Setup-{role}-Sign-Info"),
    );
    [&binding, identifier.as_bytes(), public_key].concat()
}

/// Returns what a party signs to prove it holds its long-term key.
pub fn verify_statement(
    own_public: &[u8; KEY_LENGTH],
    identifier: &[u8],
    other_public: &[u8; KEY_LENGTH],
) -> Vec<u8> {
    [own_public, identifier, other_public].concat()
}

/// Returns whether a signature is valid.
pub fn is_signed(public_key: &[u8; KEY_LENGTH], statement: &[u8], signature: &[u8]) -> bool {
    match (
        VerifyingKey::from_bytes(public_key),
        Signature::from_slice(signature),
    ) {
        (Ok(key), Ok(signature)) => key.verify_strict(statement, &signature).is_ok(),
        _ => false,
    }
}

/// Derives the key that encrypts identities during pair-setup.
pub fn setup_key(session_key: &[u8]) -> [u8; KEY_LENGTH] {
    derive_key(
        session_key,
        "Pair-Setup-Encrypt-Salt",
        "Pair-Setup-Encrypt-Info",
    )
}

/// Derives the key that encrypts identities during pair-verify.
pub fn verify_key(shared: &[u8; KEY_LENGTH]) -> [u8; KEY_LENGTH] {
    derive_key(
        shared,
        "Pair-Verify-Encrypt-Salt",
        "Pair-Verify-Encrypt-Info",
    )
}

/// Derives the key that encrypts messages from the client.
pub fn client_key(shared: &[u8; KEY_LENGTH]) -> [u8; KEY_LENGTH] {
    derive_key(shared, "", "ClientEncrypt-main")
}

/// Derives the key that encrypts messages from the Apple TV.
pub fn server_key(shared: &[u8; KEY_LENGTH]) -> [u8; KEY_LENGTH] {
    derive_key(shared, "", "ServerEncrypt-main")
}

/// Parses a key.
pub fn key_bytes(bytes: &[u8]) -> Result<[u8; KEY_LENGTH]> {
    bytes
        .try_into()
        .map_err(|_| Error::Protocol("a key has the wrong length"))
}

/// Parses an identifier.
pub fn text(bytes: &[u8]) -> Result<String> {
    String::from_utf8(bytes.to_vec()).map_err(|_| Error::Protocol("an identifier is not text"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::FakeAppleTv;

    /// Parses a code.
    fn code(digits: &str) -> PairingCode {
        digits.parse().unwrap()
    }

    /// Pairs with a fake device.
    fn pair(device: &FakeAppleTv) -> Credentials {
        PairSetup::start(&[device.address()])
            .unwrap()
            .finish(&code(FakeAppleTv::CODE), "Test Mac")
            .unwrap()
    }

    /// Connects to a fake device with credentials.
    fn verify(device: &FakeAppleTv, credentials: &Credentials) -> Result<()> {
        pair_verify(&mut Connection::open(&[device.address()])?, credentials)
    }

    #[test]
    fn codes_have_four_digits() {
        assert!("0042".parse::<PairingCode>().is_ok());
        for digits in ["", "123", "12345", "12a4", "１２"] {
            assert!(digits.parse::<PairingCode>().is_err(), "{digits}");
        }
    }

    #[test]
    fn credentials_from_pairing_open_a_connection() {
        let device = FakeAppleTv::start();
        let credentials = pair(&device);
        assert_eq!(device.client_names(), ["Test Mac"]);
        verify(&device, &credentials).unwrap();
    }

    #[test]
    fn a_wrong_code_is_reported() {
        let device = FakeAppleTv::start();
        let result = PairSetup::start(&[device.address()])
            .unwrap()
            .finish(&code("0000"), "Test Mac");
        assert!(matches!(result, Err(Error::WrongCode)));
    }

    #[test]
    fn a_forgotten_client_is_reported() {
        let device = FakeAppleTv::start();
        let credentials = pair(&device);
        device.forget_clients();
        assert!(matches!(
            verify(&device, &credentials),
            Err(Error::CredentialsRejected)
        ));
    }

    #[test]
    fn an_impostor_is_rejected() {
        let device = FakeAppleTv::start();
        let mut credentials = pair(&device);
        credentials.device_public_key = Key(SigningKey::from_bytes(&[9; KEY_LENGTH])
            .verifying_key()
            .to_bytes());
        assert!(matches!(
            verify(&device, &credentials),
            Err(Error::CredentialsRejected)
        ));
    }

    #[test]
    fn an_unreachable_device_is_reported() {
        let address = FakeAppleTv::start().address();
        assert!(PairSetup::start(&[address]).is_err());
        assert!(PairSetup::start(&[]).is_err());
    }
}
