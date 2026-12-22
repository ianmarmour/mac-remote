//! The TCP connection to an Apple TV, before and during the handshakes.

use std::{
    net::{Shutdown, SocketAddr, TcpStream},
    time::Duration,
};

use tracing::debug;

use crate::{
    crypto::KEY_LENGTH,
    error::{Error, Result},
    frame::{FrameReader, FrameType, FrameWriter},
    opack::{Dictionary, Value},
    tlv8::Items,
};

/// How long to wait for a connection, a response, or room to send.
pub const RESPONSE_TIMEOUT: Duration = Duration::from_secs(5);
/// The entry of a handshake message that holds its items.
const PAIRING_DATA: &str = "_pd";
/// The entry of a failed response that describes the problem.
pub const ERROR_MESSAGE: &str = "_em";

/// An open connection.
pub struct Connection {
    /// The socket, kept to change its timeouts and to close it.
    pub socket: Socket,
    /// Receives frames.
    pub reader: FrameReader<TcpStream>,
    /// Sends frames.
    pub writer: FrameWriter<TcpStream>,
}

impl Connection {
    /// Connects to the first address that answers.
    pub fn open(addresses: &[SocketAddr]) -> Result<Self> {
        let mut result = Err(Error::Protocol("the device has no address"));
        for address in addresses {
            debug!(%address, "connecting");
            result = TcpStream::connect_timeout(address, RESPONSE_TIMEOUT)
                .map_err(Error::from)
                .and_then(Self::from_stream);
            if result.is_ok() {
                break;
            }
        }
        result
    }

    /// Wraps a connected socket.
    pub fn from_stream(stream: TcpStream) -> Result<Self> {
        stream.set_nodelay(true)?;
        stream.set_read_timeout(Some(RESPONSE_TIMEOUT))?;
        stream.set_write_timeout(Some(RESPONSE_TIMEOUT))?;
        Ok(Self {
            reader: FrameReader::new(stream.try_clone()?),
            writer: FrameWriter::new(stream.try_clone()?),
            socket: Socket(stream),
        })
    }

    /// Encrypts everything from now on.
    pub fn encrypt(&mut self, outgoing: [u8; KEY_LENGTH], incoming: [u8; KEY_LENGTH]) {
        self.writer.encrypt_with(outgoing);
        self.reader.decrypt_with(incoming);
    }

    /// Sends a handshake message. `extra` is an entry some messages carry next to their items.
    pub fn send_items(
        &mut self,
        frame_type: FrameType,
        items: &Items,
        extra: Option<(&str, u64)>,
    ) -> Result<()> {
        let mut content = Dictionary::from([(PAIRING_DATA, items.encode().into())]);
        if let Some((key, value)) = extra {
            content.insert(key, value);
        }
        self.writer.write(frame_type, content)
    }

    /// Waits for a handshake message.
    pub fn receive_items(&mut self) -> Result<(FrameType, Items)> {
        let (frame_type, content) = self.reader.read()?;
        if let Some(message) = content.get(ERROR_MESSAGE).and_then(Value::as_str) {
            return Err(Error::Declined(message.to_owned()));
        }
        let data = content
            .get(PAIRING_DATA)
            .and_then(Value::as_data)
            .ok_or(Error::Protocol("a pairing message is incomplete"))?;
        Ok((frame_type, Items::decode(data)?))
    }
}

/// A socket that closes when it is dropped, even while clones of it are in use.
pub struct Socket(pub TcpStream);

impl Drop for Socket {
    fn drop(&mut self) {
        // Fails only if the connection is already closed.
        let _ = self.0.shutdown(Shutdown::Both);
    }
}
