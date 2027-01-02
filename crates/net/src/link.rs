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

/// How a connection is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// There and back, in milliseconds.
    pub ping: u32,
    /// Packets sent to the other side since it stands, and lost on the way.
    pub sent: u64,
    pub lost: u64,
}

pub trait Link: Send {
    /// Send a message. Reliable ones arrive once and in order; the others
    /// may be lost or overtaken, but never wait for anything.
    fn send(&mut self, reliable: bool, data: Vec<u8>);
    /// Send a message that arrives once, but neither waits for others nor
    /// holds them up when it is lost and comes later: a shot.
    fn send_alone(&mut self, data: Vec<u8>) {
        self.send(true, data);
    }
    /// Send a piece of something big: whole and in order among its like, but
    /// behind everything else (a copy of the record must not hold up the
    /// game).
    fn send_bulk(&mut self, data: Vec<u8>) {
        self.send(true, data);
    }
    /// How the connection is, if the network knows.
    fn health(&self) -> Option<Health> {
        None
    }
    /// The next thing that arrived, if any. Never waits.
    fn poll(&mut self) -> Option<LinkEvent>;
    /// End the connection; the other side is told `reason`.
    fn close(&mut self, reason: &str);
    /// A number of this very connection's own, the same on both sides and
    /// on no other; once connected.
    fn connection(&self) -> Option<[u8; 32]> {
        None
    }
    /// Ends with this very connection: gone as soon as the link is dropped.
    fn life(&self) -> std::sync::Weak<()> {
        std::sync::Weak::new()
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

/// No connection at all.
pub struct Nobody;

impl Link for Nobody {
    fn send(&mut self, _: bool, _: Vec<u8>) {}
    fn poll(&mut self) -> Option<LinkEvent> {
        None
    }
    fn close(&mut self, _: &str) {}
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
