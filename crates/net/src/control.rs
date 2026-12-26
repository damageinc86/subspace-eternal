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
    /// To everybody in the zone.
    Say(String),
    ShutDown,
    Listing(Wish),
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
    /// The pilot database that answers now is the right one.
    OtherPilots,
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

/// How it stands with the pilots a zone knows ("in use", or what is wrong).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PilotsNow {
    /// It has a pilot database.
    pub knows: bool,
    pub pilots: u32,
    pub state: String,
    /// Another database answers at its directory now.
    pub changed: bool,
    /// Players without an account may come in.
    pub guests: bool,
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
                    Wish::OtherPilots => (4, ""),
                };
                W::new(8).u8(kind).text(cut(text, MAX_ADDRESS))
            }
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
                    4 => Wish::OtherPilots,
                    _ => return None,
                })
            }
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
            | Order::Owner { arena, .. } => Some(*arena),
            Order::Say(_) | Order::ShutDown | Order::Listing(_) => None,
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
                .u8(u8::from(p.changed))
                .u8(u8::from(p.guests)),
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
                changed: r.flag()?,
                guests: r.flag()?,
            }),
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
            unknown: Default::default(),
            orders: 0,
        }
    }

    /// Whether we are at the controls: let in, and told how every arena is.
    pub fn ready(&self) -> bool {
        !self.arenas.is_empty() && self.unknown.is_empty()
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
                Some(Told::No(why)) => self.refused.push(why),
                Some(Told::Listing(l)) => self.listing = l,
                Some(Told::Pilots(p)) => self.pilots = p,
                None => return Err("The zone answered something this program can't read.".into()),
            }
        }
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
            Order::Say("Hello".into()),
            Order::ShutDown,
            Order::Listing(Wish::Add("dir.example.com".into())),
            Order::Listing(Wish::Remove("192.0.2.7:7700".into())),
            Order::Listing(Wish::Address("a.ply.gg:41000".into())),
            Order::Listing(Wish::Guests(false)),
            Order::Listing(Wish::Guests(true)),
            Order::Listing(Wish::OtherPilots),
        ]
    }

    fn told() -> Vec<Told> {
        vec![
            Told::Pilots(PilotsNow {
                knows: true,
                pilots: 70_000,
                state: "in use".into(),
                changed: true,
                guests: false,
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
        let mut rng = Rng(5);
        for _ in 0..50_000 {
            let mut b: Vec<u8> = (0..rng.below(80)).map(|_| rng.below(256) as u8).collect();
            if let Some(k) = b.first_mut() {
                *k = rng.below(9) as u8;
            }
            let _ = (Order::decode(&b), Told::decode(&b));
        }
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
