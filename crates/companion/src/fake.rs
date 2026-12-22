//! An Apple TV that runs inside a test.

mod handshake;

use std::{
    collections::HashMap,
    net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use crate::{connection::Connection, crypto::KEY_LENGTH, error::Result};

/// A device that accepts pairing and connections on the loopback interface until it is dropped.
pub struct FakeAppleTv {
    /// Where the device listens.
    address: SocketAddr,
    /// What the device remembers.
    state: Arc<Mutex<State>>,
}

/// What a fake device remembers.
#[derive(Default)]
struct State {
    /// The paired clients, by identifier.
    clients: HashMap<String, Client>,
    /// The sockets of the open connections.
    connections: Vec<TcpStream>,
    /// Whether the device still runs.
    is_stopped: bool,
}

/// A paired client.
struct Client {
    /// Checks the client's signatures.
    public_key: [u8; KEY_LENGTH],
    /// The name the client gave itself.
    name: String,
}

impl FakeAppleTv {
    /// The code the device shows.
    pub const CODE: &str = "1234";

    /// Starts a device.
    pub fn start() -> Self {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).expect("loopback is available");
        let address = listener.local_addr().expect("the listener is bound");
        let state = Arc::new(Mutex::new(State::default()));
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
        for stream in lock(&self.state).connections.drain(..) {
            // Fails only if the client closed the connection first.
            let _ = stream.shutdown(Shutdown::Both);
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
    connection.socket.0.set_read_timeout(None)?;
    lock(state)
        .connections
        .push(connection.socket.0.try_clone()?);
    while connection.reader.read().is_ok() {}
    Ok(())
}
