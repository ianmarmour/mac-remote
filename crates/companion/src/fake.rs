//! An Apple TV that runs inside a test.

mod handshake;
mod remote;

use std::{
    collections::HashMap,
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use crate::{
    command::PowerState,
    connection::Connection,
    crypto::KEY_LENGTH,
    error::Result,
    frame::{FrameReader, FrameType, FrameWriter},
    opack::Dictionary,
};

/// How long to wait for something to happen on the device.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long to wait between two looks at the device.
const POLL_INTERVAL: Duration = Duration::from_millis(2);

/// A device that accepts pairing and connections on the loopback interface until it is dropped.
pub struct FakeAppleTv {
    /// Where the device listens.
    address: SocketAddr,
    /// What the device remembers.
    state: Arc<Mutex<State>>,
}

/// Something a client did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    /// The client changed a button to a state, both given by number.
    Button(u64, u64),
    /// The client touched a point, in a phase given by number.
    Touch(u64, [u64; 2]),
}

/// What a fake device remembers.
struct State {
    /// The paired clients, by identifier.
    clients: HashMap<String, Client>,
    /// The open connections.
    connections: Vec<OpenConnection>,
    /// What clients did.
    received: Vec<Received>,
    /// The text of the focused text field, if there is one.
    text: Option<String>,
    /// Whether the device sleeps.
    power: PowerState,
    /// Whether the device answers.
    responsiveness: Responsiveness,
    /// Whether the device still runs.
    is_stopped: bool,
}

/// Whether a device answers requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Responsiveness {
    /// The device answers.
    Responsive,
    /// The device keeps its connections open but answers nothing.
    Unresponsive,
}

/// A paired client.
struct Client {
    /// Checks the client's signatures.
    public_key: [u8; KEY_LENGTH],
    /// The name the client gave itself.
    name: String,
}

/// An authenticated connection.
struct OpenConnection {
    /// The client's address, which tells connections apart.
    peer: SocketAddr,
    /// Closes the connection.
    stream: TcpStream,
    /// Sends messages to the client.
    writer: FrameWriter<TcpStream>,
}

impl FakeAppleTv {
    /// The code the device shows.
    pub const CODE: &str = "1234";

    /// Starts a device.
    pub fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("loopback is available");
        let address = listener.local_addr().expect("the listener is bound");
        let state = Arc::new(Mutex::new(State {
            clients: HashMap::new(),
            connections: Vec::new(),
            received: Vec::new(),
            text: None,
            power: PowerState::Awake,
            responsiveness: Responsiveness::Responsive,
            is_stopped: false,
        }));
        let shared = Arc::clone(&state);
        thread::spawn(move || {
            for stream in listener.incoming().map_while(|stream| stream.ok()) {
                if lock(&shared).is_stopped {
                    break;
                }
                let shared = Arc::clone(&shared);
                thread::spawn(move || serve(stream, &shared));
            }
        });
        Self { address, state }
    }

    /// Returns where the device listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }

    /// Returns the names of the paired clients.
    pub fn client_names(&self) -> Vec<String> {
        let state = lock(&self.state);
        let names = state.clients.values().map(|client| client.name.clone());
        names.collect()
    }

    /// Removes every paired client, as its owner can in the settings.
    pub fn forget_clients(&self) {
        lock(&self.state).clients.clear();
    }

    /// Closes every open connection.
    pub fn disconnect(&self) {
        for connection in lock(&self.state).connections.drain(..) {
            // Fails only if the client closed the connection first.
            let _ = connection.stream.shutdown(Shutdown::Both);
        }
    }

    /// Stops answering, as a device that lost its network does.
    pub fn freeze(&self) {
        lock(&self.state).responsiveness = Responsiveness::Unresponsive;
    }

    /// Returns what clients did, once there are at least `count` actions.
    pub fn received(&self, count: usize) -> Vec<Received> {
        self.wait(|state| (state.received.len() >= count).then(|| state.received.clone()))
    }

    /// Waits until `count` clients are connected.
    pub fn wait_for_connections(&self, count: usize) {
        self.wait(|state| (state.connections.len() == count).then_some(()));
    }

    /// Waits until the focused text field contains `text`.
    pub fn wait_for_text(&self, text: &str) {
        self.wait(|state| (state.text.as_deref() == Some(text)).then_some(()));
    }

    /// Focuses a text field that contains `text`, or removes the focus.
    pub fn focus_text(&self, text: Option<&str>) {
        let mut state = lock(&self.state);
        state.text = text.map(str::to_owned);
        let (identifier, content) = match text {
            Some(_) => ("_tiStarted", remote::text_content(&state)),
            None => ("_tiStopped", Dictionary::default()),
        };
        remote::broadcast(&mut state, identifier, content);
    }

    /// Puts the device to sleep or wakes it up.
    pub fn set_power(&self, power: PowerState) {
        remote::change_power(&mut lock(&self.state), power);
    }

    /// Polls the state until `condition` returns something.
    fn wait<T>(&self, condition: impl Fn(&State) -> Option<T>) -> T {
        let start = Instant::now();
        loop {
            if let Some(result) = condition(&lock(&self.state)) {
                return result;
            }
            assert!(start.elapsed() < PATIENCE, "the device never got there");
            thread::sleep(POLL_INTERVAL);
        }
    }
}

impl Drop for FakeAppleTv {
    fn drop(&mut self) {
        lock(&self.state).is_stopped = true;
        self.disconnect();
        // Wakes the listener so that it notices.
        let _ = TcpStream::connect(self.address);
    }
}

/// Locks the state, even after a failed test.
fn lock(state: &Mutex<State>) -> MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Serves one connection until it closes.
fn serve(stream: TcpStream, state: &Mutex<State>) -> Result<()> {
    let mut connection = Connection::from_stream(stream)?;
    handshake::run(&mut connection, state)?;
    let Connection {
        socket,
        reader,
        writer,
    } = connection;
    socket.0.set_read_timeout(None)?;
    let peer = socket.0.peer_addr()?;
    lock(state).connections.push(OpenConnection {
        peer,
        stream: socket.0.try_clone()?,
        writer,
    });
    let result = answer(reader, peer, state);
    let connections = &mut lock(state).connections;
    connections.retain(|connection| connection.peer != peer);
    result
}

/// Answers a client until it closes the connection.
fn answer(
    mut reader: FrameReader<TcpStream>,
    peer: SocketAddr,
    state: &Mutex<State>,
) -> Result<()> {
    while let Ok((FrameType::Message, message)) = reader.read() {
        let mut state = lock(state);
        if state.responsiveness == Responsiveness::Responsive {
            remote::handle(&mut state, peer, &message)?;
        }
    }
    Ok(())
}
