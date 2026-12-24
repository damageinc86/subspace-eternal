//! What the two sides say to each other.
//!
//! Written by hand, little-endian, one type byte first. Reading never
//! trusts the sender: anything malformed is `None`.

/// Raised whenever the messages change; other versions are refused.
pub const PROTOCOL: u16 = 1;

/// Longest name and chat line accepted, in bytes.
pub const MAX_NAME: usize = 64;
pub const MAX_TEXT: usize = 512;

/// Who wants in (the design's "door").
#[derive(Clone, PartialEq, Eq)]
pub enum Who {
    /// LAN: just a name.
    Guest(String),
    /// Online, later: a short-lived pass from a login server.
    Pass(Vec<u8>),
}

/// Passes never reach a log.
impl std::fmt::Debug for Who {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Who::Guest(n) => write!(f, "Guest({n:?})"),
            Who::Pass(_) => write!(f, "Pass(..)"),
        }
    }
}

/// What a player flies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flying {
    /// Index in `ShipKind::ALL`.
    pub ship: u8,
    pub freq: u16,
    pub spectating: bool,
}

/// A ship at a moment, as in SubSpace's position packets: whole pixels,
/// speed in pixels per 10 seconds, one of 40 directions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Position {
    /// The server's clock when the ship was there.
    pub time: u32,
    pub x: i16,
    pub y: i16,
    pub vx: i16,
    pub vy: i16,
    pub direction: u8,
    /// Toggles that are on (`sim::ship::flags`).
    pub status: u8,
    /// It just appeared or warped: jump there and flash.
    pub flash: bool,
    pub energy: u16,
    pub bounty: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatKind {
    Public,
    Team,
    Private,
    /// From the server itself.
    Arena,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToServer {
    Hello {
        protocol: u16,
        version: String,
        who: Who,
        /// The ship flown out of the hangar.
        ship: u8,
        /// Proves this is the host's own player (0: it isn't).
        host_secret: u128,
    },
    Position(Position),
    Flying(Flying),
    Chat {
        kind: ChatKind,
        /// Private: the player's id.
        to: u16,
        text: String,
    },
    /// Clock question: the asker's own clock.
    SyncAsk(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToClient {
    /// You're in: your id, your name here, the zone and your team.
    Welcome {
        id: u16,
        name: String,
        zone: String,
        zone_name: String,
        flying: Flying,
        /// This is the host's own player.
        host: bool,
    },
    Entered {
        id: u16,
        name: String,
        flying: Flying,
        /// He was already here when you came in.
        already: bool,
    },
    Left {
        id: u16,
    },
    Position {
        id: u16,
        at: Position,
    },
    Flying {
        id: u16,
        flying: Flying,
    },
    Chat {
        kind: ChatKind,
        from: u16,
        text: String,
    },
    SyncAnswer {
        asked: u32,
        server: u32,
    },
}

struct W(Vec<u8>);

impl W {
    fn new(kind: u8) -> Self {
        W(vec![kind])
    }
    fn u8(mut self, v: u8) -> Self {
        self.0.push(v);
        self
    }
    fn u16(mut self, v: u16) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn i16(self, v: i16) -> Self {
        self.u16(v as u16)
    }
    fn u32(mut self, v: u32) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn u128(mut self, v: u128) -> Self {
        self.0.extend(v.to_le_bytes());
        self
    }
    fn bytes(mut self, b: &[u8]) -> Self {
        let n = b.len().min(u16::MAX as usize);
        self = self.u16(n as u16);
        self.0.extend(&b[..n]);
        self
    }
    fn text(self, s: &str) -> Self {
        self.bytes(s.as_bytes())
    }
    fn flying(self, f: &Flying) -> Self {
        self.u8(f.ship).u16(f.freq).u8(u8::from(f.spectating))
    }
    fn position(self, p: &Position) -> Self {
        self.u32(p.time)
            .i16(p.x)
            .i16(p.y)
            .i16(p.vx)
            .i16(p.vy)
            .u8(p.direction)
            .u8(p.status)
            .u8(u8::from(p.flash))
            .u16(p.energy)
            .u16(p.bounty)
    }
}

struct R<'a>(&'a [u8]);

impl R<'_> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let (a, rest) = self.0.split_first_chunk::<N>()?;
        self.0 = rest;
        Some(*a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take::<1>().map(|b| b[0])
    }
    fn flag(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }
    fn u16(&mut self) -> Option<u16> {
        self.take().map(u16::from_le_bytes)
    }
    fn i16(&mut self) -> Option<i16> {
        self.take().map(i16::from_le_bytes)
    }
    fn u32(&mut self) -> Option<u32> {
        self.take().map(u32::from_le_bytes)
    }
    fn u128(&mut self) -> Option<u128> {
        self.take().map(u128::from_le_bytes)
    }
    fn bytes(&mut self, most: usize) -> Option<Vec<u8>> {
        let n = self.u16()? as usize;
        if n > most || n > self.0.len() {
            return None;
        }
        let (a, rest) = self.0.split_at(n);
        self.0 = rest;
        Some(a.to_vec())
    }
    fn text(&mut self, most: usize) -> Option<String> {
        String::from_utf8(self.bytes(most)?).ok()
    }
    fn flying(&mut self) -> Option<Flying> {
        Some(Flying {
            ship: self.u8()?,
            freq: self.u16()?,
            spectating: self.flag()?,
        })
    }
    fn position(&mut self) -> Option<Position> {
        Some(Position {
            time: self.u32()?,
            x: self.i16()?,
            y: self.i16()?,
            vx: self.i16()?,
            vy: self.i16()?,
            direction: self.u8().filter(|d| *d < 40)?,
            status: self.u8()?,
            flash: self.flag()?,
            energy: self.u16()?,
            bounty: self.u16()?,
        })
    }
    fn chat_kind(&mut self) -> Option<ChatKind> {
        Some(match self.u8()? {
            0 => ChatKind::Public,
            1 => ChatKind::Team,
            2 => ChatKind::Private,
            3 => ChatKind::Arena,
            _ => return None,
        })
    }
}

impl ToServer {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            ToServer::Hello {
                protocol,
                version,
                who,
                ship,
                host_secret,
            } => {
                // The protocol number stays first for ever, so any version
                // can read it and refuse politely.
                let w = W::new(1).u16(*protocol).text(version);
                let w = match who {
                    Who::Guest(n) => w.u8(0).text(n),
                    Who::Pass(b) => w.u8(1).bytes(b),
                };
                w.u8(*ship).u128(*host_secret)
            }
            ToServer::Position(p) => W::new(2).position(p),
            ToServer::Flying(f) => W::new(3).flying(f),
            ToServer::Chat { kind, to, text } => W::new(4).u8(*kind as u8).u16(*to).text(text),
            ToServer::SyncAsk(t) => W::new(5).u32(*t),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = R(data);
        let m = match r.u8()? {
            1 => ToServer::Hello {
                protocol: r.u16()?,
                version: r.text(MAX_NAME)?,
                who: match r.u8()? {
                    0 => Who::Guest(r.text(MAX_NAME)?),
                    1 => Who::Pass(r.bytes(16 * 1024)?),
                    _ => return None,
                },
                ship: r.u8()?,
                host_secret: r.u128()?,
            },
            2 => ToServer::Position(r.position()?),
            3 => ToServer::Flying(r.flying()?),
            4 => ToServer::Chat {
                kind: r.chat_kind()?,
                to: r.u16()?,
                text: r.text(MAX_TEXT)?,
            },
            5 => ToServer::SyncAsk(r.u32()?),
            _ => return None,
        };
        r.0.is_empty().then_some(m)
    }

    /// The protocol number of a Hello from any version of the game.
    pub fn hello_protocol(data: &[u8]) -> Option<u16> {
        let mut r = R(data);
        (r.u8()? == 1).then(|| r.u16())?
    }
}

impl ToClient {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            ToClient::Welcome {
                id,
                name,
                zone,
                zone_name,
                flying,
                host,
            } => W::new(1)
                .u16(*id)
                .text(name)
                .text(zone)
                .text(zone_name)
                .flying(flying)
                .u8(u8::from(*host)),
            ToClient::Entered {
                id,
                name,
                flying,
                already,
            } => W::new(2)
                .u16(*id)
                .text(name)
                .flying(flying)
                .u8(u8::from(*already)),
            ToClient::Left { id } => W::new(3).u16(*id),
            ToClient::Position { id, at } => W::new(4).u16(*id).position(at),
            ToClient::Flying { id, flying } => W::new(5).u16(*id).flying(flying),
            ToClient::Chat { kind, from, text } => W::new(6).u8(*kind as u8).u16(*from).text(text),
            ToClient::SyncAnswer { asked, server } => W::new(7).u32(*asked).u32(*server),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Self> {
        let mut r = R(data);
        let m = match r.u8()? {
            1 => ToClient::Welcome {
                id: r.u16()?,
                name: r.text(MAX_NAME)?,
                zone: r.text(MAX_NAME)?,
                zone_name: r.text(MAX_NAME)?,
                flying: r.flying()?,
                host: r.flag()?,
            },
            2 => ToClient::Entered {
                id: r.u16()?,
                name: r.text(MAX_NAME)?,
                flying: r.flying()?,
                already: r.flag()?,
            },
            3 => ToClient::Left { id: r.u16()? },
            4 => ToClient::Position {
                id: r.u16()?,
                at: r.position()?,
            },
            5 => ToClient::Flying {
                id: r.u16()?,
                flying: r.flying()?,
            },
            6 => ToClient::Chat {
                kind: r.chat_kind()?,
                from: r.u16()?,
                text: r.text(MAX_TEXT)?,
            },
            7 => ToClient::SyncAnswer {
                asked: r.u32()?,
                server: r.u32()?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(m)
    }
}

/// `text` cut to at most `most` bytes, never inside a letter.
pub fn cut(text: &str, most: usize) -> &str {
    let mut end = text.len().min(most);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Rng;

    fn position() -> Position {
        Position {
            time: 0xFFFF_FFF0,
            x: 8200,
            y: -3,
            vx: -2500,
            vy: 2500,
            direction: 39,
            status: 9,
            flash: true,
            energy: 1700,
            bounty: 65535,
        }
    }

    fn flying() -> Flying {
        Flying {
            ship: 7,
            freq: 8025,
            spectating: true,
        }
    }

    fn to_server() -> Vec<ToServer> {
        vec![
            ToServer::Hello {
                protocol: PROTOCOL,
                version: "0.0.1".into(),
                who: Who::Guest("Dave".into()),
                ship: 3,
                host_secret: u128::MAX - 5,
            },
            ToServer::Hello {
                protocol: 9,
                version: String::new(),
                who: Who::Pass(vec![0, 255, 7]),
                ship: 0,
                host_secret: 0,
            },
            ToServer::Position(position()),
            ToServer::Flying(flying()),
            ToServer::Chat {
                kind: ChatKind::Private,
                to: 4,
                text: "héllo".into(),
            },
            ToServer::SyncAsk(77),
        ]
    }

    fn to_client() -> Vec<ToClient> {
        vec![
            ToClient::Welcome {
                id: 2,
                name: "Dave (2)".into(),
                zone: "svs".into(),
                zone_name: "SVS".into(),
                flying: flying(),
                host: true,
            },
            ToClient::Entered {
                id: 300,
                name: "Ann".into(),
                flying: flying(),
                already: false,
            },
            ToClient::Left { id: 9 },
            ToClient::Position {
                id: 1,
                at: position(),
            },
            ToClient::Flying {
                id: 1,
                flying: flying(),
            },
            ToClient::Chat {
                kind: ChatKind::Arena,
                from: 0,
                text: "x".into(),
            },
            ToClient::SyncAnswer {
                asked: 1,
                server: 2,
            },
        ]
    }

    #[test]
    fn messages_survive_the_trip() {
        for m in to_server() {
            assert_eq!(ToServer::decode(&m.encode()), Some(m));
        }
        for m in to_client() {
            assert_eq!(ToClient::decode(&m.encode()), Some(m));
        }
    }

    #[test]
    fn cut_or_padded_messages_are_refused() {
        for b in to_server().iter().map(ToServer::encode) {
            for n in 0..b.len() {
                assert_eq!(ToServer::decode(&b[..n]), None);
            }
            assert_eq!(ToServer::decode(&[&b[..], &[0]].concat()), None);
        }
        for b in to_client().iter().map(ToClient::encode) {
            for n in 0..b.len() {
                assert_eq!(ToClient::decode(&b[..n]), None);
            }
        }
    }

    #[test]
    fn garbage_never_panics() {
        let mut r = Rng(5);
        for _ in 0..20_000 {
            let n = r.below(60) as usize;
            let mut b: Vec<u8> = (0..n).map(|_| r.below(256) as u8).collect();
            if let Some(k) = b.first_mut() {
                *k %= 9;
            }
            let _ = ToServer::decode(&b);
            let _ = ToClient::decode(&b);
            let _ = ToServer::hello_protocol(&b);
        }
    }

    #[test]
    fn any_versions_hello_shows_its_protocol() {
        assert_eq!(ToServer::hello_protocol(&[1, 7, 0, 99, 99]), Some(7));
        assert_eq!(ToServer::hello_protocol(&[2, 7, 0]), None);
    }

    #[test]
    fn a_pass_is_never_printed() {
        assert_eq!(format!("{:?}", Who::Pass(b"secret".to_vec())), "Pass(..)");
    }

    #[test]
    fn cutting_keeps_letters_whole() {
        assert_eq!(cut("aé", 2), "a");
        assert_eq!(cut("aé", 3), "aé");
    }
}
