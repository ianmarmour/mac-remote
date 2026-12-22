//! The Apple TV's side of the handshakes.

use std::sync::Mutex;

use ed25519_dalek::{Signer, SigningKey};
use x25519_dalek::{PublicKey, StaticSecret};

use super::{Client, FakeAppleTv, State, lock};
use crate::{
    connection::Connection,
    crypto::{KEY_LENGTH, open_named, random_bytes, seal_named},
    error::{Error, Result},
    frame::FrameType,
    opack::Value,
    pairing::{
        SetupRole, client_key, is_signed, key_bytes, server_key, setup_key, setup_statement, text,
        verify_key, verify_statement,
    },
    srp,
    tlv8::{Items, Tag},
};

/// The identifier the device signs with.
const DEVICE_ID: &str = "5D797FD3-3538-427E-A47B-A32FC6CF3A6A";
/// The seed of the device's long-term key.
const DEVICE_SECRET: [u8; KEY_LENGTH] = [0xAA; KEY_LENGTH];
/// The error for a wrong code or an unknown client.
const ERROR_AUTHENTICATION: u8 = 2;

/// Pairs a client, or authenticates it and encrypts the connection.
pub fn run(connection: &mut Connection, state: &Mutex<State>) -> Result<()> {
    let (frame_type, request) = connection.receive_items()?;
    match frame_type {
        FrameType::PairSetupStart => setup(connection, state),
        FrameType::PairVerifyStart => verify(connection, state, &request),
        _ => Err(Error::Protocol("the handshake is missing")),
    }
}

/// Pairs a client.
fn setup(connection: &mut Connection, state: &Mutex<State>) -> Result<()> {
    let salt: [u8; 16] = random_bytes();
    let server = srp::Server::new(random_bytes(), FakeAppleTv::CODE, &salt);
    let response = Items::default()
        .with(Tag::State, [2])
        .with(Tag::Salt, salt)
        .with(Tag::PublicKey, server.public_key());
    connection.send_items(FrameType::PairSetupNext, &response, Some(("_pwTy", 1)))?;

    // The user takes a while to enter the code.
    connection.socket.0.set_read_timeout(None)?;
    let (_, request) = connection.receive_items()?;
    let outcome = server.finish(request.require(Tag::PublicKey)?)?;
    let response = Items::default().with(Tag::State, [4]);
    if request.require(Tag::Proof)? != outcome.client_proof {
        let response = response.with(Tag::Error, [ERROR_AUTHENTICATION]);
        return connection.send_items(FrameType::PairSetupNext, &response, None);
    }
    let response = response.with(Tag::Proof, outcome.server_proof);
    connection.send_items(FrameType::PairSetupNext, &response, None)?;

    let (_, request) = connection.receive_items()?;
    let key = setup_key(&outcome.session_key);
    let sealed = request.require(Tag::EncryptedData)?;
    let identity = Items::decode(&open_named(key, b"PS-Msg05", sealed)?)?;
    let client_id = text(identity.require(Tag::Identifier)?)?;
    let public_key = key_bytes(identity.require(Tag::PublicKey)?)?;
    let statement = setup_statement(
        &outcome.session_key,
        SetupRole::Controller,
        &client_id,
        &public_key,
    );
    if !is_signed(&public_key, &statement, identity.require(Tag::Signature)?) {
        return Err(Error::Protocol("the client's signature is wrong"));
    }
    let info = Value::decode(identity.require(Tag::Info)?)?;
    let name = info
        .as_dictionary()
        .and_then(|info| info.get("name"))
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    lock(state)
        .clients
        .insert(client_id, Client { public_key, name });

    let signing_key = SigningKey::from_bytes(&DEVICE_SECRET);
    let public_key = signing_key.verifying_key().to_bytes();
    let signature = signing_key.sign(&setup_statement(
        &outcome.session_key,
        SetupRole::Accessory,
        DEVICE_ID,
        &public_key,
    ));
    let identity = Items::default()
        .with(Tag::Identifier, DEVICE_ID)
        .with(Tag::PublicKey, public_key)
        .with(Tag::Signature, signature.to_bytes());
    let response = Items::default().with(Tag::State, [6]).with(
        Tag::EncryptedData,
        seal_named(key, b"PS-Msg06", &identity.encode()),
    );
    connection.send_items(FrameType::PairSetupNext, &response, None)
}

/// Authenticates a client and encrypts the connection.
fn verify(connection: &mut Connection, state: &Mutex<State>, request: &Items) -> Result<()> {
    let client_public = key_bytes(request.require(Tag::PublicKey)?)?;
    let secret = StaticSecret::from(random_bytes());
    let server_public = PublicKey::from(&secret).to_bytes();
    let shared = secret.diffie_hellman(&PublicKey::from(client_public));
    let key = verify_key(shared.as_bytes());
    let statement = verify_statement(&server_public, DEVICE_ID.as_bytes(), &client_public);
    let signature = SigningKey::from_bytes(&DEVICE_SECRET).sign(&statement);
    let identity = Items::default()
        .with(Tag::Identifier, DEVICE_ID)
        .with(Tag::Signature, signature.to_bytes());
    let response = Items::default()
        .with(Tag::State, [2])
        .with(Tag::PublicKey, server_public)
        .with(
            Tag::EncryptedData,
            seal_named(key, b"PV-Msg02", &identity.encode()),
        );
    connection.send_items(FrameType::PairVerifyNext, &response, None)?;

    let (_, request) = connection.receive_items()?;
    let sealed = request.require(Tag::EncryptedData)?;
    let identity = Items::decode(&open_named(key, b"PV-Msg03", sealed)?)?;
    let client_id = text(identity.require(Tag::Identifier)?)?;
    let statement = verify_statement(&client_public, client_id.as_bytes(), &server_public);
    let signature = identity.require(Tag::Signature)?;
    let is_known = lock(state)
        .clients
        .get(&client_id)
        .is_some_and(|client| is_signed(&client.public_key, &statement, signature));
    let response = Items::default().with(Tag::State, [4]);
    if !is_known {
        let response = response.with(Tag::Error, [ERROR_AUTHENTICATION]);
        connection.send_items(FrameType::PairVerifyNext, &response, None)?;
        return Err(Error::CredentialsRejected);
    }
    connection.send_items(FrameType::PairVerifyNext, &response, None)?;
    connection.encrypt(server_key(shared.as_bytes()), client_key(shared.as_bytes()));
    Ok(())
}
