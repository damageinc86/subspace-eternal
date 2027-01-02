//! What games, zones and directories say to a directory about pilots, on a
//! connection of its own. The first byte tells these messages from those of
//! the list of zones ([`net::directory`]).

use crate::people::Sealed;
use crate::story::Step;
use net::cert::Fingerprint;
use net::msg::{cut, R, W};
use net::player::{signed_words, Id, Key, Proof};

/// (Those of the list of zones begin with other bytes.)
const OURS: u8 = 0xa7;
/// Raised with every change: only the same build understands it.
pub const SPEAKS: u16 = 15;
/// Bytes of a story, or of anything longer, in one message.
pub const PAGE: usize = 48 * 1024;
const MAX_NAME: usize = 64;
const MAX_PART: usize = 1024;
pub const MAX_LABEL: usize = 24;
pub const MAX_EMAIL: usize = 120;
pub const MAX_WHY: usize = 300;
/// Steps signed at one time.
const MOST_AT_ONCE: usize = 4;
/// Groups of directories one of them knows.
pub const MOST_MARKS: usize = 64;
/// Other directories one of them tells of.
pub const MOST_KNOWN: usize = 8;

/// What a password is proven with, and the master key it opens.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Secret {
    /// As the directory keeps it ([`crate::login::keep`]).
    pub upload: Vec<u8>,
    pub locked: Vec<u8>,
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Secret(..)")
    }
}

/// A pilot's email address, scrambled on his own computer
/// ([`crate::lock::mark`]): the directory never sees it before it has to
/// send a code there.
pub type Mark = [u8; 32];

/// One directory about itself, to another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub key: Id,
    /// To this connection only.
    pub proof: Proof,
    /// Of this start: who meets himself knows it.
    pub run: u64,
    /// Where it is reached. Empty: where it connects from, with that port.
    pub address: String,
    pub port: u16,
    pub name: String,
    /// Its clock.
    pub time: u64,
    /// The group its new pilots are of.
    pub mark: Id,
    /// What passwords of each group are proven with, in the hand of whoever
    /// began it if he is there (else 64 zeros).
    pub lodges: Vec<(Id, Vec<u8>, Proof)>,
    /// Other directories it reached lately.
    pub known: Vec<String>,
    /// Its owner pointed it to the one it talks to.
    pub chosen: bool,
    /// The network it belongs to ([`crate::network`]); none yet: it takes ours.
    pub network: Option<Vec<u8>>,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Say {
    /// Who are you?
    Which,
    /// This pilot's story, from that byte on.
    Story(Id, u32),
    /// Is this name free?
    Free(String),
    /// Which pilots have this name? ("Dave~2" too.)
    Who(String),
    /// Records of all zones about this pilot ([`crate::results::Told`]), from
    /// this byte on; or this game. The answer is a [`Tell::Story`].
    Records(Id, u32),
    Game(Id, u32),
    /// The squad of this pilot, or of that name.
    Squad {
        of: Option<Id>,
        name: String,
    },
    /// First step of setting a password. `name`: his first one.
    Set {
        mark: Id,
        name: String,
        request: Vec<u8>,
    },
    /// A new pilot: his first steps.
    Register {
        mark: Id,
        steps: Vec<Step>,
        sealed: Sealed,
        work: u64,
        label: String,
    },
    /// First step of proving a password.
    Login {
        id: Id,
        request: Vec<u8>,
    },
    LoginEnd(Vec<u8>),
    /// Anything else in the pilot's hand, in this order. No steps: only the
    /// sealed things, or the work.
    Do {
        id: Id,
        steps: Vec<Step>,
        sealed: Option<Sealed>,
        work: u64,
        label: String,
    },
    /// Codes for this pilot go to this address from now on. `sig`: his password's
    /// word for it ([`email_words`]). A code goes there first, and if he had
    /// another address, one to that (`old`), unless this is the computer he has
    /// longest. The answer is [`Say::Linked`]; a [`Tell::No`] says what is missing.
    Email {
        device: Id,
        proof: Proof,
        sig: Proof,
        mark: Mark,
        email: String,
        old: String,
        /// The first address: his [`crate::book::Deed::Vouch`], for when the code came.
        step: Option<Box<Step>>,
    },
    /// Both codes; the second one is empty if none was needed.
    Linked {
        device: Id,
        proof: Proof,
        code: String,
        old: String,
    },
    /// Send a code to this address, if it is this pilot's.
    Mail {
        id: Id,
        email: String,
    },
    /// The code that came, and the request it is for: sign it.
    Code {
        code: String,
        step: Step,
    },
    /// I am this computer: tell me of my pilot's computers.
    Computers {
        device: Id,
        proof: Proof,
    },
    /// I am this computer, and want to go into this zone
    /// ([`crate::ticket`]). `proof`: as in [`Say::Computers`].
    Ticket {
        device: Id,
        proof: Proof,
        zone: Fingerprint,
    },
    /// This connection just proved the password (or registered, or had a code): log me in.
    Open,
    /// I am logged in as this pilot, with this token. First on a connection, before
    /// anything that needs it.
    Session {
        pilot: Id,
        token: [u8; 32],
    },
    /// "Stay logged in on this computer": what the next start has to show, scrambled.
    Keep([u8; 32]),
    /// The game started again: its secret, and the next one, scrambled.
    Resume {
        pilot: Id,
        number: [u8; 16],
        secret: [u8; 32],
        next: [u8; 32],
    },
    /// This saved login is over.
    Forget([u8; 16]),
    /// I log out here; or everywhere, saved logins too.
    LogOut {
        everywhere: bool,
    },
    /// On a standing line ([`crate::talk::Up`]).
    Line(Vec<u8>),
    /// Two of them keep each other up to date ([`crate::swap`]).
    Swap(Vec<u8>),
    /// A directory calls another.
    Join(Box<Card>),
}

/// A computer of a pilot, for himself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Computer {
    pub key: Id,
    pub label: String,
    /// When it was here last, in seconds since 1970.
    pub seen: u64,
}

/// A pilot, as asked for by a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: Id,
    pub mark: Id,
    /// His first name.
    pub root: String,
    /// How he is called there now.
    pub name: String,
}

#[derive(Clone, PartialEq, Eq)]
pub enum Tell {
    /// `mail`: it can send recovery codes. `mark`: the group of new pilots;
    /// `marks`: all it knows.
    Here {
        key: Id,
        proof: Proof,
        mark: Id,
        marks: Vec<Id>,
        mail: bool,
        pilots: u32,
        /// Other directories: should this one be gone.
        known: Vec<String>,
        /// Its clock.
        now: u64,
        /// The key its tickets are checked with, and its signature under
        /// [`ticket_words`]. (Nobody's: it gives none.)
        tickets: Id,
        tickets_sig: Proof,
        /// What its owner calls it.
        name: String,
    },
    /// This directory's zones use the pilots of another.
    Elsewhere(String),
    /// A piece of a [`crate::people::Parcel`]. Empty: no such pilot.
    Story {
        data: Vec<u8>,
        last: bool,
    },
    Are(Vec<Named>),
    Squad(Option<Box<crate::squads::Told>>),
    Free,
    Set(Vec<u8>),
    Login(Vec<u8>),
    /// The password is right.
    In(Sealed),
    Done,
    Sent,
    /// The directory's signature under the request.
    Vouched(Proof),
    Computers(Vec<Computer>),
    Ticket(Vec<u8>),
    /// Logged in: the token for [`Say::Session`].
    Session([u8; 32]),
    /// A saved login, and the database's half of its lock.
    Kept {
        number: [u8; 16],
        share: [u8; 32],
    },
    /// Logged in again with a saved one.
    Resumed {
        share: [u8; 32],
        token: [u8; 32],
    },
    /// On a standing line ([`crate::talk::Down`]).
    Line(Vec<u8>),
    Swap(Vec<u8>),
    Joined(Box<Card>),
    No(String),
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
    let head = b"subspace-eternal: I am this directory, at this connection\0";
    [&head[..], connection].concat()
}

/// A directory's proof, whoever called.
pub fn prove_directory(key: &Key, connection: &[u8; 32]) -> Proof {
    key.sign_words(&here(connection))
}

pub fn proven_directory(id: &Id, connection: &[u8; 32], proof: &Proof) -> bool {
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

/// What the password signs for another email address ([`Say::Email`]).
pub fn email_words(connection: &[u8; 32], pilot: &Id, mark: &Mark) -> Vec<u8> {
    let head = b"subspace-eternal: codes for my pilot go there\0";
    [&head[..], connection, pilot, mark].concat()
}

/// What a database signs about the key its tickets are checked with.
pub fn ticket_words(tickets: &Id) -> Vec<u8> {
    let head = b"subspace-eternal: my tickets are signed with this\0";
    [&head[..], tickets].concat()
}

/// What who began a group signs about its passwords.
pub fn lodge_words(mark: &Id, lodge: &[u8]) -> Vec<u8> {
    let head = b"subspace-eternal: passwords of my group are proven with this\0";
    [&head[..], mark, lodge].concat()
}

/// Is this about pilots? (Any version of these messages.)
pub fn is_ours(m: &[u8]) -> bool {
    m.first() == Some(&OURS)
}

/// The version of it.
pub fn speaks(m: &[u8]) -> Option<u16> {
    let mut r = R(m);
    r.u8().filter(|b| *b == OURS)?;
    r.u16()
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

fn read_steps(r: &mut R) -> Option<Vec<Step>> {
    r.list(Step::read).filter(|s| s.len() <= MOST_AT_ONCE)
}

/// (It is shown to people, and called.)
fn address(r: &mut R) -> Option<String> {
    let t = r.text(net::directory::MAX_ADDRESS)?;
    t.bytes().all(|b| (b'!'..=b'~').contains(&b)).then_some(t)
}

impl Card {
    fn write(&self, w: W) -> W {
        let w = (w.raw(&self.key).raw(&self.proof)).u64(self.run);
        let w = w.text(&self.address).u16(self.port).text(&self.name);
        let w = w.u64(self.time).raw(&self.mark);
        let w = w.list(&self.lodges, |w, (m, l, p)| w.raw(m).bytes(l).raw(p));
        let w = w.list(&self.known, |w, a| w.text(a));
        let w = w.u8(u8::from(self.chosen));
        w.bytes(self.network.as_deref().unwrap_or_default())
    }

    fn read(r: &mut R) -> Option<Card> {
        Some(Card {
            key: r.take()?,
            proof: r.take()?,
            run: r.u64()?,
            address: address(r)?,
            port: r.u16()?,
            name: net::directory::plain(&r.text(200)?, net::directory::MAX_NAME),
            time: r.u64()?,
            mark: r.take()?,
            lodges: (r.list(|r| Some((r.take()?, r.bytes(MAX_PART)?, r.take()?))))
                .filter(|l| l.len() <= MOST_MARKS)?,
            known: r.list(address).filter(|k| k.len() <= MOST_KNOWN)?,
            chosen: r.flag()?,
            network: Some(r.bytes(crate::network::LONGEST)?).filter(|b| !b.is_empty()),
        })
    }
}

impl Say {
    pub fn encode(&self) -> Vec<u8> {
        let steps = |w: W, s: &[Step]| w.list(s, |w, s| s.write(w));
        match self {
            Say::Which => head(1),
            Say::Story(id, n) => head(2).raw(id).u32(*n),
            Say::Free(n) => head(3).text(n),
            Say::Who(n) => head(4).text(n),
            Say::Records(id, n) => head(18).raw(id).u32(*n),
            Say::Game(id, n) => head(19).raw(id).u32(*n),
            Say::Squad { of, name } => (head(17).u8(u8::from(of.is_some())))
                .raw(&of.unwrap_or_default())
                .text(name),
            Say::Set {
                mark,
                name,
                request,
            } => head(5).raw(mark).text(name).bytes(request),
            Say::Register {
                mark,
                steps: s,
                sealed,
                work,
                label,
            } => (sealed.write(steps(head(6).raw(mark), s)).u64(*work)).text(label),
            Say::Login { id, request } => head(7).raw(id).bytes(request),
            Say::LoginEnd(b) => head(8).bytes(b),
            Say::Do {
                id,
                steps: s,
                sealed,
                work,
                label,
            } => {
                let w = steps(head(9).raw(id), s).u8(u8::from(sealed.is_some()));
                let w = match sealed {
                    Some(s) => s.write(w),
                    None => w,
                };
                w.u64(*work).text(label)
            }
            Say::Email {
                device,
                proof,
                sig,
                mark,
                email,
                old,
                step,
            } => {
                let w = head(10).raw(device).raw(proof).raw(sig).raw(mark);
                let w = w.text(email).text(old).u8(u8::from(step.is_some()));
                match step {
                    Some(s) => s.write(w),
                    None => w,
                }
            }
            Say::Linked {
                device,
                proof,
                code,
                old,
            } => (head(21).raw(device).raw(proof)).text(code).text(old),
            Say::Mail { id, email } => head(11).raw(id).text(email),
            Say::Code { code, step } => step.write(head(12).text(code)),
            Say::Computers { device, proof } => head(13).raw(device).raw(proof),
            Say::Ticket {
                device,
                proof,
                zone,
            } => head(20).raw(device).raw(proof).raw(zone),
            Say::Open => head(22),
            Say::Session { pilot, token } => head(23).raw(pilot).raw(token),
            Say::Keep(next) => head(24).raw(next),
            Say::Resume {
                pilot,
                number,
                secret,
                next,
            } => (head(25).raw(pilot).raw(number)).raw(secret).raw(next),
            Say::Forget(number) => head(26).raw(number),
            Say::LogOut { everywhere } => head(27).u8(u8::from(*everywhere)),
            Say::Line(b) => head(14).raw(b),
            Say::Swap(b) => head(15).raw(b),
            Say::Join(c) => c.write(head(16)),
        }
        .0
    }

    pub fn decode(m: &[u8]) -> Option<Say> {
        let (kind, mut r) = start(m)?;
        let r = &mut r;
        let rest = |r: &mut R| std::mem::take(&mut r.0).to_vec();
        let s = match kind {
            1 => Say::Which,
            2 => Say::Story(r.take()?, r.u32()?),
            3 => Say::Free(r.text(MAX_NAME)?),
            4 => Say::Who(r.text(MAX_NAME)?),
            18 => Say::Records(r.take()?, r.u32()?),
            19 => Say::Game(r.take()?, r.u32()?),
            17 => Say::Squad {
                of: {
                    let (is, id) = (r.flag()?, r.take()?);
                    is.then_some(id)
                },
                name: r.text(MAX_NAME)?,
            },
            5 => Say::Set {
                mark: r.take()?,
                name: r.text(MAX_NAME)?,
                request: r.bytes(MAX_PART)?,
            },
            6 => Say::Register {
                mark: r.take()?,
                steps: read_steps(r)?,
                sealed: Sealed::read(r)?,
                work: r.u64()?,
                label: r.text(MAX_LABEL)?,
            },
            7 => Say::Login {
                id: r.take()?,
                request: r.bytes(MAX_PART)?,
            },
            8 => Say::LoginEnd(r.bytes(MAX_PART)?),
            9 => Say::Do {
                id: r.take()?,
                steps: read_steps(r)?,
                sealed: match r.flag()? {
                    true => Some(Sealed::read(r)?),
                    false => None,
                },
                work: r.u64()?,
                label: r.text(MAX_LABEL)?,
            },
            10 => Say::Email {
                device: r.take()?,
                proof: r.take()?,
                sig: r.take()?,
                mark: r.take()?,
                email: r.text(MAX_EMAIL)?,
                old: r.text(MAX_EMAIL)?,
                step: match r.flag()? {
                    true => Some(Box::new(Step::read(r)?)),
                    false => None,
                },
            },
            21 => Say::Linked {
                device: r.take()?,
                proof: r.take()?,
                code: r.text(64)?,
                old: r.text(64)?,
            },
            11 => Say::Mail {
                id: r.take()?,
                email: r.text(MAX_EMAIL)?,
            },
            12 => Say::Code {
                code: r.text(64)?,
                step: Step::read(r)?,
            },
            13 => Say::Computers {
                device: r.take()?,
                proof: r.take()?,
            },
            20 => Say::Ticket {
                device: r.take()?,
                proof: r.take()?,
                zone: r.take()?,
            },
            22 => Say::Open,
            23 => Say::Session {
                pilot: r.take()?,
                token: r.take()?,
            },
            24 => Say::Keep(r.take()?),
            25 => Say::Resume {
                pilot: r.take()?,
                number: r.take()?,
                secret: r.take()?,
                next: r.take()?,
            },
            26 => Say::Forget(r.take()?),
            27 => Say::LogOut {
                everywhere: r.flag()?,
            },
            14 => Say::Line(rest(r)),
            15 => Say::Swap(rest(r)),
            16 => Say::Join(Box::new(Card::read(r)?)),
            _ => return None,
        };
        r.0.is_empty().then_some(s)
    }
}

impl Tell {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Tell::Here {
                key,
                proof,
                mark,
                marks,
                mail,
                pilots,
                known,
                now,
                tickets,
                tickets_sig,
                name,
            } => (head(1).raw(key).raw(proof).raw(mark))
                .list(marks, |w, m| w.raw(m))
                .u8(u8::from(*mail))
                .u32(*pilots)
                .list(known, |w, a| w.text(a))
                .u64(*now)
                .raw(tickets)
                .raw(tickets_sig)
                .text(name),
            Tell::Elsewhere(a) => head(2).text(a),
            Tell::Story { data, last } => head(3).bytes(data).u8(u8::from(*last)),
            Tell::Are(all) => head(4).list(all, |w, n| {
                w.raw(&n.id).raw(&n.mark).text(&n.root).text(&n.name)
            }),
            Tell::Squad(None) => head(18),
            Tell::Squad(Some(s)) => s.write(head(19)),
            Tell::Free => head(5),
            Tell::Set(b) => head(6).bytes(b),
            Tell::Login(b) => head(7).bytes(b),
            Tell::In(s) => s.write(head(8)),
            Tell::Done => head(9),
            Tell::Sent => head(10),
            Tell::Vouched(p) => head(11).raw(p),
            Tell::Computers(all) => {
                head(12).list(all, |w, c| w.raw(&c.key).text(&c.label).u64(c.seen))
            }
            Tell::Ticket(b) => head(20).bytes(b),
            Tell::Session(t) => head(21).raw(t),
            Tell::Kept { number, share } => head(22).raw(number).raw(share),
            Tell::Resumed { share, token } => head(23).raw(share).raw(token),
            Tell::Line(b) => head(13).raw(b),
            Tell::Swap(b) => head(14).raw(b),
            Tell::Joined(c) => c.write(head(15)),
            Tell::No(why) => head(16).text(cut(why, MAX_WHY)),
        }
        .0
    }

    pub fn decode(m: &[u8]) -> Option<Tell> {
        let (kind, mut r) = start(m)?;
        let r = &mut r;
        let rest = |r: &mut R| std::mem::take(&mut r.0).to_vec();
        let plain = net::directory::plain;
        let t = match kind {
            1 => Tell::Here {
                key: r.take()?,
                proof: r.take()?,
                mark: r.take()?,
                marks: r.list(|r| r.take())?,
                mail: r.flag()?,
                pilots: r.u32()?,
                known: r.list(address).filter(|k| k.len() <= MOST_KNOWN)?,
                now: r.u64()?,
                tickets: r.take()?,
                tickets_sig: r.take()?,
                name: plain(&r.text(net::directory::MAX_NAME)?, net::directory::MAX_NAME),
            },
            2 => Tell::Elsewhere(r.text(net::directory::MAX_ADDRESS)?),
            3 => Tell::Story {
                data: r.bytes(PAGE)?,
                last: r.flag()?,
            },
            4 => Tell::Are(r.list(|r| {
                Some(Named {
                    id: r.take()?,
                    mark: r.take()?,
                    root: r.text(MAX_NAME)?,
                    name: plain(&r.text(MAX_NAME)?, MAX_NAME),
                })
            })?),
            5 => Tell::Free,
            6 => Tell::Set(r.bytes(MAX_PART)?),
            7 => Tell::Login(r.bytes(MAX_PART)?),
            8 => Tell::In(Sealed::read(r)?),
            9 => Tell::Done,
            10 => Tell::Sent,
            11 => Tell::Vouched(r.take()?),
            12 => Tell::Computers(r.list(|r| {
                Some(Computer {
                    key: r.take()?,
                    label: plain(&r.text(MAX_LABEL)?, MAX_LABEL),
                    seen: r.u64()?,
                })
            })?),
            20 => Tell::Ticket(r.bytes(crate::ticket::LONGEST)?),
            21 => Tell::Session(r.take()?),
            22 => Tell::Kept {
                number: r.take()?,
                share: r.take()?,
            },
            23 => Tell::Resumed {
                share: r.take()?,
                token: r.take()?,
            },
            13 => Tell::Line(rest(r)),
            14 => Tell::Swap(rest(r)),
            15 => Tell::Joined(Box::new(Card::read(r)?)),
            18 => Tell::Squad(None),
            19 => Tell::Squad(Some(Box::new(crate::squads::Told::read(r)?))),
            16 => Tell::No(plain(&r.text(MAX_WHY)?, MAX_WHY)),
            _ => return None,
        };
        r.0.is_empty().then_some(t)
    }
}
