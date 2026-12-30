//! Pilots who talk to each other: what games and zones say to the database
//! over their standing line ([`crate::say::Say::Line`]), and letters that
//! only their reader can open.
//!
//! A letter is locked for each computer of its reader, and signed inside by
//! the writer's. So neither the database nor a zone can read, change or
//! invent one.

use crate::book::Hash;
use crate::far::Tag;
use crate::results::{Been, Played, Sheet, Signed};
use crate::story::{Story, Told};
use net::cert::{fingerprint_of, sha256, signed_by, Fingerprint, Identity};
use net::msg::{cut, R, W};
use net::player::{signed_words, Id, Key, Proof};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use x25519_dalek::{PublicKey, StaticSecret};

/// Longest line, as in the original.
pub const MOST_TEXT: usize = 250;
/// Channels of one pilot, and their longest name (SSCB).
pub const MOST_CHANNELS: usize = 20;
/// Records and games in one message.
pub const MOST_OFFERED: usize = 500;
pub const LONGEST_CHANNEL: usize = 23;
/// Chats whose people's whereabouts one game is told.
pub const MOST_WATCHED: usize = 200;
/// Letters asked about at once.
pub const MOST_ASKED: usize = 100;
/// Longest locked letter.
const MOST_SEALED: usize = 700;
/// Something said in a channel, locked.
pub const MOST_SAID: usize = 400;
/// Something said to a squad, with a key for each computer.
pub const MOST_SQUAD: usize = 30_000;
/// Computers it is locked for.
const MOST_ONLINE: usize = 500;
/// Pilots of a squad told of, and asked for at once.
pub const MOST_MATES: usize = 300;
/// Locked copies of one letter: all computers of two pilots.
const MOST_PARTS: usize = 32;
const MOST_ZONE: usize = 32;

pub type LetterId = [u8; 16];

/// The key letters to one computer are locked with, in its own hand.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoxKey {
    pub device: Id,
    pub key: [u8; 32],
    /// When it was made: of two the newer one counts.
    pub made: u64,
    pub sig: Proof,
}

fn box_words(book: &Id, pilot: &Id, key: &[u8; 32], made: u64) -> Vec<u8> {
    let head = b"subspace-eternal: lock letters to me with this\0";
    [&head[..], book, pilot, key, &made.to_le_bytes()].concat()
}

impl BoxKey {
    pub fn new(
        book: &Id,
        pilot: &Id,
        device: &Key,
        (secret, made): (&StaticSecret, u64),
    ) -> BoxKey {
        let key = *PublicKey::from(secret).as_bytes();
        BoxKey {
            device: device.id(),
            key,
            made,
            sig: device.sign_words(&box_words(book, pilot, &key, made)),
        }
    }

    pub fn is_real(&self, book: &Id, pilot: &Id) -> bool {
        signed_words(
            &self.device,
            &box_words(book, pilot, &self.key, self.made),
            &self.sig,
        )
    }

    pub fn write(&self, w: W) -> W {
        (w.raw(&self.device).raw(&self.key))
            .u64(self.made)
            .raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<BoxKey> {
        Some(BoxKey {
            device: r.take()?,
            key: r.take()?,
            made: r.u64()?,
            sig: r.take()?,
        })
    }
}

/// What is in a letter.
#[derive(Clone, PartialEq, Eq)]
pub struct Letter {
    pub id: LetterId,
    pub from: Id,
    pub to: Id,
    /// Seconds since 1970, by the writer's clock.
    pub time: u64,
    pub text: String,
}

/// (Never in a log.)
impl std::fmt::Debug for Letter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Letter(..)")
    }
}

impl Letter {
    fn body(&self, book: &Id) -> Vec<u8> {
        let head = b"subspace-eternal: my letter\0";
        W(head.to_vec())
            .raw(book)
            .raw(&self.id)
            .raw(&self.from)
            .raw(&self.to)
            .u64(self.time)
            .text(&self.text)
            .0
    }
}

/// "I am on the line at this directory now", in the hand of a pilot's
/// computer: other directories believe nobody else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct There {
    pub device: Id,
    /// By the pilot's clock: the newest counts.
    pub time: u64,
    sig: Proof,
}

fn there_words(directory: &Id, pilot: &Id, time: u64) -> Vec<u8> {
    let head = b"subspace-eternal: I am at this directory\0";
    W(head.to_vec()).raw(directory).raw(pilot).u64(time).0
}

impl There {
    pub fn new(directory: &Id, pilot: &Id, device: &Key, time: u64) -> There {
        There {
            device: device.id(),
            time,
            sig: device.sign_words(&there_words(directory, pilot, time)),
        }
    }

    pub fn is_real(&self, directory: &Id, pilot: &Id) -> bool {
        let w = there_words(directory, pilot, self.time);
        signed_words(&self.device, &w, &self.sig)
    }

    pub fn write(&self, w: W) -> W {
        w.raw(&self.device).u64(self.time).raw(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<There> {
        Some(There {
            device: r.take()?,
            time: r.u64()?,
            sig: r.take()?,
        })
    }
}

/// "I have these letters."
pub fn got_words(pilot: &Id, all: &[LetterId]) -> Vec<u8> {
    let head = b"subspace-eternal: I have these letters\0";
    W(head.to_vec()).raw(pilot).list(all, |w, l| w.raw(l)).0
}

/// "I read what he wrote up to then."
pub fn read_words(pilot: &Id, with: &Id, until: u64) -> Vec<u8> {
    let head = b"subspace-eternal: I read his letters\0";
    W(head.to_vec()).raw(pilot).raw(with).u64(until).0
}

fn lock(shared: &[u8; 32], once: &[u8; 32], to: &[u8; 32]) -> Option<LessSafeKey> {
    let head = b"subspace-eternal: a letter's lock\0";
    let k = sha256(&[&head[..], shared, once, to].concat());
    Some(LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k).ok()?))
}

/// (Each lock is used once.)
fn nonce() -> Nonce {
    Nonce::assume_unique_for_key([0; 12])
}

/// Only for the computer with this key.
pub fn seal(book: &Id, l: &Letter, by: &Key, to: &BoxKey) -> Result<Vec<u8>, String> {
    let once = StaticSecret::from(net::player::random()?);
    let public = *PublicKey::from(&once).as_bytes();
    let shared = once.diffie_hellman(&PublicKey::from(to.key));
    let no = "That letter can't be locked.";
    if !shared.was_contributory() {
        return Err(no.into());
    }
    let body = l.body(book);
    let w = W(Vec::new()).raw(&by.id()).raw(&by.sign_words(&body));
    let mut inside = w.raw(&l.id).raw(&l.from).raw(&l.to).u64(l.time);
    inside = inside.text(cut(&l.text, MOST_TEXT));
    let mut data = inside.0;
    let key = lock(shared.as_bytes(), &public, &to.key).ok_or(no)?;
    key.seal_in_place_append_tag(nonce(), Aad::from(book), &mut data)
        .map_err(|_| no)?;
    Ok([&public[..], &data].concat())
}

/// Opened, with the computer that signed it. That this is one of the
/// writer's own has to be looked up ([`Known::has`]).
pub fn open(book: &Id, mine: &StaticSecret, sealed: &[u8]) -> Option<(Letter, Id)> {
    let public: [u8; 32] = sealed.get(..32)?.try_into().ok()?;
    let shared = mine.diffie_hellman(&PublicKey::from(public));
    let me = *PublicKey::from(mine).as_bytes();
    let key = lock(shared.as_bytes(), &public, &me)?;
    let mut data = sealed[32..].to_vec();
    let inside = key
        .open_in_place(nonce(), Aad::from(book), &mut data)
        .ok()?;
    let mut r = R(inside);
    let (device, sig): (Id, Proof) = (r.take()?, r.take()?);
    let mut l = Letter {
        id: r.take()?,
        from: r.take()?,
        to: r.take()?,
        time: r.u64()?,
        text: r.text(MOST_TEXT)?,
    };
    if !r.0.is_empty() || !signed_words(&device, &l.body(book), &sig) {
        return None;
    }
    // (A changed game may write what this one can't show.)
    l.text = plain(&l.text);
    Some((l, device))
}

/// What somebody said to a squad.
#[derive(Clone, PartialEq, Eq)]
pub struct Said {
    pub squad: Hash,
    pub by: Id,
    pub time: u64,
    pub text: String,
}

/// (Never in a log.)
impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Said(..)")
    }
}

impl Said {
    fn body(&self) -> Vec<u8> {
        let w = W(b"subspace-eternal: I said to this squad\0".to_vec());
        let w = w.raw(&self.squad).raw(&self.by).u64(self.time);
        w.text(&self.text).0
    }

    /// Each line has a key of its own, and each of these computers gets that key in a
    /// lock only it can open. So whoever left the squad, or was kicked, can't read the
    /// very next line, and no directory can read any.
    pub fn seal(&self, by: &Key, to: &[&BoxKey]) -> Option<Vec<u8>> {
        let (once, line) = (
            StaticSecret::from(net::player::random().ok()?),
            net::player::random().ok()?,
        );
        let public = *PublicKey::from(&once).as_bytes();
        let mut all = Vec::new();
        for k in to.iter().take(MOST_ONLINE) {
            let shared = once.diffie_hellman(&PublicKey::from(k.key));
            if !shared.was_contributory() {
                continue;
            }
            let mut data = line.to_vec();
            lock(shared.as_bytes(), &public, &k.key)?
                .seal_in_place_append_tag(nonce(), Aad::from(&self.squad), &mut data)
                .ok()?;
            let short: [u8; 8] = k.device[..8].try_into().ok()?;
            all.push((short, <[u8; 48]>::try_from(data).ok()?));
        }
        let w = W(Vec::new())
            .raw(&by.id())
            .raw(&by.sign_words(&self.body()));
        let mut data = w.u64(self.time).text(cut(&self.text, MOST_TEXT)).0;
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &line).ok()?);
        key.seal_in_place_append_tag(nonce(), Aad::from(&self.squad), &mut data)
            .ok()?;
        let w = W(Vec::new()).raw(&public);
        Some(w.list(&all, |w, (d, k)| w.raw(d).raw(k)).bytes(&data).0)
    }

    /// Opened, with the computer that signed it ([`open`]). `None`: it isn't for this
    /// one.
    pub fn open(
        squad: Hash,
        by: Id,
        (me, mine): (&Id, &StaticSecret),
        b: &[u8],
    ) -> Option<(Said, Id)> {
        let mut r = R(b);
        let public: [u8; 32] = r.take()?;
        let all = r.list(|r| Some((r.take::<8>()?, r.take::<48>()?)))?;
        let mut data = r.bytes(MOST_SAID)?;
        let shared = mine.diffie_hellman(&PublicKey::from(public));
        let own = *PublicKey::from(mine).as_bytes();
        let opens = |k: &([u8; 8], [u8; 48])| {
            let mut k = k.1.to_vec();
            let lock = lock(shared.as_bytes(), &public, &own)?;
            let line = lock.open_in_place(nonce(), Aad::from(&squad), &mut k);
            <[u8; 32]>::try_from(&*line.ok()?).ok()
        };
        let line = all.iter().filter(|k| k.0 == me[..8]).find_map(opens)?;
        let key = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &line).ok()?);
        let inside = key
            .open_in_place(nonce(), Aad::from(&squad), &mut data)
            .ok()?;
        let mut r = R(inside);
        let (device, sig): (Id, Proof) = (r.take()?, r.take()?);
        let mut s = Said {
            squad,
            by,
            time: r.u64()?,
            text: r.text(MOST_TEXT)?,
        };
        if !r.0.is_empty() || !signed_words(&device, &s.body(), &sig) {
            return None;
        }
        s.text = plain(&s.text);
        Some((s, device))
    }
}

/// Changes when a pilot's story or his computers' keys do.
pub fn stamp(last: &Hash, keys: &[BoxKey]) -> [u8; 8] {
    let mut all: Vec<&Proof> = keys.iter().map(|k| &k.sig).collect();
    all.sort();
    let w = all.iter().fold(W(last.to_vec()), |w, s| w.raw(*s));
    sha256(&w.0)[..8].try_into().expect("8 of 32")
}

/// A pilot as the book has him, checked by ourselves.
#[derive(Clone, Debug)]
pub struct Known {
    /// All he ever did: also about squads.
    pub story: Story,
    /// As the directory says it ([`stamp`]).
    pub stamp: [u8; 8],
    pub id: Id,
    pub name: String,
    devices: Vec<Id>,
    pub keys: Vec<BoxKey>,
}

impl Known {
    /// `None`: that isn't this pilot's story.
    pub fn check(
        id: &Id,
        shown: String,
        told: &[u8],
        keys: Vec<BoxKey>,
        now: u64,
    ) -> Option<Known> {
        let mut r = R(told);
        let t = Told::read(&mut r).filter(|_| r.0.is_empty())?;
        // (How long a request in it waited already is the directory's word.)
        let (s, took) = t.story(now).ok()?;
        if s.id() != *id || took.why.is_some() {
            return None;
        }
        let f = s.view(now);
        let stamp = stamp(&s.face().last, &keys);
        let keys = (keys.into_iter())
            .filter(|k| f.devices.contains(&k.device) && k.is_real(&s.mark, id))
            .collect();
        Some(Known {
            stamp,
            story: s,
            id: *id,
            name: if shown.is_empty() { f.name } else { shown },
            devices: f.devices,
            keys,
        })
    }

    pub fn has(&self, device: &Id) -> bool {
        self.devices.contains(device)
    }
}

/// Only what the original's font has, on one line.
pub fn plain(t: &str) -> String {
    let t = t
        .chars()
        .map(|c| if (' '..='~').contains(&c) { c } else { ' ' });
    t.take(MOST_TEXT).collect::<String>().trim().into()
}

/// A channel's name as it is compared; `None`: it can't be one.
pub fn channel_name(t: &str) -> Option<String> {
    let t = t.trim().to_ascii_lowercase();
    let good = |c: char| c.is_ascii_graphic() && !",;:".contains(c);
    ((1..=LONGEST_CHANNEL).contains(&t.len()) && t.chars().all(|c| good(c) || c == ' '))
        .then_some(t)
}

/// Somebody was in a zone. Numbered and signed by the zone, so that it is
/// worth the same whoever brings it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    pub number: u64,
    pub pilot: Id,
    pub from: u64,
    pub to: u64,
    sig: Vec<u8>,
}

impl Session {
    pub fn new(
        zone: &Identity,
        number: u64,
        pilot: Id,
        (from, to): (u64, u64),
    ) -> Result<Session, String> {
        let mut s = Session {
            number,
            pilot,
            from,
            to,
            sig: Vec::new(),
        };
        s.sig = zone.sign(&s.words(&zone.fingerprint()))?;
        Ok(s)
    }

    fn words(&self, zone: &Fingerprint) -> Vec<u8> {
        let head = b"subspace-eternal: he was in my zone\0";
        let w = W(head.to_vec()).raw(zone).u64(self.number);
        w.raw(&self.pilot).u64(self.from).u64(self.to).0
    }

    /// The zone with this certificate says so.
    pub fn is_from(&self, cert: &[u8]) -> bool {
        signed_by(cert, &self.words(&fingerprint_of(cert)), &self.sig)
    }

    pub fn write(&self, w: W) -> W {
        (w.u64(self.number).raw(&self.pilot))
            .u64(self.from)
            .u64(self.to)
            .bytes(&self.sig)
    }

    pub fn read(r: &mut R) -> Option<Session> {
        Some(Session {
            number: r.u64()?,
            pilot: r.take()?,
            from: r.u64()?,
            to: r.u64()?,
            sig: r.bytes(80)?,
        })
    }
}

/// One locked copy of a letter.
#[derive(Clone, PartialEq, Eq)]
pub struct Copy {
    pub pilot: Id,
    pub device: Id,
    pub sealed: Vec<u8>,
}

impl std::fmt::Debug for Copy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Copy(..)")
    }
}

/// To the database.
#[derive(Clone, PartialEq, Eq)]
pub enum Up {
    Alive,
    /// First, from a game. The proof is that of `Say::Computers`.
    Me {
        key: BoxKey,
        proof: Proof,
        there: Box<There>,
        /// Zones he was in lately.
        been: Vec<Fingerprint>,
    },
    /// The zone he is in.
    At(Option<Fingerprint>),
    /// Who has this name, or (without one) this id?
    Look {
        name: String,
        id: Id,
    },
    Letter {
        id: LetterId,
        to: Id,
        copies: Vec<Copy>,
    },
    /// Still on the line.
    There(There),
    /// These are kept on this computer now ([`got_words`]).
    Got {
        all: Vec<LetterId>,
        sig: Proof,
    },
    /// Read on this computer, up to this time: his others are told
    /// ([`read_words`]).
    Read {
        with: Id,
        until: u64,
        sig: Proof,
    },
    /// Only their marks ([`crate::far::tag`]): the names stay in the game, and what
    /// is said there is locked with them.
    Channels(Vec<Tag>),
    Speak {
        channel: Tag,
        sealed: Vec<u8>,
    },
    Find(String),
    /// Empty: his own.
    Usage(String),
    /// Tell me where these are, now and when it changes.
    Watch(Vec<Id>),
    /// First, from a zone: its certificate, and its proof.
    Zone {
        cert: Vec<u8>,
        sig: Vec<u8>,
        name: String,
    },
    /// Pilots in the zone: all of them, or who came and went.
    People {
        all: bool,
        here: Vec<Id>,
        gone: Vec<Id>,
    },
    Sessions(Vec<Session>),
    /// What became of these letters, and to whom they were?
    Fates(Vec<(LetterId, Id)>),
    /// Who is in my channels?
    Members,
    /// His computer says that he was in a zone.
    Been(Box<Been>),
    /// Games he has with him ([`crate::results`]); which are lacking there?
    Have(Vec<Id>),
    Game(Box<Played>),
    /// From a zone: records it has, whose, in which arena, how new.
    Offer(Vec<(Id, Id, u64)>),
    Sheet(Box<Signed<Sheet>>),
    /// Who is in this squad now? No name: his own.
    Mates(String),
    /// The stories of these.
    Stories(Vec<Id>),
    /// To a squad, locked for the computers of all that are online
    /// ([`Said::seal`]).
    Squad {
        squad: Hash,
        sealed: Vec<u8>,
    },
}

/// How a letter fared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fate {
    Arrived,
    /// He is away: it waits for him.
    Waits,
    /// He has other computers than it was locked for, or the database
    /// doesn't know it: send it again.
    Again,
    /// Not now (and why, if he can do something about it): the writer's game
    /// keeps it and tries again.
    Later(String),
    /// Never.
    No(String),
}

/// From the database.
#[derive(Clone, PartialEq, Eq)]
pub enum Down {
    Welcome,
    Pilot {
        /// As it was asked for.
        name: String,
        id: Id,
        /// How he is called there.
        shown: String,
        /// His story ([`Told`]).
        told: Vec<u8>,
        keys: Vec<BoxKey>,
    },
    NoPilot(String),
    Letter {
        id: LetterId,
        sealed: Vec<u8>,
    },
    Fate {
        id: LetterId,
        fate: Fate,
    },
    Read {
        with: Id,
        until: u64,
    },
    /// His channels, and how many are in each.
    Channels(Vec<(Tag, u16)>),
    Heard {
        channel: Tag,
        from: String,
        sealed: Vec<u8>,
    },
    /// Who is in each of his channels.
    Members(Vec<(Tag, Vec<String>)>),
    /// Lines for his chat.
    Say(Vec<String>),
    /// Where they are. `None`: not online; empty: in no zone.
    Places(Vec<(Id, Option<String>)>),
    /// Sessions up to this number are kept.
    GotSessions(u64),
    /// To a zone: these pilots keep nobody from their name (test networks).
    Released(Vec<Id>),
    /// Said to a squad (its name) by this pilot.
    Squad {
        squad: Hash,
        name: String,
        by: Id,
        sealed: Vec<u8>,
    },
    /// To [`Up::Mates`]. Whether that is so the game sees in their stories.
    Mates {
        asked: String,
        squad: Hash,
        /// Whoever made it or owned it; and who is online.
        owners: Vec<(Id, [u8; 8])>,
        online: Vec<(Id, [u8; 8])>,
    },
    /// There is no such squad; and why.
    NoSquad {
        asked: String,
        why: String,
    },
    /// To [`Up::Have`].
    Lacks(Vec<Id>),
    /// To [`Up::Offer`]: these.
    Wants(Vec<(Id, Id)>),
    /// His squad, and how many of it are online.
    MySquad(Option<(String, u16)>),
}

impl std::fmt::Debug for Up {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Up(..)")
    }
}

impl std::fmt::Debug for Down {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Down::Fate { fate, .. } => write!(f, "Fate({fate:?})"),
            Down::Say(l) => write!(f, "Say({l:?})"),
            Down::Places(p) => write!(f, "Places({})", p.len()),
            Down::Channels(c) => write!(f, "Channels({})", c.len()),
            _ => write!(f, "Down(..)"),
        }
    }
}

fn ids(w: W, all: &[Id]) -> W {
    w.list(all, |w, i| w.raw(i))
}

/// (Lists are written with a two-byte length.)
fn read_ids(r: &mut R) -> Option<Vec<Id>> {
    r.list(|r| r.take())
}

impl Up {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Up::Alive => W::new(1),
            Up::Me {
                key,
                proof,
                there,
                been,
            } => ids(there.write(key.write(W::new(2)).raw(proof)), been),
            Up::There(t) => t.write(W::new(18)),
            Up::At(z) => W::new(3)
                .u8(u8::from(z.is_some()))
                .raw(&z.unwrap_or_default()),
            Up::Look { name, id } => W::new(4).text(name).raw(id),
            Up::Letter { id, to, copies } => (W::new(5).raw(id).raw(to)).list(copies, |w, c| {
                w.raw(&c.pilot).raw(&c.device).bytes(&c.sealed)
            }),
            Up::Got { all, sig } => W::new(6).list(all, |w, i| w.raw(i)).raw(sig),
            Up::Read { with, until, sig } => W::new(7).raw(with).u64(*until).raw(sig),
            Up::Channels(all) => W::new(8).list(all, |w, c| w.raw(c)),
            Up::Speak { channel, sealed } => W::new(9).raw(channel).bytes(sealed),
            Up::Find(n) => W::new(10).text(n),
            Up::Usage(n) => W::new(11).text(n),
            Up::Watch(all) => ids(W::new(12), all),
            Up::Zone { cert, sig, name } => {
                W::new(13).bytes(cert).bytes(sig).text(cut(name, MOST_ZONE))
            }
            Up::People { all, here, gone } => ids(ids(W::new(14).u8(u8::from(*all)), here), gone),
            Up::Sessions(all) => W::new(15).list(all, |w, s| s.write(w)),
            Up::Members => W::new(17),
            Up::Been(b) => b.write(W::new(20)),
            Up::Have(all) => W::new(21).list(all, |w, k| w.raw(k)),
            Up::Game(g) => g.write(W::new(22)),
            Up::Offer(all) => W::new(23).list(all, |w, (p, a, t)| w.raw(p).raw(a).u64(*t)),
            Up::Sheet(s) => s.write(W::new(24)),
            Up::Squad { squad, sealed } => W::new(19).raw(squad).bytes(sealed),
            Up::Mates(n) => W::new(25).text(n),
            Up::Stories(all) => ids(W::new(26), all),
            Up::Fates(all) => W::new(16).list(all, |w, (l, to)| w.raw(l).raw(to)),
        }
        .0
    }

    pub fn decode(b: &[u8]) -> Option<Up> {
        let mut r = R(b);
        let u = match r.u8()? {
            1 => Up::Alive,
            2 => Up::Me {
                key: BoxKey::read(&mut r)?,
                proof: r.take()?,
                there: There::read(&mut r)?.into(),
                been: read_ids(&mut r)?,
            },
            3 => {
                let has = r.flag()?;
                let z = r.take()?;
                Up::At(has.then_some(z))
            }
            4 => Up::Look {
                name: r.text(64)?,
                id: r.take()?,
            },
            5 => Up::Letter {
                id: r.take()?,
                to: r.take()?,
                copies: (r.list(|r| {
                    Some(Copy {
                        pilot: r.take()?,
                        device: r.take()?,
                        sealed: r.bytes(MOST_SEALED)?,
                    })
                }))
                .filter(|c| c.len() <= MOST_PARTS)?,
            },
            6 => Up::Got {
                all: r.list(|r| r.take())?,
                sig: r.take()?,
            },
            7 => Up::Read {
                with: r.take()?,
                until: r.u64()?,
                sig: r.take()?,
            },
            8 => Up::Channels((r.list(|r| r.take())).filter(|c| c.len() <= MOST_CHANNELS)?),
            9 => Up::Speak {
                channel: r.take()?,
                sealed: r.bytes(MOST_SAID)?,
            },
            10 => Up::Find(r.text(64)?),
            11 => Up::Usage(r.text(64)?),
            12 => Up::Watch(read_ids(&mut r).filter(|w| w.len() <= MOST_WATCHED)?),
            13 => Up::Zone {
                cert: r.bytes(2048)?,
                sig: r.bytes(256)?,
                name: net::directory::plain(&r.text(MOST_ZONE)?, MOST_ZONE),
            },
            14 => Up::People {
                all: r.flag()?,
                here: read_ids(&mut r)?,
                gone: read_ids(&mut r)?,
            },
            15 => Up::Sessions(r.list(Session::read)?),
            16 => Up::Fates(
                r.list(|r| Some((r.take()?, r.take()?)))
                    .filter(|a| a.len() <= MOST_ASKED)?,
            ),
            17 => Up::Members,
            18 => Up::There(There::read(&mut r)?),
            20 => Up::Been(Been::read(&mut r)?.into()),
            21 => Up::Have(r.list(|r| r.take()).filter(|a| a.len() <= MOST_OFFERED)?),
            22 => Up::Game(Played::read(&mut r)?.into()),
            23 => Up::Offer(
                r.list(|r| Some((r.take()?, r.take()?, r.u64()?)))
                    .filter(|a| a.len() <= MOST_OFFERED)?,
            ),
            24 => Up::Sheet(Box::new(Signed::read(&mut r)?)),
            19 => Up::Squad {
                squad: r.take()?,
                sealed: r.bytes(MOST_SQUAD)?,
            },
            25 => Up::Mates(r.text(64)?),
            26 => Up::Stories(read_ids(&mut r).filter(|a| a.len() <= 2 * MOST_MATES)?),
            _ => return None,
        };
        r.0.is_empty().then_some(u)
    }
}

impl Down {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Down::Welcome => W::new(1),
            Down::Pilot {
                name,
                id,
                shown,
                told,
                keys,
            } => (W::new(2).text(name).raw(id))
                .text(shown)
                .bytes(told)
                .list(keys, |w, k| k.write(w)),
            Down::NoPilot(n) => W::new(3).text(n),
            Down::Letter { id, sealed } => W::new(4).raw(id).bytes(sealed),
            Down::Fate { id, fate } => {
                let w = W::new(5).raw(id);
                match fate {
                    Fate::Arrived => w.u8(0),
                    Fate::Waits => w.u8(1),
                    Fate::Again => w.u8(2),
                    Fate::No(why) => w.u8(3).text(cut(why, MOST_TEXT)),
                    Fate::Later(why) => w.u8(4).text(cut(why, MOST_TEXT)),
                }
            }
            Down::Read { with, until } => W::new(6).raw(with).u64(*until),
            Down::Channels(all) => W::new(7).list(all, |w, (c, n)| w.raw(c).u16(*n)),
            Down::Heard {
                channel,
                from,
                sealed,
            } => W::new(8).raw(channel).text(from).bytes(sealed),
            Down::Members(all) => {
                let names = |w: W, all: &[String]| w.list(all, |w, n| w.text(n));
                W::new(17).list(all, |w, (c, n)| names(w.raw(c), n))
            }
            Down::Say(all) => W::new(9).list(all, |w, l| w.text(cut(l, MOST_TEXT))),
            Down::Places(all) => W::new(10).list(all, |w, (i, p)| {
                (w.raw(i).u8(u8::from(p.is_some()))).text(p.as_deref().unwrap_or_default())
            }),
            Down::GotSessions(n) => W::new(11).u64(*n),
            Down::Released(all) => W::new(20).list(all, |w, k| w.raw(k)),
            Down::Squad {
                squad,
                name,
                by,
                sealed,
            } => (W::new(12).raw(squad).text(name)).raw(by).bytes(sealed),
            Down::Mates {
                asked,
                squad,
                owners,
                online,
            } => {
                let all = |w: W, all: &[(Id, [u8; 8])]| w.list(all, |w, (i, s)| w.raw(i).raw(s));
                all(all(W::new(18).text(asked).raw(squad), owners), online)
            }
            Down::NoSquad { asked, why } => W::new(19).text(asked).text(why),
            Down::Lacks(all) => W::new(15).list(all, |w, k| w.raw(k)),
            Down::Wants(all) => W::new(16).list(all, |w, (p, a)| w.raw(p).raw(a)),
            Down::MySquad(None) => W::new(13),
            Down::MySquad(Some((name, n))) => W::new(14).text(name).u16(*n),
        }
        .0
    }

    pub fn decode(b: &[u8]) -> Option<Down> {
        let mut r = R(b);
        let d = match r.u8()? {
            1 => Down::Welcome,
            2 => Down::Pilot {
                name: r.text(64)?,
                id: r.take()?,
                shown: net::directory::plain(&r.text(64)?, 64),
                told: r.bytes(usize::from(u16::MAX))?,
                keys: r.list(BoxKey::read)?,
            },
            3 => Down::NoPilot(r.text(64)?),
            4 => Down::Letter {
                id: r.take()?,
                sealed: r.bytes(MOST_SEALED)?,
            },
            5 => Down::Fate {
                id: r.take()?,
                fate: match r.u8()? {
                    0 => Fate::Arrived,
                    1 => Fate::Waits,
                    2 => Fate::Again,
                    3 => Fate::No(plain(&r.text(MOST_TEXT)?)),
                    4 => Fate::Later(plain(&r.text(MOST_TEXT)?)),
                    _ => return None,
                },
            },
            6 => Down::Read {
                with: r.take()?,
                until: r.u64()?,
            },
            7 => Down::Channels(r.list(|r| Some((r.take()?, r.u16()?)))?),
            8 => Down::Heard {
                channel: r.take()?,
                from: plain(&r.text(64)?),
                sealed: r.bytes(MOST_SAID)?,
            },
            17 => Down::Members(r.list(|r| {
                let names = |r: &mut R| r.list(|r| Some(plain(&r.text(64)?)));
                Some((r.take()?, names(r)?))
            })?),
            9 => Down::Say(r.list(|r| Some(plain(&r.text(MOST_TEXT)?)))?),
            10 => Down::Places(r.list(|r| {
                let (i, on) = (r.take()?, r.flag()?);
                let p = net::directory::plain(&r.text(MOST_ZONE)?, MOST_ZONE);
                Some((i, on.then_some(p)))
            })?),
            11 => Down::GotSessions(r.u64()?),
            20 => Down::Released(r.list(|r| r.take())?),
            12 => Down::Squad {
                squad: r.take()?,
                name: plain(&r.text(64)?),
                by: r.take()?,
                sealed: r.bytes(MOST_SQUAD)?,
            },
            18 => Down::Mates {
                asked: r.text(64)?,
                squad: r.take()?,
                owners: r.list(|r| Some((r.take()?, r.take()?)))?,
                online: r.list(|r| Some((r.take()?, r.take()?)))?,
            },
            19 => Down::NoSquad {
                asked: r.text(64)?,
                why: plain(&r.text(MOST_TEXT)?),
            },
            15 => Down::Lacks(r.list(|r| r.take())?),
            16 => Down::Wants(r.list(|r| Some((r.take()?, r.take()?)))?),
            13 => Down::MySquad(None),
            14 => Down::MySquad(Some((plain(&r.text(64)?), r.u16()?))),
            _ => return None,
        };
        r.0.is_empty().then_some(d)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(n: u8) -> Key {
        Key::from_seed(&[n; 32])
    }

    #[test]
    fn only_its_reader_opens_a_letter() {
        let (book, dave, ann) = ([9; 32], key(1), key(2));
        let (his, other) = (StaticSecret::from([5; 32]), StaticSecret::from([6; 32]));
        let to = BoxKey::new(&book, &dave.id(), &dave, (&his, 1));
        assert!(to.is_real(&book, &dave.id()) && !to.is_real(&[8; 32], &dave.id()));
        let l = Letter {
            id: [3; 16],
            from: ann.id(),
            to: dave.id(),
            time: 1000,
            text: "up for a duel?".into(),
        };
        let s = seal(&book, &l, &ann, &to).unwrap();
        assert!(!s.windows(4).any(|w| w == b"duel"));
        assert_eq!(open(&book, &his, &s), Some((l.clone(), ann.id())));
        assert_eq!(open(&book, &other, &s), None);
        assert_eq!(open(&[8; 32], &his, &s), None, "of another book");
        for i in 0..s.len() {
            let mut bad = s.clone();
            bad[i] ^= 1;
            assert_eq!(open(&book, &his, &bad), None, "{i}");
        }
        assert_ne!(seal(&book, &l, &ann, &to).unwrap(), s, "each its own lock");
        let long = Letter {
            text: "x".repeat(MOST_TEXT),
            ..l
        };
        assert!(seal(&book, &long, &ann, &to).unwrap().len() <= MOST_SEALED);
    }

    #[test]
    fn a_squads_line_opens_only_where_it_is_meant_to() {
        let (book, ann) = ([9; 32], key(2));
        let mine: Vec<StaticSecret> = (3..7u8).map(|n| StaticSecret::from([n; 32])).collect();
        let keys: Vec<BoxKey> = (mine.iter().zip(10..))
            .map(|(s, n)| BoxKey::new(&book, &[1; 32], &key(n), (s, 1)))
            .collect();
        let s = Said {
            squad: [5; 32],
            by: ann.id(),
            time: 7,
            text: "they are coming".into(),
        };
        // The last one isn't in the squad any more.
        let all: Vec<&BoxKey> = keys[..3].iter().collect();
        let b = s.seal(&ann, &all).unwrap();
        assert!(!b.windows(4).any(|w| w == b"they"));
        let open =
            |i: usize, b: &[u8]| Said::open([5; 32], ann.id(), (&keys[i].device, &mine[i]), b);
        assert!((0..3).all(|i| open(i, &b) == Some((s.clone(), ann.id()))));
        assert_eq!(open(3, &b), None);
        // (Nor if he says he were another.)
        assert_eq!(
            Said::open([5; 32], ann.id(), (&keys[0].device, &mine[3]), &b),
            None
        );
        let other = Said::open([6; 32], ann.id(), (&keys[0].device, &mine[0]), &b);
        assert_eq!(other, None, "to another squad");
        let who = Said::open([5; 32], [8; 32], (&keys[0].device, &mine[0]), &b);
        assert_eq!(who, None, "by somebody else");
        for i in 0..b.len() {
            let mut bad = b.clone();
            bad[i] ^= 1;
            assert!(
                (0..3).any(|k| open(k, &bad) != Some((s.clone(), ann.id()))),
                "{i}"
            );
        }
        let long = Said {
            text: "x".repeat(MOST_TEXT),
            ..s
        };
        let many = vec![&keys[0]; MOST_ONLINE];
        let b = long.seal(&ann, &many).unwrap();
        assert!(
            b.len() <= MOST_SQUAD && open(0, &b).is_some(),
            "{}",
            b.len()
        );
    }

    #[test]
    fn messages_survive_the_way_and_junk_does_not() {
        let k = BoxKey {
            device: [1; 32],
            key: [2; 32],
            made: 1,
            sig: [3; 64],
        };
        let ups = [
            Up::Alive,
            Up::Me {
                key: k.clone(),
                proof: [4; 64],
                there: There::new(&[1; 32], &[2; 32], &key(3), 4).into(),
                been: vec![[1; 32]],
            },
            Up::There(There::new(&[1; 32], &[2; 32], &key(3), 4)),
            Up::At(None),
            Up::At(Some([7; 32])),
            Up::Look {
                name: "Dave".into(),
                id: [0; 32],
            },
            Up::Letter {
                id: [1; 16],
                to: [2; 32],
                copies: vec![Copy {
                    pilot: [2; 32],
                    device: [3; 32],
                    sealed: vec![9; 300],
                }],
            },
            Up::Got {
                all: vec![[1; 16], [2; 16]],
                sig: [1; 64],
            },
            Up::Read {
                with: [1; 32],
                until: 5,
                sig: [1; 64],
            },
            Up::Channels(vec![[1; 8]]),
            Up::Speak {
                channel: [1; 8],
                sealed: vec![1; 90],
            },
            Up::Mates("The Aces".into()),
            Up::Stories(vec![[1; 32], [2; 32]]),
            Up::Find("da".into()),
            Up::Usage(String::new()),
            Up::Watch(vec![[1; 32]]),
            Up::Zone {
                cert: vec![1; 400],
                sig: vec![2; 70],
                name: "Night".into(),
            },
            Up::People {
                all: true,
                here: vec![[1; 32]],
                gone: vec![],
            },
            Up::Members,
            Up::Squad {
                squad: [1; 32],
                sealed: vec![1; 900],
            },
            Up::Fates(vec![([1; 16], [2; 32])]),
            Up::Sessions(vec![Session::new(
                &Identity::make().unwrap(),
                1,
                [2; 32],
                (3, 4),
            )
            .unwrap()]),
        ];
        for u in ups {
            let b = u.encode();
            assert_eq!(Up::decode(&b), Some(u));
            assert_eq!(Up::decode(&b[..b.len() - 1]).filter(|_| b.len() > 1), None);
        }
        let downs = [
            Down::Welcome,
            Down::Pilot {
                name: "Dave".into(),
                id: [1; 32],
                shown: "Dave".into(),
                told: vec![1, 2],
                keys: vec![k],
            },
            Down::NoPilot("x".into()),
            Down::Letter {
                id: [1; 16],
                sealed: vec![1; 100],
            },
            Down::Fate {
                id: [1; 16],
                fate: Fate::No("why".into()),
            },
            Down::Read {
                with: [1; 32],
                until: 7,
            },
            Down::Channels(vec![([1; 8], 3)]),
            Down::Heard {
                channel: [1; 8],
                from: "Dave".into(),
                sealed: vec![1; 90],
            },
            Down::Members(vec![([1; 8], vec!["Dave".into(), "Ann".into()])]),
            Down::Mates {
                asked: "aces".into(),
                squad: [1; 32],
                owners: vec![([1; 32], [2; 8])],
                online: vec![([3; 32], [4; 8])],
            },
            Down::NoSquad {
                asked: "aces".into(),
                why: "none".into(),
            },
            Down::Say(vec!["one".into()]),
            Down::Places(vec![([1; 32], None), ([2; 32], Some("Night".into()))]),
            Down::GotSessions(4),
            Down::Released(vec![[4; 32]]),
            Down::Squad {
                squad: [1; 32],
                name: "The Aces".into(),
                by: [2; 32],
                sealed: vec![1; 900],
            },
            Down::MySquad(None),
            Down::MySquad(Some(("The Aces".into(), 2))),
        ];
        for d in downs {
            assert_eq!(Down::decode(&d.encode()), Some(d));
        }
    }

    #[test]
    fn channel_names() {
        assert_eq!(channel_name(" Mates "), Some("mates".into()));
        for bad in ["", "a,b", "a;b", "a:b", "x\u{e9}", &"x".repeat(24)] {
            assert_eq!(channel_name(bad), None, "{bad}");
        }
    }
}
