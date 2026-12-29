//! The list of zones: what zones and games say to a directory, and what it
//! answers.
//!
//! Zones connect and stay connected. What a zone claims counts only once the
//! directory has found that very zone at the address it gives: it is sent a
//! token there and asked for it back ([`question`]). These messages have a
//! number of their own, apart from the game's: a list goes on working when
//! versions differ.

use crate::cert::{sha256, Fingerprint};
use crate::msg::{cut, R, W};

/// Raised when these messages change so that old ones can't be read.
pub const SPEAKS: u16 = 3;
/// A directory listens here (zones use 7650 to 7699).
pub const PORT: u16 = 7700;
/// Zones in one message.
pub const PAGE: usize = 60;
pub const MAX_NAME: usize = 32;
pub const MAX_DESCRIPTION: usize = 200;
/// Longest address, in letters.
pub const MAX_ADDRESS: usize = 120;
const MAX_WHY: usize = 400;

pub type Token = [u8; 32];

/// A zone in its own words.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Card {
    pub name: String,
    pub description: String,
    pub players: u16,
    pub most: u16,
    pub arenas: u16,
    /// The game's messages it speaks ([`crate::msg::PROTOCOL`]).
    pub protocol: u16,
    pub version: String,
}

/// To a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// First, from a zone. `address`: where players are to go, if not where
    /// this comes from; else empty.
    Announce {
        port: u16,
        fingerprint: Fingerprint,
        address: String,
        card: Card,
    },
    /// From a zone, now and then.
    Card(Card),
    /// From a game: which zones are there?
    List,
}

/// A zone as a game is told of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listed {
    /// Empty: at the directory's own address, with `port`.
    pub address: String,
    pub port: u16,
    pub fingerprint: Fingerprint,
    pub card: Card,
}

/// How it is with the network of directories one belongs to, for everybody to
/// see (owner, 2026-12-28).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// The key of whoever began it.
    pub network: [u8; 32],
    /// Only for trying things out.
    pub test: bool,
    pub all: u8,
    /// Of them, there now.
    pub there: u8,
    /// Those have the same pilots.
    pub same: bool,
    /// One of them leads: new names can be given out.
    pub leads: bool,
}

impl Health {
    /// Nothing is lost if one directory is.
    pub fn is_good(&self) -> bool {
        self.there >= 2 && self.there == self.all && self.same && self.leads
    }

    pub fn text(&self) -> String {
        match (self.there, self.all) {
            (_, 0 | 1) => "only 1 directory!".into(),
            (1, all) => format!("only 1 of {all} directories is there!"),
            (_, all) if !self.leads => {
                format!("the first of {all} directories is gone, the next one takes over soon")
            }
            (n, all) if n < all => format!("{n} of {all} directories are there"),
            (_, all) if self.same => format!("{all} directories, all the same"),
            (_, all) => format!("{all} directories, catching up"),
        }
    }

    fn write(&self, w: W) -> W {
        let w = w.raw(&self.network).u8(u8::from(self.test));
        let w = w.u8(self.all).u8(self.there);
        w.u8(u8::from(self.same)).u8(u8::from(self.leads))
    }

    fn read(r: &mut R) -> Option<Health> {
        Some(Health {
            network: r.take()?,
            test: r.flag()?,
            all: r.u8()?,
            there: r.u8()?,
            same: r.flag()?,
            leads: r.flag()?,
        })
    }
}

/// How a zone stands with a directory.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum State {
    /// Not reached yet, or trying again.
    #[default]
    Connecting,
    /// The directory looks whether players can reach the zone.
    Checking,
    Listed,
    /// Listed, but zone and directory are in one home: whether players
    /// outside get in, the directory can't tell.
    AtHome,
    /// Why not.
    No(String),
}

/// From a directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// To a zone: show this when you are asked.
    Token(Token),
    State(State),
    /// To a game: who the directory is, and its zones; several of these if
    /// there are many.
    Zones {
        directory: String,
        first: bool,
        last: bool,
        /// None: it keeps no pilots.
        health: Option<Health>,
        zones: Vec<Listed>,
    },
}

/// Only what the original's font has, on one line, so long at most.
pub fn plain(t: &str, most: usize) -> String {
    let t: String = t
        .chars()
        .map(|c| if c.is_ascii_graphic() { c } else { ' ' })
        .collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    t.chars().take(most).collect::<String>().trim_end().into()
}

impl Card {
    /// As others may see it, whatever was sent.
    pub fn cleaned(mut self) -> Card {
        self.name = plain(&self.name, MAX_NAME);
        self.description = plain(&self.description, MAX_DESCRIPTION);
        self.version = plain(&self.version, 16);
        self
    }

    fn write(&self, w: W) -> W {
        w.text(cut(&self.name, MAX_NAME))
            .text(cut(&self.description, MAX_DESCRIPTION))
            .u16(self.players)
            .u16(self.most)
            .u16(self.arenas)
            .u16(self.protocol)
            .text(cut(&self.version, MAX_NAME))
    }

    fn read(r: &mut R) -> Option<Card> {
        let c = Card {
            name: r.text(MAX_NAME)?,
            description: r.text(MAX_DESCRIPTION)?,
            players: r.u16()?,
            most: r.u16()?,
            arenas: r.u16()?,
            protocol: r.u16()?,
            version: r.text(MAX_NAME)?,
        };
        Some(c.cleaned())
    }
}

impl State {
    pub fn is_listed(&self) -> bool {
        matches!(self, State::Listed | State::AtHome)
    }

    pub(crate) fn write(&self, w: W) -> W {
        match self {
            State::Connecting => w.u8(0),
            State::Checking => w.u8(1),
            State::Listed => w.u8(2),
            State::No(why) => w.u8(3).text(cut(why, MAX_WHY)),
            State::AtHome => w.u8(4),
        }
    }

    pub(crate) fn read(r: &mut R) -> Option<State> {
        Some(match r.u8()? {
            0 => State::Connecting,
            1 => State::Checking,
            2 => State::Listed,
            3 => State::No(plain(&r.text(MAX_WHY)?, MAX_WHY)),
            4 => State::AtHome,
            _ => return None,
        })
    }
}

/// What the first bytes say of somebody whose messages can't be read.
pub fn speaks(data: &[u8]) -> Option<u16> {
    let mut r = R(data);
    let known = (1..=3).contains(&r.u8()?);
    r.u16().filter(|_| known)
}

impl Ask {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Ask::Announce {
                port,
                fingerprint,
                address,
                card,
            } => card.write(
                W::new(1)
                    .u16(SPEAKS)
                    .u16(*port)
                    .raw(fingerprint)
                    .text(cut(address, MAX_ADDRESS)),
            ),
            Ask::Card(c) => c.write(W::new(2).u16(SPEAKS)),
            Ask::List => W::new(3).u16(SPEAKS),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Ask> {
        let mut r = R(data);
        let kind = r.u8()?;
        if r.u16()? != SPEAKS {
            return None;
        }
        let a = match kind {
            1 => Ask::Announce {
                port: r.u16()?,
                fingerprint: r.take()?,
                address: r.text(MAX_ADDRESS)?,
                card: Card::read(&mut r)?,
            },
            2 => Ask::Card(Card::read(&mut r)?),
            3 => Ask::List,
            _ => return None,
        };
        r.0.is_empty().then_some(a)
    }
}

impl Answer {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Answer::Token(t) => W::new(1).raw(t),
            Answer::State(s) => s.write(W::new(2)),
            Answer::Zones {
                directory,
                first,
                last,
                health,
                zones,
            } => W::new(3)
                .text(cut(directory, MAX_NAME))
                .u8(u8::from(*first))
                .u8(u8::from(*last))
                .list(health.as_slice(), |w, h| h.write(w))
                .list(zones, |w, z| {
                    let w = w.text(cut(&z.address, MAX_ADDRESS)).u16(z.port);
                    z.card.write(w.raw(&z.fingerprint))
                }),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Answer> {
        let mut r = R(data);
        let a = match r.u8()? {
            1 => Answer::Token(r.take()?),
            2 => Answer::State(State::read(&mut r)?),
            3 => Answer::Zones {
                directory: plain(&r.text(MAX_NAME)?, MAX_NAME),
                first: r.flag()?,
                last: r.flag()?,
                health: r.list(Health::read)?.pop(),
                zones: r.list(|r| {
                    Some(Listed {
                        address: r.text(MAX_ADDRESS)?,
                        port: r.u16()?,
                        fingerprint: r.take()?,
                        card: Card::read(r)?,
                    })
                })?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(a)
    }
}

/// Unlike any message of the game's.
const HELD: &[u8] = b"\xffsubspace-eternal: do you hold this token?\0";

/// A directory at a zone's address: did I give you this?
pub fn question(t: &Token) -> Vec<u8> {
    [HELD, t].concat()
}

pub fn read_question(data: &[u8]) -> Option<Token> {
    data.strip_prefix(HELD)?.try_into().ok()
}

/// The zone's answer, by which directory it got the token from: one that
/// passes on another's token is found out.
pub fn held(t: &Token, directory: &Fingerprint) -> [u8; 32] {
    let words: &[u8] = b"subspace-eternal: I hold it, from\0";
    sha256(&[words, t, directory].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card() -> Card {
        Card {
            name: "Night".into(),
            description: "Flags; all welcome".into(),
            players: 12,
            most: 60,
            arenas: 3,
            protocol: 12,
            version: "0.0.1".into(),
        }
    }

    #[test]
    fn messages_survive_and_junk_doesnt() {
        let asks = [
            Ask::Announce {
                port: 7650,
                fingerprint: [7; 32],
                address: "a.ply.gg:41000".into(),
                card: card(),
            },
            Ask::Card(card()),
            Ask::List,
        ];
        let answers = [
            Answer::Token([3; 32]),
            Answer::State(State::No("The port is closed.".into())),
            Answer::State(State::Listed),
            Answer::State(State::AtHome),
            Answer::Zones {
                directory: "Dave's".into(),
                first: true,
                last: false,
                health: Some(Health {
                    network: [9; 32],
                    test: true,
                    all: 3,
                    there: 2,
                    same: true,
                    leads: true,
                }),
                zones: vec![
                    Listed {
                        address: String::new(),
                        port: 7650,
                        fingerprint: [1; 32],
                        card: card(),
                    };
                    PAGE
                ],
            },
        ];
        let mut rng = crate::memory::Rng(4);
        for a in &asks {
            assert_eq!(Ask::decode(&a.encode()).as_ref(), Some(a));
        }
        for a in &answers {
            let b = a.encode();
            assert!(b.len() < crate::link::MAX_MESSAGE);
            assert_eq!(Answer::decode(&b).as_ref(), Some(a));
        }
        let asks = asks.iter().map(|a| (true, a.encode()));
        let all = asks.chain(answers.iter().map(|a| (false, a.encode())));
        for (ask, b) in all {
            for n in 0..b.len().min(400) {
                if ask {
                    assert_eq!(Ask::decode(&b[..n]), None);
                } else {
                    assert_eq!(Answer::decode(&b[..n]), None);
                }
            }
            for _ in 0..300 {
                let mut b = b.clone();
                let i = rng.below(b.len() as u32) as usize;
                b[i] = rng.below(256) as u8;
                let _ = (Ask::decode(&b), Answer::decode(&b));
            }
        }
        // Another number is told apart from junk.
        assert_eq!(speaks(&[3, 9, 0]), Some(9));
        assert_eq!(speaks(&[9, 9, 0]), None);
    }

    #[test]
    fn strangers_words_are_cleaned() {
        let c = Card {
            name: "A\n\tB  \u{202e}evil".into(),
            description: "x".repeat(200),
            ..card()
        };
        let Some(Ask::Card(c)) = Ask::decode(&Ask::Card(c).encode()) else {
            panic!()
        };
        assert_eq!(c.name, "A B evil");
        assert_eq!(c.description.len(), 200);
    }

    #[test]
    fn a_token_counts_only_from_its_directory() {
        let t = [5; 32];
        assert_eq!(read_question(&question(&t)), Some(t));
        assert_eq!(read_question(&question(&t)[1..]), None);
        assert_ne!(held(&t, &[1; 32]), held(&t, &[2; 32]));
    }
}
