//! The errors a client can run into.

use std::io;

use thiserror::Error;

/// A specialized result for this crate.
pub type Result<T> = std::result::Result<T, Error>;

/// Why an operation failed. The messages are written for the user.
#[derive(Debug, Error)]
pub enum Error {
    /// The network failed in a way that is neither a timeout nor a closed connection.
    #[error("the Apple TV can't be reached: {0}")]
    Network(io::Error),
    /// The Apple TV did not answer in time.
    #[error("the Apple TV didn't answer in time")]
    Timeout,
    /// The connection closed.
    #[error("the connection to the Apple TV was lost")]
    Disconnected,
    /// The pairing code did not match the one on the Apple TV's screen.
    #[error("that code doesn't match the one on the screen")]
    WrongCode,
    /// The Apple TV does not accept pairing right now.
    #[error("the Apple TV refused to pair: {0}")]
    PairingRefused(&'static str),
    /// The stored credentials no longer work, so the device must be paired again.
    #[error("the Apple TV no longer recognizes this Mac")]
    CredentialsRejected,
    /// The Apple TV understood a request but declined it.
    #[error("the Apple TV declined the request: {0}")]
    Declined(String),
    /// The Apple TV sent something that does not follow the protocol.
    #[error("the Apple TV sent an unexpected message: {0}")]
    Protocol(&'static str),
    /// The operating system could not provide discovery.
    #[error("the network can't be searched: {0}")]
    Discovery(String),
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        match error.kind() {
            io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock => Self::Timeout,
            io::ErrorKind::UnexpectedEof
            | io::ErrorKind::ConnectionReset
            | io::ErrorKind::ConnectionAborted
            | io::ErrorKind::NotConnected
            | io::ErrorKind::BrokenPipe => Self::Disconnected,
            _ => Self::Network(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closed_connections_and_timeouts_are_told_apart() {
        let from = |kind: io::ErrorKind| Error::from(io::Error::from(kind));
        assert!(matches!(from(io::ErrorKind::WouldBlock), Error::Timeout));
        assert!(matches!(
            from(io::ErrorKind::UnexpectedEof),
            Error::Disconnected
        ));
        assert!(matches!(
            from(io::ErrorKind::HostUnreachable),
            Error::Network(_)
        ));
    }
}
