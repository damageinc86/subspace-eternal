//! One connection, however it is carried.

/// Largest message either side sends or accepts, in bytes.
pub const MAX_MESSAGE: usize = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LinkEvent {
    Message(Vec<u8>),
    /// The connection is over, and why (in words for the player, or empty
    /// when it was simply lost). Nothing comes after this.
    Closed(String),
}

pub trait Link: Send {
    /// Send a message. Reliable ones arrive once and in order; the others
    /// may be lost or overtaken, but never wait for anything.
    fn send(&mut self, reliable: bool, data: Vec<u8>);
    /// The next thing that arrived, if any. Never waits.
    fn poll(&mut self) -> Option<LinkEvent>;
    /// End the connection; the other side is told `reason`.
    fn close(&mut self, reason: &str);
    /// A number of this very connection's own, the same on both sides and
    /// on no other; once connected.
    fn connection(&self) -> Option<[u8; 32]> {
        None
    }
    /// Bytes given to [`Link::send`] that haven't left yet.
    fn queued(&self) -> usize {
        0
    }
    /// Where a player connects from, on the server's side.
    fn from(&self) -> Option<std::net::SocketAddr> {
        None
    }
    /// The server's identity, on a player's side once connected.
    fn server(&self) -> Option<crate::cert::Fingerprint> {
        None
    }
}

/// Somebody new, and his first message if it was heard already.
pub type Met = (Box<dyn Link>, Option<Vec<u8>>);

/// Where new connections come from.
pub trait Acceptor: Send {
    fn accept(&mut self) -> Option<Box<dyn Link>>;
    /// Also what he said already, if somebody else heard it.
    fn accept_met(&mut self) -> Option<Met> {
        Some((self.accept()?, None))
    }
}
