//! What games and zones say to a database of pilots, and what it answers.
//! Over a connection of its own to the directory's port.

use crate::book::{Entry, Hash, Signed};
use net::msg::{R, W};
use net::player::{signed_words, Id, Key, Proof};

/// Unlike the first byte of any other message there.
const OURS: u8 = 0xa7;
/// Raised when these messages change so that old ones can't be read.
pub const SPEAKS: u16 = 4;
/// Longest label of a computer.
pub const MAX_LABEL: usize = 24;
pub const MAX_EMAIL: usize = 120;
const MAX_NAME: usize = 64;
const MAX_WHY: usize = 300;
/// Longest name of a file a spare fetches.
const MAX_FILE: usize = 80;
/// Longest part of the password's messages, or of what is locked.
const MAX_PART: usize = 1024;
/// Entries of one message weigh this much at most.
pub const PAGE: usize = 40_000;

/// What the database keeps to know a password by, and the master key it
/// opens.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret {
    pub upload: Vec<u8>,
    pub locked: Vec<u8>,
    /// A pilot code is in the password: anybody may have this.
    pub coded: bool,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secret(..)")
    }
}

/// A pilot's email address, scrambled on his own computer
/// ([`crate::lock::mark`]): the database never sees it before it has to send
/// a code there.
pub type Mark = [u8; 32];

#[derive(Clone, PartialEq, Eq)]
pub enum Say {
    /// Whose book is here?
    Which,
    /// The book from this entry on.
    Entries(u32),
    /// All entries of one pilot, but for so many we have.
    Own(Id, u32),
    /// Is this name free?
    Free(String),
    /// Which pilot has this name?
    Who(String),
    /// First step of setting a password.
    Set {
        name: String,
        request: Vec<u8>,
    },
    Register {
        signed: Signed,
        secret: Secret,
        work: u64,
        mark: Option<Mark>,
        label: String,
    },
    /// First step of proving a password.
    Login {
        name: String,
        request: Vec<u8>,
    },
    LoginEnd(Vec<u8>),
    /// Anything else in the pilot's hand. `mark`: for `Recovery`.
    Do {
        signed: Signed,
        secret: Option<Secret>,
        mark: Option<Mark>,
        label: String,
    },
    /// Send a code to this address, if it is this pilot's.
    Mail {
        name: String,
        email: String,
    },
    /// The code that came, and the request it is for.
    Code {
        code: String,
        signed: Signed,
        secret: Secret,
        label: String,
    },
    /// I am this computer: tell me of my pilot's computers.
    Computers {
        device: Id,
        proof: Proof,
    },
    /// On a standing line ([`crate::talk::Up`]).
    Line(Vec<u8>),
    /// [`Say::Which`], asked by another database.
    Look,
    /// The keeper to a backup that has more than he: "go on with it". (His
    /// folder is an old one.)
    GoOn {
        key: Id,
        proof: Proof,
    },
    /// To somebody who thinks he keeps the book: who does. It proves itself.
    Follow(Vec<Entry>),
    /// "May I be a spare?" With where I am, and my proof.
    Offer {
        key: Id,
        proof: Proof,
        /// Empty: where it connects from, with that port.
        address: String,
        port: u16,
        /// Where it found the keeper.
        you: String,
        name: String,
    },
    /// A spare: which files changed since then? (`run`, `since`: as we told
    /// last.)
    Changed {
        key: Id,
        proof: Proof,
        run: u64,
        since: u64,
    },
    /// This file, from there on.
    File {
        name: String,
        from: u32,
    },
    /// A keeper from before: what was written while two kept the book.
    Again {
        key: Id,
        proof: Proof,
        signed: Signed,
        /// The pilot's own file here.
        private: Vec<u8>,
    },
}

/// A computer of a pilot, for himself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Computer {
    pub key: Id,
    pub label: String,
    /// When it was here last, in seconds since 1970.
    pub seen: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Tell {
    /// This one, with the proof that its keeper is at this connection.
    /// `mail`: it can send recovery codes.
    Book {
        id: Id,
        /// Whoever proves it: the keeper, or (`spare`) one who only waits.
        key: Id,
        proof: Proof,
        mail: bool,
        spare: bool,
        /// Who keeps the book: [`crate::book::Keepers`].
        keepers: Vec<Entry>,
        /// How long the book is there, and the hash of its last entry.
        count: u32,
        head: Hash,
    },
    /// This directory's zones use the book of another.
    Elsewhere(String),
    /// `more`: ask again at once.
    Entries {
        all: Vec<Entry>,
        more: bool,
    },
    /// `more`: ask again.
    Own {
        all: Vec<Entry>,
        more: bool,
    },
    Is(Id),
    Free,
    Set(Vec<u8>),
    Login(Vec<u8>),
    /// The password is right.
    In {
        pilot: Id,
        locked: Vec<u8>,
        last: Hash,
    },
    Done(Entry),
    Sent,
    Computers(Vec<Computer>),
    /// On a standing line ([`crate::talk::Down`]).
    Line(Vec<u8>),
    /// `names`: files to fetch. `yours`: the keeper hands the book over.
    /// `zones`: those that report to it.
    Changed {
        run: u64,
        since: u64,
        names: Vec<String>,
        more: bool,
        yours: bool,
        zones: Vec<Id>,
    },
    File {
        data: Vec<u8>,
        last: bool,
        /// Nothing left out: for an accepted backup.
        full: bool,
    },
    No(String),
    /// Not now, not later: it doesn't fit.
    Never(String),
}

/// (Nothing of what is inside is ever printed.)
impl std::fmt::Debug for Say {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Say(..)")
    }
}

impl std::fmt::Debug for Tell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Tell::No(why) => write!(f, "No({why})"),
            _ => write!(f, "Tell(..)"),
        }
    }
}

fn here(connection: &[u8; 32]) -> Vec<u8> {
    let head = b"subspace-eternal: I keep this book, at this connection\0";
    [&head[..], connection].concat()
}

/// The database's proof for [`Tell::Book`].
pub fn prove_book(key: &Key, connection: &[u8; 32]) -> Proof {
    key.sign_words(&here(connection))
}

/// The proof of a spare, or of one who wants to be: to this connection only.
pub fn prove_spare(key: &Key, connection: &[u8; 32]) -> Proof {
    key.sign_words(&spare_words(connection))
}

pub fn proven_spare(key: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
    signed_words(key, &spare_words(connection), proof)
}

fn spare_words(connection: &[u8; 32]) -> Vec<u8> {
    let head = b"subspace-eternal: I am a spare of this book\0";
    [&head[..], connection].concat()
}

pub fn proven_book(id: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
    signed_words(id, &here(connection), proof)
}

fn mine(connection: &[u8; 32]) -> Vec<u8> {
    let head = b"subspace-eternal: my computer asks the database\0";
    [&head[..], connection].concat()
}

/// A computer's proof for [`Say::Computers`].
pub fn prove_computer(key: &Key, connection: &[u8; 32]) -> Proof {
    key.sign_words(&mine(connection))
}

pub fn proven_computer(id: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
    signed_words(id, &mine(connection), proof)
}

/// Is this for a database? (Any version of these messages.)
pub fn is_ours(m: &[u8]) -> bool {
    m.first() == Some(&OURS)
}

/// The version of it.
pub fn speaks(m: &[u8]) -> Option<u16> {
    let mut r = R(m);
    r.u8().filter(|b| *b == OURS)?;
    r.u16()
}

fn secret(w: W, s: &Secret) -> W {
    (w.bytes(&s.upload).bytes(&s.locked)).u8(u8::from(s.coded))
}

fn read_secret(r: &mut R) -> Option<Secret> {
    Some(Secret {
        upload: r.bytes(MAX_PART)?,
        locked: r.bytes(MAX_PART)?,
        coded: r.flag()?,
    })
}

fn read_mark(r: &mut R) -> Option<Option<Mark>> {
    let has = r.flag()?;
    let m = r.take()?;
    Some(has.then_some(m))
}

fn head(kind: u8) -> W {
    W::new(OURS).u16(SPEAKS).u8(kind)
}

fn start(m: &[u8]) -> Option<(u8, R<'_>)> {
    if speaks(m)? != SPEAKS {
        return None;
    }
    let mut r = R(&m[3..]);
    Some((r.u8()?, r))
}

impl Say {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Say::Which => head(1),
            Say::Entries(n) => head(2).u32(*n),
            Say::Own(id, n) => head(3).raw(id).u32(*n),
            Say::Free(n) => head(4).text(n),
            Say::Set { name, request } => head(5).text(name).bytes(request),
            Say::Register {
                signed,
                secret: s,
                work,
                mark: m,
                label,
            } => secret(signed.write(head(6)), s)
                .u64(*work)
                .u8(u8::from(m.is_some()))
                .raw(&m.unwrap_or_default())
                .text(label),
            Say::Login { name, request } => head(7).text(name).bytes(request),
            Say::LoginEnd(b) => head(8).bytes(b),
            Say::Do {
                signed,
                secret: s,
                mark: m,
                label,
            } => {
                let w = signed.write(head(9)).u8(u8::from(s.is_some()));
                let w = match s {
                    Some(s) => secret(w, s),
                    None => w,
                };
                w.u8(u8::from(m.is_some()))
                    .raw(&m.unwrap_or_default())
                    .text(label)
            }
            Say::Mail { name, email } => head(10).text(name).text(email),
            Say::Code {
                code,
                signed,
                secret: s,
                label,
            } => secret(signed.write(head(11).text(code)), s).text(label),
            Say::Computers { device, proof } => head(12).raw(device).raw(proof),
            Say::Who(n) => head(13).text(n),
            Say::Line(b) => head(14).raw(b),
            Say::Look => head(19),
            Say::GoOn { key, proof } => head(20).raw(key).raw(proof),
            Say::Follow(k) => head(21).list(k, |w, e| e.write(w)),
            Say::Offer {
                key,
                proof,
                address,
                port,
                you,
                name,
            } => (head(15).raw(key).raw(proof).text(address).u16(*port))
                .text(you)
                .text(name),
            Say::Changed {
                key,
                proof,
                run,
                since,
            } => head(16).raw(key).raw(proof).u64(*run).u64(*since),
            Say::File { name, from } => head(17).text(name).u32(*from),
            Say::Again {
                key,
                proof,
                signed,
                private,
            } => (signed.write(head(18).raw(key).raw(proof))).bytes(private),
        }
        .0
    }

    pub fn decode(m: &[u8]) -> Option<Say> {
        let (kind, mut r) = start(m)?;
        let r = &mut r;
        let s = match kind {
            1 => Say::Which,
            2 => Say::Entries(r.u32()?),
            3 => Say::Own(r.take()?, r.u32()?),
            4 => Say::Free(r.text(MAX_NAME)?),
            5 => Say::Set {
                name: r.text(MAX_NAME)?,
                request: r.bytes(MAX_PART)?,
            },
            6 => Say::Register {
                signed: Signed::read(r)?,
                secret: read_secret(r)?,
                work: r.u64()?,
                mark: read_mark(r)?,
                label: r.text(MAX_LABEL)?,
            },
            7 => Say::Login {
                name: r.text(MAX_NAME)?,
                request: r.bytes(MAX_PART)?,
            },
            8 => Say::LoginEnd(r.bytes(MAX_PART)?),
            9 => Say::Do {
                signed: Signed::read(r)?,
                secret: match r.flag()? {
                    true => Some(read_secret(r)?),
                    false => None,
                },
                mark: read_mark(r)?,
                label: r.text(MAX_LABEL)?,
            },
            10 => Say::Mail {
                name: r.text(MAX_NAME)?,
                email: r.text(MAX_EMAIL)?,
            },
            11 => Say::Code {
                code: r.text(16)?,
                signed: Signed::read(r)?,
                secret: read_secret(r)?,
                label: r.text(MAX_LABEL)?,
            },
            12 => Say::Computers {
                device: r.take()?,
                proof: r.take()?,
            },
            13 => Say::Who(r.text(MAX_NAME)?),
            14 => Say::Line(std::mem::take(&mut r.0).to_vec()),
            19 => Say::Look,
            20 => Say::GoOn {
                key: r.take()?,
                proof: r.take()?,
            },
            21 => Say::Follow(r.list(Entry::read)?),
            15 => Say::Offer {
                key: r.take()?,
                proof: r.take()?,
                address: r.text(net::directory::MAX_ADDRESS)?,
                port: r.u16()?,
                you: r.text(net::directory::MAX_ADDRESS)?,
                name: net::directory::plain(&r.text(MAX_NAME)?, MAX_NAME),
            },
            16 => Say::Changed {
                key: r.take()?,
                proof: r.take()?,
                run: r.u64()?,
                since: r.u64()?,
            },
            17 => Say::File {
                name: r.text(MAX_FILE)?,
                from: r.u32()?,
            },
            18 => Say::Again {
                key: r.take()?,
                proof: r.take()?,
                signed: Signed::read(r)?,
                private: r.bytes(PAGE)?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(s)
    }
}

impl Tell {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Tell::Book {
                id,
                key,
                proof,
                mail,
                spare,
                keepers,
                count,
                head: h,
            } => (head(1).raw(id).raw(key).raw(proof))
                .u8(u8::from(*mail))
                .u8(u8::from(*spare))
                .list(keepers, |w, e| e.write(w))
                .u32(*count)
                .raw(h),
            Tell::Elsewhere(address) => head(2).text(address),
            Tell::Entries { all, more } => {
                (head(3).list(all, |w, e| e.write(w))).u8(u8::from(*more))
            }
            Tell::Own { all, more } => (head(4).list(all, |w, e| e.write(w))).u8(u8::from(*more)),
            Tell::Free => head(5),
            Tell::Set(b) => head(6).bytes(b),
            Tell::Login(b) => head(7).bytes(b),
            Tell::In {
                pilot,
                locked,
                last,
            } => head(8).raw(pilot).bytes(locked).raw(last),
            Tell::Done(e) => e.write(head(9)),
            Tell::Sent => head(10),
            Tell::Computers(all) => {
                head(11).list(all, |w, c| w.raw(&c.key).text(&c.label).u64(c.seen))
            }
            Tell::Is(id) => head(13).raw(id),
            Tell::Line(b) => head(14).raw(b),
            Tell::Changed {
                run,
                since,
                names,
                more,
                yours,
                zones,
            } => (head(15).u64(*run).u64(*since))
                .list(names, |w, n| w.text(n))
                .u8(u8::from(*more))
                .u8(u8::from(*yours))
                .list(zones, |w, z| w.raw(z)),
            Tell::File { data, last, full } => {
                (head(16).bytes(data).u8(u8::from(*last))).u8(u8::from(*full))
            }
            Tell::No(why) => head(12).text(net::msg::cut(why, MAX_WHY)),
            Tell::Never(why) => head(17).text(net::msg::cut(why, MAX_WHY)),
        }
        .0
    }

    pub fn decode(m: &[u8]) -> Option<Tell> {
        let (kind, mut r) = start(m)?;
        let r = &mut r;
        let t = match kind {
            1 => Tell::Book {
                id: r.take()?,
                key: r.take()?,
                proof: r.take()?,
                mail: r.flag()?,
                spare: r.flag()?,
                keepers: r.list(Entry::read)?,
                count: r.u32()?,
                head: r.take()?,
            },
            2 => Tell::Elsewhere(r.text(net::directory::MAX_ADDRESS)?),
            3 => Tell::Entries {
                all: r.list(Entry::read)?,
                more: r.flag()?,
            },
            4 => Tell::Own {
                all: r.list(Entry::read)?,
                more: r.flag()?,
            },
            5 => Tell::Free,
            6 => Tell::Set(r.bytes(MAX_PART)?),
            7 => Tell::Login(r.bytes(MAX_PART)?),
            8 => Tell::In {
                pilot: r.take()?,
                locked: r.bytes(MAX_PART)?,
                last: r.take()?,
            },
            9 => Tell::Done(Entry::read(r)?),
            10 => Tell::Sent,
            11 => Tell::Computers(r.list(|r| {
                Some(Computer {
                    key: r.take()?,
                    label: net::directory::plain(&r.text(MAX_LABEL)?, MAX_LABEL),
                    seen: r.u64()?,
                })
            })?),
            12 => Tell::No(net::directory::plain(&r.text(MAX_WHY)?, MAX_WHY)),
            13 => Tell::Is(r.take()?),
            14 => Tell::Line(std::mem::take(&mut r.0).to_vec()),
            15 => Tell::Changed {
                run: r.u64()?,
                since: r.u64()?,
                names: r.list(|r| r.text(MAX_FILE))?,
                more: r.flag()?,
                yours: r.flag()?,
                zones: r.list(|r| r.take())?,
            },
            17 => Tell::Never(net::directory::plain(&r.text(MAX_WHY)?, MAX_WHY)),
            16 => Tell::File {
                data: r.bytes(PAGE)?,
                last: r.flag()?,
                full: r.flag()?,
            },
            _ => return None,
        };
        r.0.is_empty().then_some(t)
    }
}
