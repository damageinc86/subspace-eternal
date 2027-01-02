//! What a zone's owner and his zone say to each other: the Zone Host
//! program shows the zone and gives orders over this, from the same computer
//! or from far away (owner, 2026-12-25).
//!
//! The first message is [`crate::msg::ToServer::Control`]; from then on the
//! owner sends [`Order`]s and is [`Told`] how things are.

use crate::directory::{State, MAX_ADDRESS};
use crate::link::{Link, LinkEvent, MAX_MESSAGE};
use crate::msg::{cut, Bots, ToServer, MAX_NAME, MAX_TEXT, PROTOCOL, R, W};
use crate::player::Key;
use crate::quic::Target;

/// Longest rule for who may change bots (`zones::rights::Rule` as text).
pub const MAX_RULE: usize = 16 * 1024;

/// Bytes of a file in one message.
pub const PART: usize = 32 * 1024;
/// Pieces asked for at once, so far away it still goes fast.
const AHEAD: u32 = 16;
/// Longest text with changed settings.
const MAX_SETTINGS: usize = 1024;

/// What the owner's program may fetch from a zone on a server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// The beacon it runs.
    Beacon,
    /// Its settings, as in its `zone.txt`.
    Settings,
    /// All it has, of a zone that ended to go home.
    Everything,
}

impl What {
    fn read(r: &mut R) -> Option<What> {
        [What::Beacon, What::Settings, What::Everything]
            .get(r.u8()? as usize)
            .copied()
    }
}

/// A piece of a file of `size` bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct Part {
    pub what: What,
    pub size: u32,
    pub at: u32,
    pub data: Vec<u8>,
}

/// (It may be the zone's keys.)
impl std::fmt::Debug for Part {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Part({:?} {} of {})", self.what, self.at, self.size)
    }
}

impl Part {
    /// The piece of `all` that begins at `at`.
    pub fn of(what: What, all: &[u8], at: u32) -> Part {
        let rest = all.get(at as usize..).unwrap_or_default();
        Part {
            what,
            size: all.len() as u32,
            at,
            data: rest[..rest.len().min(PART)].to_vec(),
        }
    }

    fn write(&self, w: W) -> W {
        (w.u8(self.what as u8).u32(self.size).u32(self.at)).raw(&self.data)
    }

    fn read(r: &mut R) -> Option<Part> {
        let (what, size, at) = (What::read(r)?, r.u32()?, r.u32()?);
        let data = std::mem::take(&mut r.0).to_vec();
        let fits = data.len() <= PART && at as usize + data.len() <= size as usize;
        fits.then_some(Part {
            what,
            size,
            at,
            data,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// The line-up as it should be. `order` counts these.
    Bots {
        arena: u16,
        order: u32,
        bots: Bots,
    },
    /// Who may change bots there.
    Rule {
        arena: u16,
        rule: String,
    },
    /// The bots there now are those it starts with from now on.
    KeepBots {
        arena: u16,
    },
    /// Back to those it starts with.
    StartingBots {
        arena: u16,
    },
    /// This player is an owner in the game too, or no longer.
    Owner {
        arena: u16,
        player: u16,
        /// His name there: he may have left, and another have his number.
        name: String,
        is: bool,
    },
    /// He goes, and stays away for so many minutes (0: he may come back at
    /// once; [`FOR_GOOD`]). The reason is told to him.
    Kick {
        arena: u16,
        player: u16,
        name: String,
        minutes: u32,
        reason: String,
    },
    /// The same for one who left lately ([`Gone::number`]).
    Ban {
        number: u32,
        minutes: u32,
        reason: String,
    },
    /// He may come in again ([`Banned::number`]).
    Lift(u32),
    /// To everybody in the zone.
    Say(String),
    ShutDown,
    Listing(Wish),
    // The rest is for a zone on a server.
    /// Lines `key = value` of its settings, for its next start.
    Settings(String),
    Restart,
    /// End the zone and hand all of it over.
    GoHome,
    /// A piece of what it has.
    Fetch {
        what: What,
        at: u32,
    },
    /// A piece of a new beacon; with the last one the zone starts again.
    Part(Part),
    /// Everything arrived at home and is safe there.
    Got,
}

/// One change of how the zone is listed: two at once don't undo each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    /// A directory, as typed.
    Add(String),
    Remove(String),
    /// The address players are to use (empty: where the zone is).
    Address(String),
    /// May players without an account come in?
    Guests(bool),
    /// Another pilot database is there than before, and that is right.
    NewDatabase,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Person {
    pub id: u16,
    pub name: String,
    pub ship: u8,
    pub freq: u16,
    pub spectating: bool,
    pub owner: bool,
    /// There and back in milliseconds, and packets lost on the way to him,
    /// of 1000 in the last minute.
    pub ping: u16,
    pub lost: u16,
}

/// Of [`Order::Kick`].
pub const FOR_GOOD: u32 = u32::MAX;
/// Longest reason (ASSS has 63).
pub const MAX_REASON: usize = 100;

/// Somebody who is kept out.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Banned {
    pub number: u32,
    pub name: String,
    /// Until when, in seconds since 1970; 0: for good.
    pub until: u64,
    pub reason: String,
    /// The owner who did it in the game; empty: in Zone Host.
    pub by: String,
}

/// Somebody who left lately.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gone {
    pub number: u32,
    pub name: String,
    pub at: u64,
}

/// How it stands with the pilots a zone knows ("in use", or what is wrong).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PilotsNow {
    /// It has a pilot database.
    pub knows: bool,
    pub pilots: u32,
    pub state: String,
    /// Players without an account may come in.
    pub guests: bool,
    /// Another database is there than the one it knows ([`Wish::NewDatabase`]).
    pub other: bool,
}

/// An arena as it is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ArenaNow {
    pub arena: u16,
    pub people: Vec<Person>,
    /// After the order of this number.
    pub order: u32,
    pub bots: Bots,
    /// Why the wish for bots can't be met right now.
    pub note: String,
    pub rule: String,
    /// The bots are those it starts with.
    pub as_started: bool,
    /// How long a tick takes, in millionths of a second.
    pub tick_us: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// First of all.
    Zone {
        name: String,
        version: String,
        arenas: Vec<String>,
    },
    Arena(ArenaNow),
    /// New lines of the zone's log.
    Log(Vec<String>),
    /// Why an order wasn't carried out.
    No(String),
    /// The directories, and how it stands with each.
    Listing(Vec<(String, State)>),
    Pilots(PilotsNow),
    /// Who is kept out, and who left lately.
    Bans(Vec<Banned>, Vec<Gone>),
    /// Of a zone on a server: the hashes of its beacon and its settings.
    Files {
        beacon: [u8; 32],
        settings: [u8; 32],
    },
    Part(Part),
}

impl Order {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Order::Bots { arena, order, bots } => W::new(1).u16(*arena).u32(*order).bots(bots),
            Order::Rule { arena, rule } => W::new(2).u16(*arena).text(cut(rule, MAX_RULE)),
            Order::KeepBots { arena } => W::new(3).u16(*arena),
            Order::StartingBots { arena } => W::new(4).u16(*arena),
            Order::Owner {
                arena,
                player,
                name,
                is,
            } => (W::new(5).u16(*arena).u16(*player))
                .text(cut(name, MAX_NAME))
                .u8(u8::from(*is)),
            Order::Say(t) => W::new(6).text(cut(t, MAX_TEXT)),
            Order::ShutDown => W::new(7),
            Order::Listing(w) => {
                let (kind, text) = match w {
                    Wish::Add(d) => (0, &d[..]),
                    Wish::Remove(d) => (1, &d[..]),
                    Wish::Address(a) => (2, &a[..]),
                    Wish::Guests(true) => (3, "yes"),
                    Wish::Guests(false) => (3, ""),
                    Wish::NewDatabase => (4, ""),
                };
                W::new(8).u8(kind).text(cut(text, MAX_ADDRESS))
            }
            Order::Settings(t) => W::new(9).text(cut(t, MAX_SETTINGS)),
            Order::Restart => W::new(10),
            Order::GoHome => W::new(11),
            Order::Fetch { what, at } => W::new(12).u8(*what as u8).u32(*at),
            Order::Part(p) => p.write(W::new(13)),
            Order::Got => W::new(14),
            Order::Kick {
                arena,
                player,
                name,
                minutes,
                reason,
            } => (W::new(15).u16(*arena).u16(*player))
                .text(cut(name, MAX_NAME))
                .u32(*minutes)
                .text(cut(reason, MAX_REASON)),
            Order::Ban {
                number,
                minutes,
                reason,
            } => (W::new(16).u32(*number).u32(*minutes)).text(cut(reason, MAX_REASON)),
            Order::Lift(n) => W::new(17).u32(*n),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Order> {
        let mut r = R(data);
        let o = match r.u8()? {
            1 => Order::Bots {
                arena: r.u16()?,
                order: r.u32()?,
                bots: r.bots()?,
            },
            2 => Order::Rule {
                arena: r.u16()?,
                rule: r.text(MAX_RULE)?,
            },
            3 => Order::KeepBots { arena: r.u16()? },
            4 => Order::StartingBots { arena: r.u16()? },
            5 => Order::Owner {
                arena: r.u16()?,
                player: r.u16()?,
                name: r.text(MAX_NAME)?,
                is: r.flag()?,
            },
            6 => Order::Say(r.text(MAX_TEXT)?),
            7 => Order::ShutDown,
            8 => {
                let kind = r.u8()?;
                let text = r.text(MAX_ADDRESS)?;
                Order::Listing(match kind {
                    0 => Wish::Add(text),
                    1 => Wish::Remove(text),
                    2 => Wish::Address(text),
                    3 => Wish::Guests(!text.is_empty()),
                    4 => Wish::NewDatabase,
                    _ => return None,
                })
            }
            9 => Order::Settings(r.text(MAX_SETTINGS)?),
            10 => Order::Restart,
            11 => Order::GoHome,
            12 => Order::Fetch {
                what: What::read(&mut r)?,
                at: r.u32()?,
            },
            13 => Order::Part(Part::read(&mut r)?),
            14 => Order::Got,
            15 => Order::Kick {
                arena: r.u16()?,
                player: r.u16()?,
                name: r.text(MAX_NAME)?,
                minutes: r.u32()?,
                reason: r.text(MAX_REASON)?,
            },
            16 => Order::Ban {
                number: r.u32()?,
                minutes: r.u32()?,
                reason: r.text(MAX_REASON)?,
            },
            17 => Order::Lift(r.u32()?),
            _ => return None,
        };
        r.0.is_empty().then_some(o)
    }

    /// Which arena it is for; None: the whole zone.
    pub fn arena(&self) -> Option<u16> {
        match self {
            Order::Bots { arena, .. }
            | Order::Rule { arena, .. }
            | Order::KeepBots { arena }
            | Order::StartingBots { arena }
            | Order::Kick { arena, .. }
            | Order::Owner { arena, .. } => Some(*arena),
            _ => None,
        }
    }
}

impl Told {
    pub fn encode(&self) -> Vec<u8> {
        match self {
            Told::Zone {
                name,
                version,
                arenas,
            } => W::new(1)
                .text(cut(name, MAX_NAME))
                .text(cut(version, MAX_NAME))
                .list(arenas, |w, a| w.text(cut(a, MAX_NAME))),
            Told::Arena(a) => W::new(2)
                .u16(a.arena)
                .list(&a.people, |w, p| {
                    w.u16(p.id)
                        .text(cut(&p.name, MAX_NAME))
                        .u8(p.ship)
                        .u16(p.freq)
                        .u8(u8::from(p.spectating))
                        .u8(u8::from(p.owner))
                        .u16(p.ping)
                        .u16(p.lost)
                })
                .u32(a.order)
                .bots(&a.bots)
                .text(cut(&a.note, MAX_TEXT))
                .text(cut(&a.rule, MAX_RULE))
                .u8(u8::from(a.as_started))
                .u32(a.tick_us),
            Told::Log(lines) => W::new(3).list(lines, |w, l| w.text(cut(l, MAX_TEXT))),
            Told::No(why) => W::new(4).text(cut(why, MAX_TEXT)),
            Told::Pilots(p) => W::new(6)
                .u8(u8::from(p.knows))
                .u32(p.pilots)
                .text(cut(&p.state, MAX_TEXT))
                .u8(u8::from(p.guests))
                .u8(u8::from(p.other)),
            Told::Files { beacon, settings } => W::new(7).raw(beacon).raw(settings),
            Told::Part(p) => p.write(W::new(8)),
            Told::Bans(all, gone) => (W::new(9).list(all, |w, b| {
                (w.u32(b.number).text(cut(&b.name, MAX_NAME)))
                    .u64(b.until)
                    .text(cut(&b.reason, MAX_REASON))
                    .text(&b.by)
            }))
            .list(gone, |w, g| {
                (w.u32(g.number).text(cut(&g.name, MAX_NAME))).u64(g.at)
            }),
            Told::Listing(l) => W::new(5).list(l, |w, (d, s)| s.write(w.text(cut(d, MAX_ADDRESS)))),
        }
        .0
    }

    pub fn decode(data: &[u8]) -> Option<Told> {
        let mut r = R(data);
        let t = match r.u8()? {
            1 => Told::Zone {
                name: r.text(MAX_NAME)?,
                version: r.text(MAX_NAME)?,
                arenas: r.list(|r| r.text(MAX_NAME))?,
            },
            2 => Told::Arena(ArenaNow {
                arena: r.u16()?,
                people: r.list(|r| {
                    Some(Person {
                        id: r.u16()?,
                        name: r.text(MAX_NAME)?,
                        ship: r.u8()?,
                        freq: r.u16()?,
                        spectating: r.flag()?,
                        owner: r.flag()?,
                        ping: r.u16()?,
                        lost: r.u16()?,
                    })
                })?,
                order: r.u32()?,
                bots: r.bots()?,
                note: r.text(MAX_TEXT)?,
                rule: r.text(MAX_RULE)?,
                as_started: r.flag()?,
                tick_us: r.u32()?,
            }),
            3 => Told::Log(r.list(|r| r.text(MAX_TEXT))?),
            4 => Told::No(r.text(MAX_TEXT)?),
            5 => Told::Listing(r.list(|r| Some((r.text(MAX_ADDRESS)?, State::read(r)?)))?),
            6 => Told::Pilots(PilotsNow {
                knows: r.flag()?,
                pilots: r.u32()?,
                state: r.text(MAX_TEXT)?,
                guests: r.flag()?,
                other: r.flag()?,
            }),
            7 => Told::Files {
                beacon: r.take()?,
                settings: r.take()?,
            },
            8 => Told::Part(Part::read(&mut r)?),
            9 => Told::Bans(
                r.list(|r| {
                    Some(Banned {
                        number: r.u32()?,
                        name: r.text(MAX_NAME)?,
                        until: r.u64()?,
                        reason: r.text(MAX_REASON)?,
                        by: r.text(MAX_NAME)?,
                    })
                })?,
                r.list(|r| {
                    Some(Gone {
                        number: r.u32()?,
                        name: r.text(MAX_NAME)?,
                        at: r.u64()?,
                    })
                })?,
            ),
            _ => return None,
        };
        r.0.is_empty().then_some(t)
    }
}

/// Lines of the log in as many messages as they need.
pub fn log_messages(lines: &[String]) -> Vec<Vec<u8>> {
    // (A line takes two bytes more than its letters.)
    (lines.chunks((MAX_MESSAGE - 16) / (MAX_TEXT + 2)))
        .map(|l| Told::Log(l.to_vec()).encode())
        .collect()
}

/// A file that comes in pieces.
#[derive(Debug, Default)]
pub struct Pieces {
    got: Vec<u8>,
    size: Option<u32>,
    /// Up to here was asked for.
    asked: u32,
}

impl Pieces {
    /// What to ask for now.
    pub fn asks(&mut self, what: What) -> Vec<Order> {
        let have = self.got.len() as u32;
        // (How long it is, the first piece tells.)
        let size = self.size.unwrap_or(1);
        let mut out = Vec::new();
        while self.asked < size && self.asked < have + AHEAD * PART as u32 {
            out.push(Order::Fetch {
                what,
                at: self.asked,
            });
            self.asked += PART as u32;
        }
        out
    }

    /// A piece arrived. `Some`: that was the last. `Err`: it isn't one of
    /// this file.
    pub fn take(&mut self, p: Part, most: u32) -> Result<Option<Vec<u8>>, String> {
        let size = *self.size.get_or_insert(p.size);
        let whole = p.data.len() == (size.saturating_sub(p.at) as usize).min(PART);
        if p.size != size || size > most || p.at as usize != self.got.len() || !whole {
            return Err("The server sent something this program can't use.".into());
        }
        self.got.extend(p.data);
        Ok((self.got.len() == size as usize).then(|| std::mem::take(&mut self.got)))
    }

    /// How much is there, of how much.
    pub fn so_far(&self) -> (u32, u32) {
        (self.got.len() as u32, self.size.unwrap_or(0))
    }
}

/// Largest beacon and settings that are taken from anybody.
pub const MOST_BEACON: u32 = 200 << 20;
const MOST_SETTINGS: u32 = 16 << 20;
/// Bytes waiting to leave before more of a beacon is given to the network.
const QUEUE: usize = 512 * 1024;

/// A file of the zone the owner's program has or is fetching.
#[derive(Default)]
struct Copy {
    /// As the zone has it now.
    is: Option<[u8; 32]>,
    have: Option<([u8; 32], Vec<u8>)>,
    coming: Option<Pieces>,
}

impl Copy {
    fn now(&self) -> Option<&[u8]> {
        let (sha, data) = self.have.as_ref()?;
        (Some(*sha) == self.is).then_some(data)
    }

    fn asks(&mut self, what: What) -> Vec<Order> {
        if self.is.is_none() || self.now().is_some() {
            return Vec::new();
        }
        self.coming.get_or_insert_default().asks(what)
    }

    fn take(&mut self, p: Part, most: u32) -> Result<(), String> {
        let Some(c) = &mut self.coming else {
            return Ok(());
        };
        // (It may have changed meanwhile: then once more from the start,
        // after what is still on its way.)
        match c.take(p, most) {
            Ok(None) => {}
            Ok(Some(data)) => {
                self.coming = None;
                self.have = Some((crate::cert::sha256(&data), data));
            }
            Err(e) => return Err(e),
        }
        Ok(())
    }
}

/// The owner's side: a zone somewhere, as it was last told.
pub struct Remote {
    link: Box<dyn Link>,
    key: Key,
    greeted: bool,
    pub name: String,
    pub version: String,
    /// The arenas' names, and how each is.
    pub arenas: Vec<(String, ArenaNow)>,
    /// Lines not taken yet.
    pub log: Vec<String>,
    /// Why orders were refused, not shown yet.
    pub refused: Vec<String>,
    /// The directories, and how it stands with each.
    pub listing: Vec<(String, State)>,
    pub pilots: PilotsNow,
    pub bans: Vec<Banned>,
    pub gone: Vec<Gone>,
    beacon: Copy,
    settings: Copy,
    /// A new beacon on its way there, and how much of it left.
    sending: Option<(Vec<u8>, usize)>,
    /// Arenas we weren't told of yet.
    unknown: std::collections::BTreeSet<u16>,
    /// Bot orders given in all.
    orders: u32,
}

impl Remote {
    /// Go to the zone's controls. Returns at once; see [`Remote::poll`].
    pub fn connect(
        to: impl Into<Target>,
        server: Option<crate::cert::Fingerprint>,
        key: Key,
    ) -> Result<Remote, String> {
        Ok(Remote::over(
            Box::new(crate::quic::connect(to, server)?),
            key,
        ))
    }

    pub fn over(link: Box<dyn Link>, key: Key) -> Remote {
        Remote {
            link,
            key,
            greeted: false,
            name: String::new(),
            version: String::new(),
            arenas: Vec::new(),
            log: Vec::new(),
            refused: Vec::new(),
            listing: Vec::new(),
            pilots: PilotsNow::default(),
            bans: Vec::new(),
            gone: Vec::new(),
            beacon: Copy::default(),
            settings: Copy::default(),
            sending: None,
            unknown: Default::default(),
            orders: 0,
        }
    }

    /// Whether we are at the controls: let in, and told how every arena is.
    pub fn ready(&self) -> bool {
        !self.arenas.is_empty() && self.unknown.is_empty()
    }

    /// The settings of a zone on a server, once they are here.
    pub fn settings(&self) -> Option<&[u8]> {
        self.settings.now()
    }

    /// And its beacon.
    pub fn beacon(&self) -> Option<&[u8]> {
        self.beacon.now()
    }

    /// We have that one already.
    pub fn have_beacon(&mut self, data: Vec<u8>) {
        self.beacon.have = Some((crate::cert::sha256(&data), data));
    }

    /// How much of the beacon arrived, of how much.
    pub fn fetching(&self) -> Option<(u32, u32)> {
        self.beacon.coming.as_ref().map(Pieces::so_far)
    }

    /// Another beacon for the zone, which then starts again with it.
    pub fn send_beacon(&mut self, data: Vec<u8>) {
        self.sending = Some((data, 0));
    }

    /// How much of it left, of how much.
    pub fn sending(&self) -> Option<(u32, u32)> {
        let (data, at) = self.sending.as_ref()?;
        Some((*at as u32, data.len() as u32))
    }

    /// Files on their way, in either direction.
    fn carry(&mut self) {
        for o in self.settings.asks(What::Settings) {
            self.link.send(true, o.encode());
        }
        // (The settings first: they are short.)
        if self.settings.now().is_some() {
            for o in self.beacon.asks(What::Beacon) {
                self.link.send(true, o.encode());
            }
        }
        if let Some((data, at)) = &mut self.sending {
            while *at < data.len() && self.link.queued() < QUEUE {
                let p = Part::of(What::Beacon, data, *at as u32);
                *at += p.data.len();
                self.link.send(true, Order::Part(p).encode());
            }
        }
    }

    /// Hear what arrived. `Err`: the connection is over, and why.
    pub fn poll(&mut self) -> Result<(), String> {
        if !self.greeted {
            if let Some(c) = self.link.connection() {
                self.greeted = true;
                let hello = ToServer::Control {
                    protocol: PROTOCOL,
                    key: self.key.id(),
                    proof: self.key.prove_owner(&c),
                };
                self.link.send(true, hello.encode());
            }
        }
        while let Some(e) = self.link.poll() {
            let m = match e {
                LinkEvent::Message(m) => m,
                LinkEvent::Closed(why) if why.is_empty() => {
                    return Err("The connection to the zone was lost.".into())
                }
                LinkEvent::Closed(why) => return Err(why),
            };
            match Told::decode(&m) {
                Some(Told::Zone {
                    name,
                    version,
                    arenas,
                }) => {
                    (self.name, self.version) = (name, version);
                    self.unknown = (0..arenas.len() as u16).collect();
                    self.arenas = (arenas.into_iter())
                        .map(|a| (a, ArenaNow::default()))
                        .collect();
                }
                Some(Told::Arena(now)) => {
                    self.unknown.remove(&now.arena);
                    let Some(a) = self.arenas.get_mut(now.arena as usize) else {
                        continue;
                    };
                    // (Bots as they were before our newest order arrived
                    // would undo it on the screen for a moment.)
                    let newest = if now.order < a.1.order {
                        Some((a.1.order, std::mem::take(&mut a.1.bots)))
                    } else {
                        None
                    };
                    a.1 = now;
                    if let Some((order, bots)) = newest {
                        (a.1.order, a.1.bots) = (order, bots);
                    }
                }
                Some(Told::Log(l)) => self.log.extend(l),
                Some(Told::No(why)) => {
                    // (That may have been about the new beacon.)
                    if self.sending().is_some_and(|(at, size)| at == size) {
                        self.sending = None;
                    }
                    self.refused.push(why);
                }
                Some(Told::Files { beacon, settings }) => {
                    self.beacon.is = Some(beacon);
                    self.settings.is = Some(settings);
                }
                Some(Told::Part(p)) => match p.what {
                    What::Beacon => self.beacon.take(p, MOST_BEACON)?,
                    What::Settings => self.settings.take(p, MOST_SETTINGS)?,
                    What::Everything => {}
                },
                Some(Told::Listing(l)) => self.listing = l,
                Some(Told::Pilots(p)) => self.pilots = p,
                Some(Told::Bans(b, g)) => (self.bans, self.gone) = (b, g),
                None => return Err("The zone answered something this program can't read.".into()),
            }
        }
        self.carry();
        Ok(())
    }

    pub fn order(&mut self, o: &Order) {
        self.link.send(true, o.encode());
    }

    /// The bots of an arena as they should be; shown so at once.
    pub fn order_bots(&mut self, arena: u16, bots: Bots) {
        self.orders += 1;
        let order = self.orders;
        if let Some(a) = self.arenas.get_mut(arena as usize) {
            a.1.bots = bots.clone();
            a.1.order = order;
        }
        self.order(&Order::Bots { arena, order, bots });
    }

    pub fn leave(&mut self) {
        self.link.close("");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Rng;
    use crate::msg::Bot;

    fn bots() -> Bots {
        Bots {
            teams: "set".into(),
            keep: 3,
            every: 2,
            deploy: true,
            bots: vec![Bot {
                name: "Ace".into(),
                ship: 1,
                freq: Some(3),
                skill: "Normal".into(),
                behaviour: "Pub".into(),
                held: false,
                plays: Some((4, 1)),
            }],
        }
    }

    fn orders() -> Vec<Order> {
        vec![
            Order::Bots {
                arena: 2,
                order: 9,
                bots: bots(),
            },
            Order::Rule {
                arena: 1,
                rule: "who = everyone\n".into(),
            },
            Order::KeepBots { arena: 3 },
            Order::StartingBots { arena: 0 },
            Order::Owner {
                arena: 0,
                player: 12,
                name: "Dave".into(),
                is: true,
            },
            Order::Kick {
                arena: 1,
                player: 3,
                name: "Eve".into(),
                minutes: FOR_GOOD,
                reason: "cheating".into(),
            },
            Order::Ban {
                number: 4,
                minutes: 60,
                reason: String::new(),
            },
            Order::Lift(7),
            Order::Say("Hello".into()),
            Order::ShutDown,
            Order::Listing(Wish::Add("dir.example.com".into())),
            Order::Listing(Wish::Remove("192.0.2.7:7700".into())),
            Order::Listing(Wish::Address("a.ply.gg:41000".into())),
            Order::Listing(Wish::Guests(false)),
            Order::Listing(Wish::Guests(true)),
            Order::Listing(Wish::NewDatabase),
            Order::Settings("name = Night".into()),
            Order::Restart,
            Order::GoHome,
            Order::Fetch {
                what: What::Everything,
                at: 70_000,
            },
            Order::Got,
        ]
    }

    fn told() -> Vec<Told> {
        vec![
            Told::Files {
                beacon: [3; 32],
                settings: [4; 32],
            },
            Told::Pilots(PilotsNow {
                knows: true,
                pilots: 70_000,
                state: "in use".into(),
                guests: false,
                other: true,
            }),
            Told::Zone {
                name: "Night".into(),
                version: "0.0.1".into(),
                arenas: vec!["a".into(), "b".into()],
            },
            Told::Arena(ArenaNow {
                arena: 1,
                people: vec![Person {
                    id: 3,
                    name: "Ann".into(),
                    ship: 2,
                    freq: 100,
                    spectating: true,
                    owner: true,
                    ping: 142,
                    lost: 18,
                }],
                order: 4,
                bots: bots(),
                note: "full".into(),
                rule: "most = 20\n".into(),
                as_started: true,
                tick_us: 310,
            }),
            Told::Log(vec!["x".into(), "y".into()]),
            Told::No("why".into()),
            Told::Bans(
                vec![Banned {
                    number: 1,
                    name: "Eve".into(),
                    until: 5,
                    reason: "cheating".into(),
                    by: "Dave".into(),
                }],
                vec![Gone {
                    number: 2,
                    name: "Mal".into(),
                    at: 6,
                }],
            ),
            Told::Listing(vec![
                ("a".into(), State::Listed),
                ("b".into(), State::No("closed".into())),
            ]),
        ]
    }

    #[test]
    fn orders_and_answers_survive_and_junk_does_not() {
        for o in orders() {
            let b = o.encode();
            assert_eq!(Order::decode(&b), Some(o));
            assert!((0..b.len()).all(|n| Order::decode(&b[..n]).is_none()));
        }
        for t in told() {
            let b = t.encode();
            assert_eq!(Told::decode(&b), Some(t));
            assert!((0..b.len()).all(|n| Told::decode(&b[..n]).is_none()));
        }
        // (A piece ends where the message does.)
        let p = Part::of(What::Beacon, &[7; 100], 40);
        assert_eq!(p.data.len(), 60);
        let (o, t) = (Order::Part(p.clone()), Told::Part(p));
        assert_eq!(Order::decode(&o.encode()), Some(o));
        assert_eq!(Told::decode(&t.encode()), Some(t));
        let mut rng = Rng(5);
        for _ in 0..50_000 {
            let mut b: Vec<u8> = (0..rng.below(80)).map(|_| rng.below(256) as u8).collect();
            if let Some(k) = b.first_mut() {
                *k = rng.below(20) as u8;
            }
            let _ = (Order::decode(&b), Told::decode(&b));
        }
    }

    #[test]
    fn a_file_comes_in_pieces() {
        for n in [0, 1, PART, PART + 1, 40 * PART + 7] {
            let all: Vec<u8> = (0..n).map(|i| (i / 251) as u8).collect();
            let mut p = Pieces::default();
            let mut done = None;
            while done.is_none() {
                let asks = p.asks(What::Beacon);
                assert!(!asks.is_empty() && asks.len() <= AHEAD as usize, "{n}");
                for o in asks {
                    let Order::Fetch { what, at } = o else {
                        panic!()
                    };
                    let r = p.take(Part::of(what, &all, at), 1 << 30).unwrap();
                    done = done.or(r);
                }
            }
            assert_eq!(done, Some(all));
        }
        // Too big, another file's, or with a hole.
        let big = Part::of(What::Beacon, &[1; 50], 0);
        assert!(Pieces::default().take(big, 49).is_err());
        let hole = Part::of(What::Beacon, &[1; 50], 9);
        assert!(Pieces::default().take(hole, 99).is_err());
    }

    #[test]
    fn a_long_log_goes_in_several_messages() {
        let lines: Vec<String> = (0..500)
            .map(|i| format!("{i} {}", "x".repeat(600)))
            .collect();
        let all = log_messages(&lines);
        assert!(all.len() > 1 && all.iter().all(|m| m.len() <= MAX_MESSAGE));
        let n: usize = (all.iter())
            .map(|m| match Told::decode(m) {
                Some(Told::Log(l)) => l.len(),
                _ => panic!(),
            })
            .sum();
        assert_eq!(n, 500);
        assert!(log_messages(&[]).is_empty());
    }
}
