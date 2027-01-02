//! A game's standing line to the pilot database: letters, channels, where
//! others are.

use crate::book::Hash;
use crate::far::{self, Tag};
use crate::pilot::{Account, Talk};
use crate::results::{Been, Played};
use crate::say::{prove_computer, Say, Tell};
use crate::squads::Squads;
use crate::talk::{channel_name, Said, MOST_MATES, MOST_OFFERED};
use crate::talk::{
    got_words, open, read_words, seal, BoxKey, Copy, Down, Fate, Known, Letter, LetterId, There,
    Up, MOST_ASKED,
};
use net::cert::Fingerprint;
use net::link::{Link, LinkEvent};
use net::msg::cut;
use net::player::{Id, Key};
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, Instant};
use x25519_dalek::StaticSecret;

/// A sign of life this often.
const ALIVE: Duration = Duration::from_secs(45);
/// A letter is locked anew so often, if its reader's computers change.
const TRIES: u32 = 4;
/// Letters whose writer isn't known yet.
const UNKNOWN: usize = 500;
/// So many letters leave within so long: fewer than a database takes.
const AT_ONCE: usize = 12;
const SPAN: Duration = Duration::from_secs(11);
/// Then one is tried again that couldn't go for a reason.
const LATER: Duration = Duration::from_secs(120);
/// Longest name that can be asked for.
const MOST_NAME: usize = 64;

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
    /// Said to a squad.
    Squad {
        name: String,
        from: String,
        text: String,
    },
    /// Ours, and how many of it are online.
    MySquad(Option<(String, u16)>),
    /// It hasn't these games.
    Lacks(Vec<Id>),
    Say(Vec<String>),
    Places(Vec<(Id, Option<String>)>),
}

struct Outgoing {
    letter: Letter,
    tries: u32,
    /// It left with these keys; waits for its fate.
    left: bool,
    /// Not before.
    after: Instant,
    /// The player knows why it isn't sent yet.
    told: bool,
}

/// A letter that can't be checked yet.
struct Unchecked {
    letter: Letter,
    /// The computer that signed it.
    device: Id,
    /// Whose entry has to come first.
    need: Vec<Id>,
}

/// Something to say to a squad, on its way.
struct ToSquad {
    /// No name: ours.
    name: String,
    text: String,
    since: Instant,
    /// The squad, whoever owned it, and who is online: with what their stories are
    /// marked.
    who: Option<(Hash, Vec<Mark>, Vec<Mark>)>,
}

type Mark = (Id, [u8; 8]);

/// Somebody's stories are waited for so long.
const PATIENCE: Duration = Duration::from_secs(5);
/// What a squad said is remembered: nobody is to say it twice in his name.
const REMEMBERED: usize = 300;

/// It is said again that we are there: seconds.
const VOW: u64 = 3600;

/// (Two pilots may be of different groups of directories.)
const LETTERS: Id = [0; 32];

pub struct Line {
    link: Box<dyn Link>,
    pub me: Id,
    key: Key,
    /// The directory at the other end; and when it was told last that we
    /// are there.
    place: Id,
    vowed: u64,
    secret: StaticSecret,
    known: HashMap<Id, Known>,
    /// Being asked for.
    asked: Vec<(Id, Instant)>,
    out: Vec<Outgoing>,
    /// Can't be checked yet.
    unknown: Vec<Unchecked>,
    /// Our channels, by their marks.
    channels: Vec<(Tag, String)>,
    to_squads: VecDeque<ToSquad>,
    /// Of whom we don't know this computer yet; and those we had.
    of_squads: Vec<(Said, Id, String, Instant)>,
    had: VecDeque<Said>,
    /// When the last letters left.
    pace: VecDeque<Instant>,
    said: Instant,
    ready: bool,
    pub events: Vec<Event>,
}

impl Line {
    /// `been`: zones he was in lately.
    pub fn begin(mut t: Talk, a: &Account, been: Vec<Fingerprint>) -> Result<Line, String> {
        a.show_him(&mut t)?;
        let (place, vowed) = (t.key, crate::pilot::unix());
        let link = t.into_link();
        let (secret, made) = a.letter_box()?;
        let c = (link.connection()).ok_or("The connection isn't there yet.")?;
        let me = Up::Me {
            key: BoxKey::new(&a.book, &a.id, &a.key, (&secret, made)),
            proof: prove_computer(&a.key, &c),
            there: There::new(&place, &a.id, &a.key, vowed).into(),
            been,
        };
        let mut l = Line {
            link,
            me: a.id,
            key: a.key.again(),
            place,
            vowed,
            secret,
            known: HashMap::new(),
            asked: Vec::new(),
            out: Vec::new(),
            unknown: Vec::new(),
            channels: Vec::new(),
            to_squads: VecDeque::new(),
            of_squads: Vec::new(),
            had: VecDeque::new(),
            pace: VecDeque::new(),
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
        // (An answer may stay away: the database had too much to do.)
        self.asked.retain(|a| a.0 != id || a.1.elapsed() < SPAN);
        if !self.asked.iter().any(|a| a.0 == id) {
            self.asked.push((id, Instant::now()));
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
            name: cut(name, MOST_NAME).to_owned(),
            id: [0; 32],
        });
    }

    pub fn channels(&mut self, all: Vec<String>) {
        self.channels.clear();
        for c in all.iter().filter_map(|c| channel_name(c)) {
            if !self.channels.iter().any(|x| x.1 == c) {
                self.channels.push((far::tag(&c), c));
            }
        }
        // (The names stay here.)
        self.say(&Up::Channels(self.channels.iter().map(|c| c.0).collect()));
    }

    pub fn speak(&mut self, channel: &str, text: &str) {
        let c = channel_name(channel).unwrap_or_default();
        let sealed = far::close(&c, text).filter(|_| !text.is_empty());
        if let Some(sealed) = sealed {
            let channel = far::tag(&c);
            self.say(&Up::Speak { channel, sealed });
        }
    }

    /// We are (or were) in this zone: it may tell what we do there.
    pub fn been(&mut self, zone: Fingerprint) {
        let b = Been::new(self.me, zone, &self.key, crate::pilot::unix());
        self.say(&Up::Been(b.into()));
    }

    /// Which of these games has it? ([`Event::Lacks`])
    pub fn have(&mut self, all: &[Id]) {
        for some in all.chunks(MOST_OFFERED) {
            self.say(&Up::Have(some.to_vec()));
        }
    }

    pub fn game(&mut self, g: Played) {
        self.say(&Up::Game(g.into()));
    }

    /// No name: to ours.
    pub fn speak_to_squad(&mut self, name: &str, text: &str) {
        if text.is_empty() || self.to_squads.len() >= 20 {
            return;
        }
        let name = cut(name.trim(), MOST_NAME).to_owned();
        self.say(&Up::Mates(name.clone()));
        self.to_squads.push_back(ToSquad {
            name,
            text: text.to_owned(),
            since: Instant::now(),
            who: None,
        });
    }

    /// Whose stories we lack, or have an older one of.
    fn lacks(&self, all: &[Mark]) -> Vec<Id> {
        let new = |m: &&Mark| self.known.get(&m.0).is_none_or(|k| k.stamp != m.1);
        all.iter().filter(new).map(|m| m.0).collect()
    }

    /// Who is in it now, and can read what is said to it.
    fn who_hears(&mut self, name: &str, squad: Hash, owners: Vec<Mark>, online: Vec<Mark>) {
        let mut all = self.to_squads.iter_mut();
        let Some(t) = all.find(|t| t.who.is_none() && t.name == name) else {
            return;
        };
        (t.since, t.who) = (
            Instant::now(),
            Some((squad, owners.clone(), online.clone())),
        );
        let mut lacks = self.lacks(&[owners, online].concat());
        lacks.sort_unstable();
        lacks.dedup();
        for some in lacks.chunks(MOST_MATES) {
            self.say(&Up::Stories(some.to_vec()));
        }
        self.speak_on();
    }

    /// What can go to squads goes.
    fn speak_on(&mut self) {
        while let Some(t) = self.to_squads.front() {
            let late = t.since.elapsed() >= PATIENCE;
            let Some((squad, owners, online)) = &t.who else {
                if late {
                    self.to_squads.pop_front();
                    continue;
                }
                return;
            };
            if !late && !self.lacks(&[&owners[..], online].concat()).is_empty() {
                return;
            }
            let keys = self.who_reads(&t.name, squad, owners, online);
            let said = Said {
                squad: *squad,
                by: self.me,
                time: crate::pilot::unix(),
                text: t.text.clone(),
            };
            match keys {
                Some(keys) => {
                    let b = said.seal(&self.key, &keys).filter(|_| !keys.is_empty());
                    if let Some(sealed) = b {
                        let squad = *squad;
                        self.say(&Up::Squad { squad, sealed });
                    }
                }
                None => self.events.push(Event::Say(vec![
                    "Who is in that squad can't be checked now, so nothing was sent. Try again."
                        .into(),
                ])),
            }
            self.to_squads.pop_front();
        }
    }

    /// The computers of all in this squad that are online. Not the directory says who
    /// is in it, but their own stories. `None`: that isn't this squad.
    pub(crate) fn who_reads(
        &self,
        name: &str,
        squad: &Hash,
        owners: &[Mark],
        online: &[Mark],
    ) -> Option<Vec<&BoxKey>> {
        let mut all = Squads::default();
        for m in owners.iter().chain(online) {
            all.follow(&m.0, |i| self.known.get(i).map(|k| &k.story));
        }
        let s = all.get(squad)?;
        let asked = name.rsplit_once('~').map_or(name, |n| n.0);
        let is = match name {
            "" => s.members.contains_key(&self.me),
            _ => [name, asked].iter().any(|n| s.name.eq_ignore_ascii_case(n)),
        };
        let on = online.iter().filter(|m| s.members.contains_key(&m.0));
        let keys = on.filter_map(|m| self.known.get(&m.0));
        let keys = keys.flat_map(|k| &k.keys);
        is.then(|| keys.filter(|k| k.device != self.key.id()).collect())
    }

    /// Something said to our squad: did he really say it?
    fn squad_said(&mut self, s: Said, device: Id, name: String, since: Instant) {
        match self.known.get(&s.by) {
            Some(k) if k.has(&device) => {
                if self.had.contains(&s) {
                    return;
                }
                if self.had.len() >= REMEMBERED {
                    self.had.pop_front();
                }
                self.had.push_back(s.clone());
                self.events.push(Event::Squad {
                    name,
                    from: k.name.clone(),
                    text: s.text,
                });
            }
            // (Asked for once; it may be a new computer of his.)
            _ if since.elapsed() < PATIENCE && self.of_squads.len() < UNKNOWN => {
                self.ask_for(s.by);
                self.of_squads.push((s, device, name, since));
            }
            _ => {}
        }
    }

    /// Who is in our channels? ([`Event::Say`])
    pub fn members(&mut self) {
        self.say(&Up::Members);
    }

    pub fn find(&mut self, name: &str) {
        self.say(&Up::Find(cut(name, MOST_NAME).to_owned()));
    }

    pub fn usage(&mut self, name: &str) {
        self.say(&Up::Usage(cut(name, MOST_NAME).to_owned()));
    }

    pub fn watch(&mut self, all: Vec<Id>) {
        self.say(&Up::Watch(all));
    }

    pub fn read(&mut self, with: Id, until: u64) {
        let sig = self.key.sign_words(&read_words(&self.me, &with, until));
        self.say(&Up::Read { with, until, sig });
    }

    /// These are kept here now.
    pub fn got(&mut self, all: Vec<LetterId>) {
        let sig = self.key.sign_words(&got_words(&self.me, &all));
        self.say(&Up::Got { all, sig });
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
            after: Instant::now(),
            told: false,
        });
        self.push_on();
    }

    /// Letters whose reader's keys we have leave.
    fn push_on(&mut self) {
        let mut ask = Vec::new();
        for i in 0..self.out.len() {
            if self.out[i].left || self.out[i].after > Instant::now() {
                continue;
            }
            // (A database takes so many at once and no more.)
            let old = |t: &Instant| t.elapsed() > SPAN;
            while self.pace.front().is_some_and(old) {
                self.pace.pop_front();
            }
            if self.pace.len() >= AT_ONCE {
                break;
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
                        sealed: seal(&LETTERS, &o.letter, &self.key, k).ok()?,
                    })
                })
                .collect();
            let up = Up::Letter {
                id: o.letter.id,
                to,
                copies,
            };
            self.pace.push_back(Instant::now());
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
        let late = |a: &&(Id, Instant)| a.1.elapsed() >= SPAN;
        if let Some(id) = self.asked.iter().find(late).map(|a| a.0) {
            self.ask_for(id);
        }
        if self.ready && self.out.iter().any(|o| !o.left) {
            self.push_on();
        }
        self.speak_on();
        if now >= self.vowed + VOW || now + VOW < self.vowed {
            self.vowed = now;
            let t = There::new(&self.place, &self.me, &self.key, now);
            self.say(&Up::There(t));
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
                shown,
                told,
                keys,
            } => {
                self.asked.retain(|a| a.0 != id);
                let Some(k) = Known::check(&id, shown, &told, keys, now) else {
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
                self.speak_on();
                for (s, device, name, since) in std::mem::take(&mut self.of_squads) {
                    if s.by == id {
                        // (Once: this is the newest there is.)
                        let long_ago = since.checked_sub(PATIENCE).unwrap_or(since);
                        self.squad_said(s, device, name, long_ago);
                    } else {
                        self.of_squads.push((s, device, name, since));
                    }
                }
                for mut u in std::mem::take(&mut self.unknown) {
                    // (Others' answers say nothing about this one.)
                    let ours = u.need.contains(&id);
                    u.need.retain(|n| *n != id);
                    if ours && u.need.is_empty() {
                        self.check(u.letter, u.device, false);
                    } else {
                        self.unknown.push(u);
                    }
                }
                self.push_on();
            }
            Down::NoPilot(name) if name.is_empty() => {}
            Down::NoPilot(name) => self.events.push(Event::NoPilot(name)),
            Down::Letter { id, sealed } => match open(&LETTERS, &self.secret, &sealed) {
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
                if let (Some(i), Fate::Later(why)) = (at, &fate) {
                    let o = &mut self.out[i];
                    o.left = false;
                    o.tries = 0;
                    let wait = if why.is_empty() { SPAN } else { LATER };
                    o.after = Instant::now() + wait;
                    let news = !why.is_empty() && !std::mem::replace(&mut o.told, true);
                    // (By then he may have other computers.)
                    let to = o.letter.to;
                    self.known.remove(&to);
                    if news {
                        self.events.push(Event::Fate { id, fate });
                    }
                    return;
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
            Down::Channels(all) => {
                let all = all.into_iter();
                let all = all.filter_map(|(c, n)| Some((self.channel(&c)?.to_owned(), n)));
                let all = all.collect();
                self.events.push(Event::Channels(all));
            }
            Down::Members(all) => {
                let mut out = Vec::new();
                for (c, names) in all {
                    let Some(c) = self.channel(&c) else { continue };
                    // (As the original's billing server told it.)
                    let mut t = format!("{c}: ");
                    for n in names {
                        if t.len() + n.len() + 1 > 240 {
                            out.push(std::mem::replace(&mut t, format!("{c}: ")));
                        }
                        if !t.ends_with(' ') {
                            t.push(',');
                        }
                        t += &n;
                    }
                    out.push(t);
                }
                out.truncate(40);
                self.events.push(Event::Say(out));
            }
            Down::Mates {
                asked,
                squad,
                owners,
                online,
            } => self.who_hears(&asked, squad, owners, online),
            Down::NoSquad { asked, why } => {
                let mut all = self.to_squads.iter();
                if let Some(i) = all.position(|t| t.who.is_none() && t.name == asked) {
                    self.to_squads.remove(i);
                }
                self.events.push(Event::Say(vec![why]));
                self.speak_on();
            }
            Down::Heard {
                channel,
                from,
                sealed,
            } => {
                let c = self.channel(&channel).map(str::to_owned);
                if let Some((c, text)) = c.and_then(|c| Some((c.clone(), far::open(&c, &sealed)?)))
                {
                    self.events.push(Event::Heard {
                        channel: c,
                        from,
                        text,
                    });
                }
            }
            Down::Squad {
                squad,
                name,
                by,
                sealed,
            } => {
                let me = self.key.id();
                if let Some((s, device)) = Said::open(squad, by, (&me, &self.secret), &sealed) {
                    self.squad_said(s, device, name, Instant::now());
                }
            }
            Down::MySquad(s) => self.events.push(Event::MySquad(s)),
            Down::Lacks(all) => self.events.push(Event::Lacks(all)),
            Down::Say(all) => self.events.push(Event::Say(all)),
            Down::Places(all) => self.events.push(Event::Places(all)),
            Down::GotSessions(_) | Down::Wants(_) | Down::Released(_) => {}
        }
    }

    fn channel(&self, tag: &Tag) -> Option<&str> {
        let c = self.channels.iter().find(|c| c.0 == *tag);
        c.map(|c| &c.1[..])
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
                let mut need = vec![l.from];
                if k.is_none() && !need.contains(&with) {
                    need.push(with);
                }
                if self.unknown.len() < UNKNOWN {
                    self.unknown.push(Unchecked {
                        letter: l,
                        device,
                        need: need.clone(),
                    });
                }
                for id in need {
                    self.ask_for(id);
                }
            }
            // Forged.
            _ => self.got(vec![l.id]),
        }
    }

    /// As if a while had passed.
    #[cfg(test)]
    pub fn hurry(&mut self) {
        self.pace.clear();
        for o in &mut self.out {
            o.after = Instant::now();
        }
    }

    pub fn close(&mut self) {
        self.link.close("");
    }
}
