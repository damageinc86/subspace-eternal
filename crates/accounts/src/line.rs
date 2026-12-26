//! A game's standing line to the pilot database: letters, channels, where
//! others are.

use crate::pilot::{Account, Talk};
use crate::say::{prove_computer, Say, Tell};
use crate::talk::{open, seal, BoxKey, Copy, Down, Fate, Known, Letter, LetterId, Up, MOST_ASKED};
use net::cert::Fingerprint;
use net::link::{Link, LinkEvent};
use net::player::{Id, Key};
use std::collections::HashMap;
use std::time::{Duration, Instant};
use x25519_dalek::StaticSecret;

/// A sign of life this often.
const ALIVE: Duration = Duration::from_secs(45);
/// A letter is locked anew so often, if its reader's computers change.
const TRIES: u32 = 4;
/// Letters whose writer isn't known yet.
const UNKNOWN: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// The database took us.
    Ready,
    /// Keep it, then say so ([`Line::got`]). `name`: the other one of the two.
    Letter {
        letter: Letter,
        name: String,
    },
    Fate {
        id: LetterId,
        fate: Fate,
    },
    /// Who that name is.
    Is {
        asked: String,
        id: Id,
        name: String,
    },
    NoPilot(String),
    Read {
        with: Id,
        until: u64,
    },
    Channels(Vec<(String, u16)>),
    Heard {
        channel: String,
        from: String,
        text: String,
    },
    Say(Vec<String>),
    Places(Vec<(Id, Option<String>)>),
}

struct Outgoing {
    letter: Letter,
    tries: u32,
    /// It left with these keys; waits for its fate.
    left: bool,
}

pub struct Line {
    link: Box<dyn Link>,
    book: Id,
    pub me: Id,
    key: Key,
    secret: StaticSecret,
    known: HashMap<Id, Known>,
    /// Being asked for.
    asked: Vec<Id>,
    out: Vec<Outgoing>,
    /// Can't be checked yet.
    unknown: Vec<(Letter, Id)>,
    said: Instant,
    ready: bool,
    pub events: Vec<Event>,
}

impl Line {
    /// `been`: zones he was in lately.
    pub fn begin(t: Talk, a: &Account, been: Vec<Fingerprint>) -> Result<Line, String> {
        let book = t.book;
        let link = t.into_link();
        let secret = a.letter_key()?;
        let c = (link.connection()).ok_or("The connection isn't there yet.")?;
        let me = Up::Me {
            key: BoxKey::new(&book, &a.id, &a.key, &secret),
            proof: prove_computer(&a.key, &c),
            been,
        };
        let mut l = Line {
            link,
            book,
            me: a.id,
            key: a.key.again(),
            secret,
            known: HashMap::new(),
            asked: Vec::new(),
            out: Vec::new(),
            unknown: Vec::new(),
            said: Instant::now(),
            ready: false,
            events: Vec::new(),
        };
        l.say(&me);
        // (To lock copies for our own other computers.)
        l.ask_for(a.id);
        Ok(l)
    }

    fn say(&mut self, u: &Up) {
        self.link.send(true, Say::Line(u.encode()).encode());
        self.said = Instant::now();
    }

    /// The database took us.
    pub fn is_ready(&self) -> bool {
        self.ready
    }

    fn ask_for(&mut self, id: Id) {
        if !self.asked.contains(&id) {
            self.asked.push(id);
            self.say(&Up::Look {
                name: String::new(),
                id,
            });
        }
    }

    pub fn at(&mut self, zone: Option<Fingerprint>) {
        self.say(&Up::At(zone));
    }

    /// Who is that? ([`Event::Is`])
    pub fn who(&mut self, name: &str) {
        self.say(&Up::Look {
            name: name.to_owned(),
            id: [0; 32],
        });
    }

    pub fn channels(&mut self, all: Vec<String>) {
        self.say(&Up::Channels(all));
    }

    pub fn speak(&mut self, channel: &str, text: &str) {
        self.say(&Up::Speak {
            channel: channel.to_owned(),
            text: text.to_owned(),
        });
    }

    /// Who is in our channels? ([`Event::Say`])
    pub fn members(&mut self) {
        self.say(&Up::Members);
    }

    pub fn find(&mut self, name: &str) {
        self.say(&Up::Find(name.to_owned()));
    }

    pub fn usage(&mut self, name: &str) {
        self.say(&Up::Usage(name.to_owned()));
    }

    pub fn watch(&mut self, all: Vec<Id>) {
        self.say(&Up::Watch(all));
    }

    pub fn read(&mut self, with: Id, until: u64) {
        self.say(&Up::Read { with, until });
    }

    /// These are kept here now.
    pub fn got(&mut self, all: Vec<LetterId>) {
        self.say(&Up::Got(all));
    }

    /// What became of these, and to whom they were? [`Fate::Again`]: the
    /// database doesn't know. (It may be another one than before.)
    pub fn fates(&mut self, all: &[(LetterId, Id)]) {
        for some in all.chunks(MOST_ASKED) {
            self.say(&Up::Fates(some.to_vec()));
        }
    }

    /// Its fate is told ([`Event::Fate`]).
    pub fn send(&mut self, letter: Letter) {
        if self.out.iter().any(|o| o.letter.id == letter.id) {
            return;
        }
        self.out.push(Outgoing {
            letter,
            tries: 0,
            left: false,
        });
        self.push_on();
    }

    /// Letters whose reader's keys we have leave.
    fn push_on(&mut self) {
        let mut ask = Vec::new();
        for i in 0..self.out.len() {
            if self.out[i].left {
                continue;
            }
            let to = self.out[i].letter.to;
            let (Some(him), Some(me)) = (self.known.get(&to), self.known.get(&self.me)) else {
                ask.push(to);
                ask.push(self.me);
                continue;
            };
            let o = &self.out[i];
            let mine = me.keys.iter().filter(|k| k.device != self.key.id());
            let all = (him.keys.iter().map(|k| (to, k)))
                .chain(mine.map(|k| (self.me, k)).filter(|m| m.0 != to));
            let copies = all
                .filter_map(|(pilot, k)| {
                    Some(Copy {
                        pilot,
                        device: k.device,
                        sealed: seal(&self.book, &o.letter, &self.key, k).ok()?,
                    })
                })
                .collect();
            let up = Up::Letter {
                id: o.letter.id,
                to,
                copies,
            };
            self.out[i].left = true;
            self.out[i].tries += 1;
            self.say(&up);
        }
        for id in ask {
            if !self.known.contains_key(&id) {
                self.ask_for(id);
            }
        }
    }

    /// `Some`: the line is gone, and why.
    pub fn poll(&mut self, now: u64) -> Option<String> {
        for _ in 0..200 {
            match self.link.poll() {
                None => break,
                Some(LinkEvent::Closed(why)) => return Some(why),
                Some(LinkEvent::Message(m)) => match Tell::decode(&m) {
                    Some(Tell::Line(b)) => {
                        if let Some(d) = Down::decode(&b) {
                            self.hear(d, now);
                        }
                    }
                    Some(Tell::No(why)) => return Some(why),
                    _ => {}
                },
            }
        }
        if self.said.elapsed() >= ALIVE {
            self.say(&Up::Alive);
        }
        None
    }

    fn hear(&mut self, d: Down, now: u64) {
        match d {
            Down::Welcome => {
                self.ready = true;
                self.events.push(Event::Ready);
            }
            Down::Pilot {
                name,
                id,
                entries,
                keys,
            } => {
                self.asked.retain(|a| *a != id);
                let Some(k) = Known::check(&self.book, &id, &entries, keys, now) else {
                    return;
                };
                if !name.is_empty() && k.name.eq_ignore_ascii_case(name.trim()) {
                    self.events.push(Event::Is {
                        asked: name,
                        id,
                        name: k.name.clone(),
                    });
                }
                self.known.insert(id, k);
                for (l, device) in std::mem::take(&mut self.unknown) {
                    self.check(l, device, false);
                }
                self.push_on();
            }
            Down::NoPilot(name) if name.is_empty() => {}
            Down::NoPilot(name) => self.events.push(Event::NoPilot(name)),
            Down::Letter { id, sealed } => match open(&self.book, &self.secret, &sealed) {
                Some((l, device)) if l.id == id => self.check(l, device, true),
                // (Nobody can ever read it: away with it.)
                _ => self.got(vec![id]),
            },
            Down::Fate { id, fate } => {
                let at = self.out.iter().position(|o| o.letter.id == id);
                if let (Some(i), Fate::Again) = (at, &fate) {
                    if self.out[i].tries < TRIES {
                        self.out[i].left = false;
                        let to = self.out[i].letter.to;
                        self.known.remove(&to);
                        self.known.remove(&self.me.clone());
                        self.push_on();
                        return;
                    }
                }
                if let Some(i) = at {
                    self.out.remove(i);
                }
                let fate = match fate {
                    Fate::Again if at.is_some() => {
                        Fate::No("It couldn't be sent. Try again.".into())
                    }
                    f => f,
                };
                self.events.push(Event::Fate { id, fate });
            }
            Down::Read { with, until } => self.events.push(Event::Read { with, until }),
            Down::Channels(all) => self.events.push(Event::Channels(all)),
            Down::Heard {
                channel,
                from,
                text,
            } => self.events.push(Event::Heard {
                channel,
                from,
                text,
            }),
            Down::Say(all) => self.events.push(Event::Say(all)),
            Down::Places(all) => self.events.push(Event::Places(all)),
            Down::GotSessions(_) => {}
        }
    }

    /// Did its writer really write it? `ask`: look him up if need be.
    fn check(&mut self, l: Letter, device: Id, ask: bool) {
        let ours = l.to == self.me || l.from == self.me;
        let with = if l.from == self.me { l.to } else { l.from };
        let writer = self.known.get(&l.from).map(|k| k.has(&device));
        match (ours, writer, self.known.get(&with)) {
            (true, Some(true), Some(k)) => {
                let name = k.name.clone();
                self.events.push(Event::Letter { letter: l, name });
            }
            (true, w, k) if ask || w.is_none() || k.is_none() => {
                // (He may have a new computer.)
                let (from, unknown) = (l.from, k.is_none());
                if self.unknown.len() < UNKNOWN {
                    self.unknown.push((l, device));
                }
                self.ask_for(from);
                if unknown {
                    self.ask_for(with);
                }
            }
            // Forged.
            _ => self.got(vec![l.id]),
        }
    }

    pub fn close(&mut self) {
        self.link.close("");
    }
}
