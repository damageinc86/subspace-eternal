//! What directories tell each other of who is where, channels and letters.
//! Nothing of it is kept but what a directory has for its own.
//!
//! Anybody can run a directory and hears this too. So a channel travels
//! under a mark only who knows its name can make, and what is said in it is
//! locked with that name by the game that says it; so is a squad's chat, for the
//! computers of those in it; letters are locked for their reader anyway, and go
//! only where he is.

use crate::book::Hash;
use crate::desk::watch::Sum;
use crate::talk::{LetterId, There, MOST_SAID, MOST_SQUAD, MOST_TEXT};
use net::cert::{sha256, Fingerprint};
use net::msg::{cut, R, W};
use net::player::{random, signed_words, Id, Key, Proof};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};

const MOST_ZONE: usize = 32;
const MOST_SEALED: usize = 700;
/// Names in one message.
pub const AT_ONCE: usize = 500;

/// A channel, for those who know its name.
pub type Tag = [u8; 8];

fn of_channel(what: &[u8], name: &str) -> [u8; 32] {
    sha256(&[b"subspace-eternal: channel\0", what, b"\0", name.as_bytes()].concat())
}

pub fn tag(channel: &str) -> Tag {
    of_channel(b"mark", channel)[..8]
        .try_into()
        .expect("8 of 32")
}

fn lock(channel: &str) -> Option<LessSafeKey> {
    let k = of_channel(b"lock", channel);
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k).ok()?))
}

/// The mark a directory knows a channel by, from what a game says. (So nobody can
/// make one that looks like a squad's.)
pub fn place(tag: &Tag) -> Tag {
    let h = sha256(&[b"subspace-eternal: channel\0place\0", &tag[..]].concat());
    h[..8].try_into().expect("8 of 32")
}

/// Something said there. (By whom the directory says.)
pub fn close(channel: &str, text: &str) -> Option<Vec<u8>> {
    let once: [u8; 12] = random().ok()?[..12].try_into().ok()?;
    let mut data = W(Vec::new()).text(cut(text, MOST_TEXT)).0;
    let n = Nonce::assume_unique_for_key(once);
    lock(channel)?
        .seal_in_place_append_tag(n, Aad::empty(), &mut data)
        .ok()?;
    Some([&once[..], &data].concat())
}

pub fn open(channel: &str, b: &[u8]) -> Option<String> {
    let once: [u8; 12] = b.get(..12)?.try_into().ok()?;
    let mut data = b[12..].to_vec();
    let n = Nonce::assume_unique_for_key(once);
    let b = lock(channel)?
        .open_in_place(n, Aad::empty(), &mut data)
        .ok()?;
    let mut r = R(b);
    Some(crate::talk::plain(&r.text(MOST_TEXT)?))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Body {
    /// This pilot's game is on the line there. `at`: the zone he says he is
    /// in.
    On {
        pilot: Id,
        there: There,
        at: Option<Fingerprint>,
        tags: Vec<Tag>,
    },
    Off {
        pilot: Id,
        device: Id,
    },
    /// Who is in a zone that reports there: all of them, or who came and
    /// went.
    Zone {
        print: Fingerprint,
        name: String,
        all: bool,
        here: Vec<Id>,
        gone: Vec<Id>,
    },
    Speak {
        tag: Tag,
        by: Id,
        sealed: Vec<u8>,
    },
    /// To a squad ([`crate::talk::Said`]).
    Squad {
        squad: Hash,
        by: Id,
        sealed: Vec<u8>,
    },
    /// For that computer of his, which is on the line there.
    Letter {
        pilot: Id,
        device: Id,
        id: LetterId,
        sealed: Vec<u8>,
    },
    /// It has these.
    Got {
        pilot: Id,
        device: Id,
        all: Vec<LetterId>,
        /// The computer's own.
        sig: Proof,
    },
    /// Read on one of his computers.
    Read {
        pilot: Id,
        device: Id,
        with: Id,
        until: u64,
        sig: Proof,
    },
    /// The directory is there, follows this one ([`crate::network`]), and takes that one
    /// for who gives out names now (nobody: zeros).
    Pulse {
        follows: Id,
        acts: Id,
    },
    /// To who leads: may this pilot have this name? And the answer.
    MayName {
        number: u32,
        pilot: Id,
        name: String,
    },
    Named {
        number: u32,
        yes: bool,
    },
    /// Of who leads: of several with this name, this one is called so.
    First {
        name: String,
        pilot: Id,
    },
    /// Of who leads, every minute.
    Sum(Box<Sum>),
    /// Two of those that can't both be true ([`crate::desk::watch`]).
    Proof(Vec<u8>, Vec<u8>),
    /// "I heard this [`Body::Sum`] when it was said": somebody else than who leads can
    /// say that that one was there.
    Heard(Vec<u8>),
    /// Test networks: whoever leads is to do this.
    Order(crate::desk::Order),
}

impl Body {
    fn write(&self) -> Vec<u8> {
        let ids = |w: W, all: &[Id]| w.list(all, |w, i| w.raw(i));
        match self {
            Body::On {
                pilot,
                there,
                at,
                tags,
            } => (there.write(W(vec![1]).raw(pilot)))
                .u8(u8::from(at.is_some()))
                .raw(&at.unwrap_or_default())
                .list(tags, |w, t| w.raw(t)),
            Body::Off { pilot, device } => W(vec![2]).raw(pilot).raw(device),
            Body::Zone {
                print,
                name,
                all,
                here,
                gone,
            } => {
                let w = (W(vec![3]).raw(print)).text(cut(name, MOST_ZONE));
                ids(ids(w.u8(u8::from(*all)), here), gone)
            }
            Body::Speak { tag, by, sealed } => W(vec![4]).raw(tag).raw(by).bytes(sealed),
            Body::Squad { squad, by, sealed } => W(vec![14]).raw(squad).raw(by).bytes(sealed),
            Body::Letter {
                pilot,
                device,
                id,
                sealed,
            } => (W(vec![5]).raw(pilot).raw(device)).raw(id).bytes(sealed),
            Body::Got {
                pilot,
                device,
                all,
                sig,
            } => (W(vec![6]).raw(pilot).raw(device))
                .list(all, |w, l| w.raw(l))
                .raw(sig),
            Body::Read {
                pilot,
                device,
                with,
                until,
                sig,
            } => (W(vec![7]).raw(pilot).raw(device).raw(with))
                .u64(*until)
                .raw(sig),
            Body::Pulse { follows, acts } => W(vec![8]).raw(follows).raw(acts),
            Body::MayName {
                number,
                pilot,
                name,
            } => W(vec![9]).u32(*number).raw(pilot).text(name),
            Body::Named { number, yes } => W(vec![10]).u32(*number).u8(u8::from(*yes)),
            Body::First { name, pilot } => W(vec![11]).text(name).raw(pilot),
            Body::Sum(s) => s.write(W(vec![12])),
            Body::Proof(a, b) => W(vec![13]).bytes(a).bytes(b),
            Body::Heard(p) => W(vec![15]).bytes(p),
            Body::Order(o) => o.write(W(vec![16])),
        }
        .0
    }

    fn read(b: &[u8]) -> Option<Body> {
        let mut r = R(b);
        let b = match r.u8()? {
            1 => Body::On {
                pilot: r.take()?,
                there: There::read(&mut r)?,
                at: {
                    let (is, at) = (r.flag()?, r.take()?);
                    is.then_some(at)
                },
                tags: (r.list(|r| r.take()))
                    .filter(|t| t.len() <= crate::talk::MOST_CHANNELS + 1)?,
            },
            2 => Body::Off {
                pilot: r.take()?,
                device: r.take()?,
            },
            3 => Body::Zone {
                print: r.take()?,
                name: net::directory::plain(&r.text(MOST_ZONE)?, MOST_ZONE),
                all: r.flag()?,
                here: r.list(|r| r.take())?,
                gone: r.list(|r| r.take())?,
            },
            4 => Body::Speak {
                tag: r.take()?,
                by: r.take()?,
                sealed: r.bytes(MOST_SAID)?,
            },
            14 => Body::Squad {
                squad: r.take()?,
                by: r.take()?,
                sealed: r.bytes(MOST_SQUAD)?,
            },
            5 => Body::Letter {
                pilot: r.take()?,
                device: r.take()?,
                id: r.take()?,
                sealed: r.bytes(MOST_SEALED)?,
            },
            6 => Body::Got {
                pilot: r.take()?,
                device: r.take()?,
                all: r.list(|r| r.take())?,
                sig: r.take()?,
            },
            7 => Body::Read {
                pilot: r.take()?,
                device: r.take()?,
                with: r.take()?,
                until: r.u64()?,
                sig: r.take()?,
            },
            8 => Body::Pulse {
                follows: r.take()?,
                acts: r.take()?,
            },
            9 => Body::MayName {
                number: r.u32()?,
                pilot: r.take()?,
                name: r.text(64)?,
            },
            10 => Body::Named {
                number: r.u32()?,
                yes: r.flag()?,
            },
            11 => Body::First {
                name: r.text(64)?,
                pilot: r.take()?,
            },
            12 => Body::Sum(Box::new(Sum::read(&mut r)?)),
            13 => Body::Proof(r.bytes(10_000)?, r.bytes(10_000)?),
            15 => Body::Heard(r.bytes(10_000)?),
            16 => Body::Order(crate::desk::Order::read(&mut r)?),
            _ => return None,
        };
        r.0.is_empty().then_some(b)
    }
}

/// On its way through directories, in the hand of the one it began at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Far {
    pub origin: Id,
    /// Only for this one; none: for all.
    pub to: Option<Id>,
    /// Each number once.
    pub number: u64,
    body: Vec<u8>,
    sig: Proof,
}

impl Far {
    fn words(to: Option<&Id>, number: u64, body: &[u8]) -> Vec<u8> {
        let head = b"subspace-eternal: from my directory to others\0";
        let w = W(head.to_vec()).raw(to.unwrap_or(&[0; 32])).u64(number);
        [&w.0[..], body].concat()
    }

    pub fn new(key: &Key, to: Option<Id>, number: u64, b: &Body) -> Far {
        let body = b.write();
        Far {
            origin: key.id(),
            sig: key.sign_words(&Far::words(to.as_ref(), number, &body)),
            to,
            number,
            body,
        }
    }

    /// `None`: it isn't his, or can't be read.
    pub fn body(&self) -> Option<Body> {
        let w = Far::words(self.to.as_ref(), self.number, &self.body);
        (signed_words(&self.origin, &w, &self.sig)).then(|| Body::read(&self.body))?
    }

    pub fn encode(&self) -> Vec<u8> {
        let w = W(Vec::new()).raw(&self.origin);
        let w = w.raw(&self.to.unwrap_or_default()).u64(self.number);
        w.raw(&self.sig).raw(&self.body).0
    }

    pub fn decode(b: &[u8]) -> Option<Far> {
        let mut r = R(b);
        let (origin, to): (Id, Id) = (r.take()?, r.take()?);
        Some(Far {
            origin,
            to: (to != [0; 32]).then_some(to),
            number: r.u64()?,
            sig: r.take()?,
            body: r.0.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_survives_and_only_its_maker_can_make_it() {
        let k = Key::from_seed(&[5; 32]);
        let all = [
            Body::On {
                pilot: [1; 32],
                there: There::new(&[1; 32], &[1; 32], &k, 5),
                at: Some([3; 32]),
                tags: vec![tag("mates")],
            },
            Body::Off {
                pilot: [1; 32],
                device: [2; 32],
            },
            Body::Zone {
                print: [4; 32],
                name: "Night".into(),
                all: true,
                here: vec![[1; 32]],
                gone: vec![],
            },
            Body::Squad {
                squad: [1; 32],
                by: [2; 32],
                sealed: vec![1; 900],
            },
            Body::Speak {
                tag: [1; 8],
                by: [2; 32],
                sealed: vec![1; 90],
            },
            Body::Letter {
                pilot: [1; 32],
                device: [2; 32],
                id: [3; 16],
                sealed: vec![4; 300],
            },
            Body::Got {
                pilot: [1; 32],
                device: [2; 32],
                all: vec![[3; 16]],
                sig: [1; 64],
            },
            Body::Read {
                pilot: [1; 32],
                device: [3; 32],
                with: [2; 32],
                until: 9,
                sig: [1; 64],
            },
        ];
        for b in all {
            let f = Far::new(&k, None, 7, &b);
            let mut g = Far::decode(&f.encode()).unwrap();
            assert_eq!((&g, g.body()), (&f, Some(b)));
            g.number = 8;
            assert_eq!(g.body(), None);
        }
    }

    #[test]
    fn a_channel_is_for_who_knows_its_name() {
        let b = close("mates", "hi all").unwrap();
        assert_eq!(open("mates", &b), Some("hi all".into()));
        assert_eq!(open("Mates", &b), None);
        assert!(!b.windows(4).any(|w| w == b"hi a"));
        assert_ne!(tag("mates"), tag("mate"));
    }
}
