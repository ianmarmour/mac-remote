//! An encrypted session, which carries commands to an Apple TV and events back.

use std::{
    net::{SocketAddr, TcpStream},
    sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    thread,
    time::Instant,
};

use tracing::{debug, info, warn};

use crate::{
    command::{App, BundleId, Button, ButtonState, PowerState, TouchPhase, TouchPoint},
    connection::{Connection, ERROR_MESSAGE, RESPONSE_TIMEOUT, Socket},
    credentials::Credentials,
    crypto::random_bytes,
    error::{Error, Result},
    frame::{FrameReader, FrameType, FrameWriter},
    opack::{Dictionary, Value},
    pairing::pair_verify,
    text_input::{TextField, TextFocus},
};

/// The entry that names a message.
pub const IDENTIFIER: &str = "_i";
/// The entry that tells events, requests, and responses apart.
pub const MESSAGE_TYPE: &str = "_t";
/// The entry that matches a response to its request.
pub const TRANSFER_ID: &str = "_x";
/// The entry that holds a message's content.
pub const CONTENT: &str = "_c";
/// The type of a message that has no response.
pub const TYPE_EVENT: u64 = 1;
/// The type of a message that expects a response.
pub const TYPE_REQUEST: u64 = 2;
/// The type of a response.
pub const TYPE_RESPONSE: u64 = 3;
/// The entry that holds a text input archive.
pub const TEXT_ARCHIVE: &str = "_tiD";
/// The entry that holds the power state.
pub const POWER_STATE: &str = "state";

/// The events that report the power state.
const POWER_EVENTS: [&str; 2] = ["SystemStatus", "TVSystemStatus"];
/// The model this client reports. tvOS expects a device that has a remote.
const CLIENT_MODEL: &str = "iPhone10,6";
/// The protocol version this client reports.
const CLIENT_VERSION: &str = "170.18";
/// The service that receives remote commands.
const REMOTE_SERVICE: &str = "com.apple.tvremoteservices";
/// The version of the remote service this client speaks.
const REMOTE_SERVICE_VERSION: &str = "1.2";

/// Something that happened on the Apple TV.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// The Apple TV fell asleep or woke up.
    Power(PowerState),
    /// A text field gained or lost focus.
    Text(TextFocus),
    /// The session ended. No other event follows.
    Disconnected,
}

/// Whether the Apple TV announces text fields to this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextInput {
    /// The Apple TV announces nothing.
    Closed,
    /// The Apple TV announces text fields.
    Open,
}

/// A connection to a paired Apple TV. It closes when it is dropped.
pub struct Session {
    /// Closes the connection.
    _socket: Socket,
    /// Sends messages.
    writer: FrameWriter<TcpStream>,
    /// Receives the responses that arrive on the reader thread.
    responses: Receiver<Dictionary>,
    /// The transfer ID of the next message.
    next_transfer: u64,
    /// Whether text input is open.
    text_input: TextInput,
    /// When the session started, which touch timestamps count from.
    started: Instant,
}

impl Session {
    /// Connects to a paired Apple TV. `client_name` is how the Apple TV refers to this Mac, and
    /// `on_event` runs on another thread for every event.
    pub fn connect(
        addresses: &[SocketAddr],
        credentials: &Credentials,
        client_name: &str,
        on_event: impl Fn(Event) + Send + 'static,
    ) -> Result<Self> {
        let started = Instant::now();
        let mut connection = Connection::open(addresses)?;
        pair_verify(&mut connection, credentials)?;
        let Connection {
            socket,
            reader,
            writer,
        } = connection;
        socket.0.set_read_timeout(None)?;
        let (sender, responses) = channel();
        thread::spawn(move || receive(reader, &sender, on_event));

        let mut session = Self {
            _socket: socket,
            writer,
            responses,
            next_transfer: u64::from(u16::from_le_bytes(random_bytes())),
            text_input: TextInput::Closed,
            started,
        };
        session.introduce(credentials, client_name)?;
        info!(elapsed = ?started.elapsed(), "connected");
        Ok(session)
    }

    /// Presses or releases a button.
    pub fn button(&mut self, button: Button, state: ButtonState) -> Result<()> {
        let content = Dictionary::from([
            ("_hBtS", (state as u64).into()),
            ("_hidC", (button as u64).into()),
        ]);
        self.request("_hidC", content).map(drop)
    }

    /// Reports a step of a swipe.
    pub fn touch(&mut self, phase: TouchPhase, point: TouchPoint) -> Result<()> {
        let elapsed = u64::try_from(self.started.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let content = Dictionary::from([
            ("_ns", elapsed.into()),
            ("_tFg", 1.into()),
            ("_cx", u64::from(point.x).into()),
            ("_tPh", (phase as u64).into()),
            ("_cy", u64::from(point.y).into()),
        ]);
        self.send_event("_hidT", content)
    }

    /// Returns the installed apps, sorted by name.
    pub fn apps(&mut self) -> Result<Vec<App>> {
        let content = self.request("FetchLaunchableApplicationsEvent", Dictionary::default())?;
        let mut apps: Vec<App> = content
            .iter()
            .filter_map(|(id, name)| {
                Some(App {
                    id: id.as_str()?.into(),
                    name: name.as_str()?.to_owned(),
                })
            })
            .collect();
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        Ok(apps)
    }

    /// Opens an app.
    pub fn launch(&mut self, app: &BundleId) -> Result<()> {
        let content = Dictionary::from([("_bundleID", app.0.as_str().into())]);
        self.request("_launchApp", content).map(drop)
    }

    /// Returns whether the Apple TV sleeps.
    pub fn power_state(&mut self) -> Result<PowerState> {
        let content = self.request("FetchAttentionState", Dictionary::default())?;
        power_state(&content).ok_or(Error::Protocol("the power state is unknown"))
    }

    /// Returns the focused text field, and reports later changes of focus as events.
    pub fn text_focus(&mut self) -> Result<TextFocus> {
        Ok(match self.text_field()? {
            Some(field) => TextFocus::Focused(field.text),
            None => TextFocus::Unfocused,
        })
    }

    /// Replaces the text of the focused text field, and returns the field afterwards.
    pub fn set_text(&mut self, text: &str) -> Result<TextFocus> {
        let Some(field) = self.text_field()? else {
            return Ok(TextFocus::Unfocused);
        };
        self.change_text(field.clear()?)?;
        if !text.is_empty() {
            self.change_text(field.insert(text)?)?;
        }
        Ok(TextFocus::Focused(text.to_owned()))
    }

    /// Reopens text input, because the Apple TV describes the focused text field only then.
    fn text_field(&mut self) -> Result<Option<TextField>> {
        if self.text_input == TextInput::Open {
            self.text_input = TextInput::Closed;
            self.request("_tiStop", Dictionary::default())?;
        }
        let content = self.request("_tiStart", Dictionary::default())?;
        self.text_input = TextInput::Open;
        content
            .get(TEXT_ARCHIVE)
            .and_then(Value::as_data)
            .map(TextField::decode)
            .transpose()
    }

    /// Sends an archive that changes the focused text field.
    fn change_text(&mut self, archive: Vec<u8>) -> Result<()> {
        let content = Dictionary::from([("_tiV", 1.into()), (TEXT_ARCHIVE, archive.into())]);
        self.send_event("_tiC", content)
    }

    /// Prepares the Apple TV for commands.
    fn introduce(&mut self, credentials: &Credentials, client_name: &str) -> Result<()> {
        let device_address = device_address(&credentials.client_id);
        let content = Dictionary::from([
            ("_bf", 0.into()),
            ("_cf", 512.into()),
            ("_clFl", 128.into()),
            // The Apple TV reports its power state only to clients that identify themselves.
            ("_i", device_address.replace(':', "").as_str().into()),
            ("_idsID", credentials.client_id.as_bytes().to_vec().into()),
            ("_pubID", device_address.to_uppercase().as_str().into()),
            ("_sf", 256.into()),
            ("_sv", CLIENT_VERSION.into()),
            ("model", CLIENT_MODEL.into()),
            ("name", client_name.into()),
        ]);
        self.request("_systemInfo", content)?;
        let content = Dictionary::from([
            ("_height", TouchPoint::SURFACE_SIZE.into()),
            ("_tFl", 0.into()),
            ("_width", TouchPoint::SURFACE_SIZE.into()),
        ]);
        self.request("_touchStart", content)?;
        let session_id = u32::from_le_bytes(random_bytes());
        let content = Dictionary::from([
            ("_srvT", REMOTE_SERVICE.into()),
            ("_sid", u64::from(session_id).into()),
        ]);
        self.request("_sessionStart", content)?;
        let content = Dictionary::from([("ProtocolVersionKey", REMOTE_SERVICE_VERSION.into())]);
        match self.request("TVRCSessionStart", content) {
            // Older tvOS versions don't know this request and work without it.
            Err(Error::Declined(reason)) => debug!(reason, "no remote client session"),
            result => drop(result?),
        }
        for event in POWER_EVENTS {
            let events = Value::Array(vec![event.into()]);
            self.send_event("_interest", Dictionary::from([("_regEvents", events)]))?;
        }
        Ok(())
    }

    /// Sends a request and waits for its response.
    fn request(&mut self, identifier: &str, content: Dictionary) -> Result<Dictionary> {
        let sent = Instant::now();
        let transfer_id = self.send(identifier, TYPE_REQUEST, content)?;
        let response = loop {
            let remaining = RESPONSE_TIMEOUT.saturating_sub(sent.elapsed());
            let response = match self.responses.recv_timeout(remaining) {
                Ok(response) => response,
                Err(RecvTimeoutError::Timeout) => return Err(Error::Timeout),
                Err(RecvTimeoutError::Disconnected) => return Err(Error::Disconnected),
            };
            // A response to an earlier request that timed out can still arrive.
            if response.get(TRANSFER_ID).and_then(Value::as_integer) == Some(transfer_id) {
                break response;
            }
        };
        debug!(identifier, elapsed = ?sent.elapsed(), "request completed");
        if let Some(message) = response.get(ERROR_MESSAGE).and_then(Value::as_str) {
            return Err(Error::Declined(message.to_owned()));
        }
        Ok(response
            .get(CONTENT)
            .and_then(Value::as_dictionary)
            .cloned()
            .unwrap_or_default())
    }

    /// Sends a message that has no response.
    fn send_event(&mut self, identifier: &str, content: Dictionary) -> Result<()> {
        self.send(identifier, TYPE_EVENT, content).map(drop)
    }

    /// Sends a message and returns its transfer ID.
    fn send(&mut self, identifier: &str, message_type: u64, content: Dictionary) -> Result<u64> {
        let transfer_id = self.next_transfer;
        self.next_transfer += 1;
        let message = Dictionary::from([
            (IDENTIFIER, identifier.into()),
            (MESSAGE_TYPE, message_type.into()),
            (CONTENT, content.into()),
            (TRANSFER_ID, transfer_id.into()),
        ]);
        self.writer.write(FrameType::Message, message)?;
        Ok(transfer_id)
    }
}

/// Forwards responses and events until the connection closes.
fn receive(
    mut reader: FrameReader<TcpStream>,
    responses: &Sender<Dictionary>,
    on_event: impl Fn(Event),
) {
    let error = loop {
        let message = match reader.read() {
            Ok((_, message)) => message,
            Err(error) => break error,
        };
        match message.get(MESSAGE_TYPE).and_then(Value::as_integer) {
            // Fails only while the session is being dropped.
            Some(TYPE_RESPONSE) => drop(responses.send(message)),
            Some(TYPE_EVENT) => {
                if let Some(event) = parse_event(&message) {
                    on_event(event);
                }
            }
            _ => {}
        }
    };
    info!(%error, "disconnected");
    on_event(Event::Disconnected);
}

/// Converts a message to the event it reports, if it is one of interest.
fn parse_event(message: &Dictionary) -> Option<Event> {
    let identifier = message.get(IDENTIFIER)?.as_str()?;
    let content = message.get(CONTENT)?.as_dictionary()?;
    match identifier {
        "_tiStarted" => {
            let archive = content.get(TEXT_ARCHIVE)?.as_data()?;
            match TextField::decode(archive) {
                Ok(field) => Some(Event::Text(TextFocus::Focused(field.text))),
                Err(error) => {
                    warn!(%error, "ignored a text field");
                    None
                }
            }
        }
        "_tiStopped" => Some(Event::Text(TextFocus::Unfocused)),
        identifier if POWER_EVENTS.contains(&identifier) => power_state(content).map(Event::Power),
        _ => None,
    }
}

/// Returns the power state a message contains.
fn power_state(content: &Dictionary) -> Option<PowerState> {
    PowerState::from_number(content.get(POWER_STATE)?.as_integer()?)
}

/// Derives a stable hardware address from a client identifier, because the protocol asks for one.
fn device_address(client_id: &str) -> String {
    let digits: Vec<char> = client_id
        .chars()
        .filter(char::is_ascii_hexdigit)
        .take(12)
        .collect();
    let octets: Vec<String> = digits
        .chunks(2)
        .map(|octet| octet.iter().collect())
        .collect();
    octets.join(":").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hardware_addresses_come_from_the_client() {
        assert_eq!(
            device_address("4D797FD3-3538-427E-A47B-A32FC6CF3A6A"),
            "4d:79:7f:d3:35:38"
        );
    }

    #[test]
    fn unknown_events_are_ignored() {
        let message = Dictionary::from([
            (IDENTIFIER, "_iMC".into()),
            (CONTENT, Dictionary::default().into()),
        ]);
        assert_eq!(parse_event(&message), None);
    }
}
