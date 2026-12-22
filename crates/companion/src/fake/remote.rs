//! The Apple TV's side of an encrypted session.

use std::net::SocketAddr;

use super::{Received, State};
use crate::{
    command::PowerState,
    connection::ERROR_MESSAGE,
    error::{Error, Result},
    frame::FrameType,
    opack::{Dictionary, Value},
    session::{
        CONTENT, IDENTIFIER, MESSAGE_TYPE, POWER_STATE, TEXT_ARCHIVE, TRANSFER_ID, TYPE_EVENT,
        TYPE_REQUEST, TYPE_RESPONSE,
    },
    text_input::server,
};

/// Identifies the text field.
const TEXT_SESSION: &[u8] = b"0123456789abcdef";
/// The number of the button that starts sleep.
const BUTTON_SLEEP: u64 = 12;
/// The number of the button that ends sleep.
const BUTTON_WAKE: u64 = 13;
/// The transfer ID of events, which clients ignore.
const EVENT_TRANSFER_ID: u64 = 1234;
/// The installed apps, as identifiers and names.
const APPS: [(&str, &str); 3] = [
    ("com.example.video", "Video"),
    ("com.example.arcade", "arcade"),
    ("com.example.music", "Music"),
];

/// Handles a message and answers it if it is a request.
pub fn handle(state: &mut State, peer: SocketAddr, message: &Dictionary) -> Result<()> {
    let identifier = message
        .get(IDENTIFIER)
        .and_then(Value::as_str)
        .ok_or(Error::Protocol("a message has no identifier"))?;
    let content = message
        .get(CONTENT)
        .and_then(Value::as_dictionary)
        .ok_or(Error::Protocol("a message has no content"))?;
    let result = perform(state, identifier, content);
    if message.get(MESSAGE_TYPE) != Some(&TYPE_REQUEST.into()) {
        return result.map(drop);
    }
    let result = match result {
        Ok(content) => (CONTENT, content.into()),
        Err(error) => (ERROR_MESSAGE, error.to_string().as_str().into()),
    };
    let response = Dictionary::from([
        (MESSAGE_TYPE, TYPE_RESPONSE.into()),
        (
            TRANSFER_ID,
            message.get(TRANSFER_ID).cloned().unwrap_or(Value::Null),
        ),
        result,
    ]);
    let connection = state
        .connections
        .iter_mut()
        .find(|connection| {
            connection
                .stream
                .peer_addr()
                .is_ok_and(|other| other == peer)
        })
        .ok_or(Error::Disconnected)?;
    connection.writer.write(FrameType::Message, response)
}

/// Performs what a message asks for, and returns the content of the response.
fn perform(state: &mut State, identifier: &str, content: &Dictionary) -> Result<Dictionary> {
    match identifier {
        "_systemInfo" | "_touchStart" | "_interest" | "_tiStop" => {}
        "_sessionStart" => return Ok(Dictionary::from([("_sid", 5555.into())])),
        "FetchAttentionState" => return Ok(power_content(state.power)),
        "FetchLaunchableApplicationsEvent" => {
            return Ok(Dictionary::from(APPS.map(|(id, name)| (id, name.into()))));
        }
        "_tiStart" => return Ok(text_content(state)),
        "_tiC" => {
            let archive = require(content, TEXT_ARCHIVE, Value::as_data)?;
            if let Some(text) = state.text.take() {
                state.text = Some(server::apply(archive, TEXT_SESSION, text)?);
            }
        }
        "_hidC" => {
            let button = require(content, "_hidC", Value::as_integer)?;
            let button_state = require(content, "_hBtS", Value::as_integer)?;
            state.received.push(Received::Button(button, button_state));
            match button {
                BUTTON_SLEEP => change_power(state, PowerState::Asleep),
                BUTTON_WAKE => change_power(state, PowerState::Awake),
                _ => {}
            }
        }
        "_hidT" => {
            let phase = require(content, "_tPh", Value::as_integer)?;
            let x = require(content, "_cx", Value::as_integer)?;
            let y = require(content, "_cy", Value::as_integer)?;
            state.received.push(Received::Touch(phase, [x, y]));
        }
        "_launchApp" => {
            let app = require(content, "_bundleID", Value::as_str)?;
            state.received.push(Received::Launch(app.to_owned()));
        }
        _ => return Err(Error::Declined("No request handler".to_owned())),
    }
    Ok(Dictionary::default())
}

/// Returns an entry that a message must have.
fn require<'a, T: 'a>(
    content: &'a Dictionary,
    key: &str,
    convert: impl Fn(&'a Value) -> Option<T>,
) -> Result<T> {
    content
        .get(key)
        .and_then(convert)
        .ok_or(Error::Protocol("a message is incomplete"))
}

/// Changes the power state and tells every client.
pub fn change_power(state: &mut State, power: PowerState) {
    state.power = power;
    broadcast(state, "TVSystemStatus", power_content(power));
}

/// Sends an event to every client.
pub fn broadcast(state: &mut State, identifier: &str, content: Dictionary) {
    let event = Dictionary::from([
        (IDENTIFIER, identifier.into()),
        (MESSAGE_TYPE, TYPE_EVENT.into()),
        (TRANSFER_ID, EVENT_TRANSFER_ID.into()),
        (CONTENT, content.into()),
    ]);
    state.connections.retain_mut(|connection| {
        let event = event.clone();
        connection.writer.write(FrameType::Message, event).is_ok()
    });
}

/// Returns the content that describes the focused text field.
pub fn text_content(state: &State) -> Dictionary {
    let archive = state
        .text
        .as_ref()
        .and_then(|text| server::announce(TEXT_SESSION, text).ok());
    match archive {
        Some(archive) => Dictionary::from([(TEXT_ARCHIVE, archive.into())]),
        None => Dictionary::default(),
    }
}

/// Returns the content that describes the power state.
fn power_content(power: PowerState) -> Dictionary {
    let number: u64 = match power {
        PowerState::Asleep => 1,
        PowerState::Awake => 3,
    };
    Dictionary::from([(POWER_STATE, number.into())])
}
