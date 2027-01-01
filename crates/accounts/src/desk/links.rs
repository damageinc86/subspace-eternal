//! Other directories. Whoever has an address calls; from then on both do the
//! same: what is new at one the other has a moment later. Nobody is asked,
//! and nobody is believed: every pilot's story proves itself.

use super::{low, Desk, Naming, Visitor, JUNK};
use crate::board::Books;
use crate::far::{Body, Far};
use crate::people::{has_name, Word};
use crate::say::{prove_directory, proven_directory, Card, Say, Tell, MOST_KNOWN};
use crate::story::Told;
use crate::swap::{Kind, Mate};
use net::directory::plain;
use net::link::Link;
use net::player::{random, Id, Key};
use net::veil::{self, Lock};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};

/// Calls somebody: his address, and whether our owner typed it (then it may
/// be in our own home).
pub type Connect = Box<dyn FnMut(&str, bool) -> Result<Box<dyn Link>, String> + Send>;

/// Seconds until an address is called again, at first and at most.
const AGAIN: u64 = 5;
const LONGEST: u64 = 300;
/// For one that was there already, or whose address the owner typed.
const LONGEST_KNOWN: u64 = 60;
/// An address that leads to ourselves.
const OURSELVES: u64 = 3600;
/// Somebody called has to say who he is.
const PATIENCE: u64 = 20;
/// Addresses heard of are called only while fewer directories are there.
const ENOUGH: usize = 3;
/// Both have the same key.
const COPIED: &str = "One of the two folders is a copy of the other. On the computer it was \
                      copied to, click [This is the copy] on page Pilots.";
/// How often it is written down that we are on.
const STAMP: u64 = 60;
/// For the others' answers about a name.
const NAMES: u64 = 3;
/// For the one that leads.
const LEADER: u64 = 10;
/// Clocks further apart than this are wrong.
const APART: u64 = 3600;

/// A directory at the other end of a line.
pub struct Peer {
    /// Unknown until he said it.
    key: Option<Id>,
    run: u64,
    pub name: String,
    /// The address we called.
    called: Option<String>,
    since: u64,
    /// Messages for others lately.
    far: (u64, u32),
}

impl Peer {
    /// None until it said who it is.
    pub(super) fn key(&self) -> Option<Id> {
        self.key
    }

    pub fn we_called(&self) -> bool {
        self.called.is_some()
    }
}

/// Messages of one directory whose numbers are remembered; and how many
/// directories.
const NUMBERS: usize = 1000;
const ORIGINS: usize = 1000;
/// Of them by one line at most: so nobody can fill it with invented ones.
const BY_ONE: usize = 200;
/// Messages for others by one line within 10 seconds; more are dropped.
const MOST_FAR: u32 = 2000;

/// How to reach directories, also those we have no line to.
pub struct Ways {
    /// Of our own last message.
    number: u64,
    /// Of each directory.
    all: HashMap<Id, Way>,
}

struct Way {
    /// Which line its newest message came by first, and when.
    line: u64,
    at: u64,
    /// Those we had.
    had: VecDeque<u64>,
}

impl Ways {
    pub fn new(now: u64) -> Ways {
        Ways {
            // (More than before this start.)
            number: now.saturating_mul(1_000_000),
            all: HashMap::new(),
        }
    }

    /// Whether it is the first time that we hear this.
    pub(super) fn is_new(&mut self, f: &Far, line: u64, now: u64) -> bool {
        if !self.all.contains_key(&f.origin) {
            self.make_room(line);
        }
        let w = self.all.entry(f.origin).or_insert(Way {
            line,
            at: now,
            had: VecDeque::new(),
        });
        let old = w.had.len() >= NUMBERS && w.had.front().is_some_and(|n| f.number < *n);
        if old || w.had.contains(&f.number) {
            return false;
        }
        (w.line, w.at) = (line, now);
        w.had.push_back(f.number);
        if w.had.len() > NUMBERS {
            w.had.pop_front();
        }
        true
    }

    /// For one more by this line: the line that has the most gives up the one
    /// that was silent longest.
    fn make_room(&mut self, line: u64) {
        let mut each: HashMap<u64, usize> = HashMap::new();
        for w in self.all.values() {
            *each.entry(w.line).or_default() += 1;
        }
        let from = if each.get(&line).is_some_and(|n| *n >= BY_ONE) {
            line
        } else if self.all.len() >= ORIGINS {
            match each.iter().max_by_key(|e| e.1) {
                Some(e) => *e.0,
                None => return,
            }
        } else {
            return;
        };
        let old = self.all.iter().filter(|w| w.1.line == from);
        if let Some(id) = old.min_by_key(|w| w.1.at).map(|w| *w.0) {
            self.all.remove(&id);
        }
    }
}

/// An address.
struct Call {
    address: String,
    typed: bool,
    /// Who was there last.
    key: Option<Id>,
    name: String,
    again: u64,
    wait: u64,
    /// Why not, last time.
    why: String,
    /// When it had the same pilots as we last.
    same: Option<u64>,
    reached: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Linked {
    No,
    /// Pilots are on their way.
    Busy,
    Same,
    /// All but this many, which each of the two keeps in its own way.
    But(usize),
}

/// Both have them; of so many the last change only counts at one of them (yet).
pub fn but(n: usize) -> String {
    match n {
        1 => "the same pilots; the last change of 1 counts at one of them only".into(),
        n => format!("the same pilots; the last changes of {n} count at one of them only"),
    }
}

/// For the directory's owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    /// Empty: it called us from somewhere.
    pub address: String,
    pub name: String,
    /// The owner typed the address.
    pub typed: bool,
    pub linked: Linked,
    pub why: String,
    /// Seconds since both had the same.
    pub same: Option<u64>,
    /// So many percent of what is missing here came.
    pub part: Option<u8>,
}

pub struct Links {
    dir: PathBuf,
    connect: Option<Connect>,
    calls: Vec<Call>,
    /// Of this start.
    run: u64,
    /// When we were on last, before this start; and the start.
    pub(super) off: (u64, u64),
    stamped: u64,
    /// How we can be reached, and are called.
    port: u16,
    address: String,
    name: String,
    /// So far another's clock, whose address was typed, is behind ours.
    slow: Vec<(Id, i64)>,
    asks: u32,
    /// When we met one with our own key.
    copied: Option<u64>,
}

impl Links {
    pub(super) fn has_no_typed(&self) -> bool {
        self.calls.iter().all(|c| !c.typed)
    }

    pub(super) fn name(&self) -> &str {
        match &self.name[..] {
            "" => "A directory",
            n => n,
        }
    }

    /// No other directory is linked with ours.
    pub(super) fn is_alone(&self) -> bool {
        self.calls.is_empty()
    }

    pub fn open(dir: &Path, now: u64) -> Result<Links, String> {
        let read = |f: &str| veil::read_text(&dir.join(f), Lock::default()).unwrap_or_default();
        let last = read("on.txt").trim().parse().unwrap_or(now);
        let mut l = Links {
            dir: dir.to_owned(),
            connect: None,
            calls: Vec::new(),
            run: u64::from_le_bytes(random()?[..8].try_into().expect("8 of 32")),
            off: (last, now),
            stamped: 0,
            port: 0,
            address: String::new(),
            name: String::new(),
            slow: Vec::new(),
            asks: 0,
            copied: None,
        };
        for a in read("known.txt").lines().take(MOST_KNOWN) {
            l.hear_of(a.trim());
        }
        Ok(l)
    }

    fn hear_of(&mut self, a: &str) {
        let known = self.calls.iter().any(|c| c.address == a);
        if a.is_empty() || known || a == self.address {
            return;
        }
        let found = self.calls.iter().filter(|c| !c.typed).count();
        if found >= MOST_KNOWN {
            // (One nobody ever answered at makes room.)
            let Some(i) = self.calls.iter().position(|c| !c.typed && !c.reached) else {
                return;
            };
            self.calls.remove(i);
        }
        self.calls.push(Call::new(a, false));
    }

    #[cfg(test)]
    pub(super) fn reached_test(&mut self, a: &str) {
        self.hear_of(a);
        self.calls.iter_mut().for_each(|c| c.reached = true);
    }

    /// Those we reached. `home`: also those in our own home, for somebody who is
    /// in it: nobody else gets there.
    pub fn known(&self, home: bool) -> Vec<String> {
        let good = (self.calls.iter())
            .filter(|c| c.reached && (home || is_public(&c.address)))
            .take(MOST_KNOWN);
        good.map(|c| c.address.clone()).collect()
    }

    fn save(&self) {
        let good = self.calls.iter().filter(|c| c.reached && !c.typed);
        let all: Vec<&str> = good.map(|c| &c.address[..]).collect();
        let _ = veil::write(
            &self.dir.join("known.txt"),
            Lock::default(),
            all.join("\n").as_bytes(),
        );
    }

    pub fn clock_trouble(&self) -> Option<String> {
        let far = self.slow.iter().find(|s| s.1.unsigned_abs() > APART)?;
        let way = if far.1 > 0 { "ahead of" } else { "behind" };
        Some(format!(
            "This computer's clock is {} hours {way} another directory's. Set the right date and \
             time on the one that is wrong. Until then no request made without the password counts \
             here.",
            (far.1.unsigned_abs() + 1800) / 3600
        ))
    }
}

/// Whether others get there too, as far as the address says.
fn is_public(a: &str) -> bool {
    match a.parse::<std::net::SocketAddr>() {
        Ok(a) => net::quic::is_outside(a.ip()),
        Err(_) => !a.starts_with("localhost"),
    }
}

impl Links {
    /// Somebody with our own key is there, or was a while ago.
    pub fn copied(&self) -> bool {
        self.copied.is_some()
    }
}

impl Call {
    fn new(address: &str, typed: bool) -> Call {
        Call {
            address: address.to_owned(),
            typed,
            key: None,
            name: String::new(),
            again: 0,
            wait: AGAIN,
            why: String::new(),
            same: None,
            reached: false,
        }
    }

    fn failed(&mut self, why: &str, now: u64) {
        why.clone_into(&mut self.why);
        self.again = now + self.wait;
        let longest = match self.typed || self.reached {
            true => LONGEST_KNOWN,
            false => LONGEST,
        };
        self.wait = (self.wait * 2).min(longest);
    }
}

impl Desk {
    #[cfg(test)]
    pub(super) fn links_test_ahead(&mut self, by: i64) {
        self.links.slow.push(([1; 32], by));
    }

    pub fn connect_by(&mut self, c: Connect) {
        self.links.connect = Some(c);
    }

    /// The addresses its owner typed.
    pub fn link_to(&mut self, typed: &[String]) {
        let l = &mut self.links;
        l.calls.retain(|c| !c.typed || typed.contains(&c.address));
        for a in typed {
            match l.calls.iter_mut().find(|c| c.address == *a) {
                Some(c) => c.typed = true,
                None => l.calls.push(Call::new(a, true)),
            }
        }
        for v in &mut self.visitors {
            let called = v.peer.as_ref().and_then(|p| p.called.as_ref());
            if called.is_some_and(|a| !l.calls.iter().any(|c| c.address == *a)) {
                v.link.close("");
            }
        }
    }

    /// Where this directory is reached (empty: others see it themselves),
    /// and its name.
    pub fn is_at(&mut self, address: &str, port: u16, name: &str) {
        let l = &mut self.links;
        if (&l.address[..], l.port, &l.name[..]) != (address, port, name) {
            (l.port, l.address, l.name) = (port, address.to_owned(), name.to_owned());
        }
    }

    pub(super) fn note(&mut self, all: Vec<(Id, String)>) {
        for (id, why) in all {
            let name = self.people.shown(&id).unwrap_or_default();
            self.log.push(match self.tickets.given() {
                true => format!("a pilot: {why}"),
                false => format!("pilot \"{name}\": {why}"),
            });
        }
    }

    pub(super) fn links_shown(&self, now: u64) -> Vec<Shown> {
        let live = |k: &Id| {
            (self.visitors.iter()).find(|v| v.peer.as_ref().is_some_and(|p| p.key == Some(*k)))
        };
        let state = |v: Option<&Visitor>| match v.and_then(|v| v.mate.as_ref()) {
            None => (Linked::No, None, None),
            Some(m) => {
                let same = m.same.map(|t| now.saturating_sub(t));
                let l = match (m.busy() || !m.compared(), m.differ) {
                    (true, _) => Linked::Busy,
                    (_, 0) => Linked::Same,
                    (_, n) => Linked::But(n),
                };
                (l, same, m.so_far().map(|f| (f * 100.0) as u8))
            }
        };
        let mut out = Vec::new();
        let mut seen = Vec::new();
        for c in &self.links.calls {
            let (linked, same, part) = state(c.key.as_ref().and_then(live));
            if !c.typed && linked == Linked::No {
                continue;
            }
            seen.extend(c.key);
            out.push(Shown {
                address: c.address.clone(),
                name: c.name.clone(),
                typed: c.typed,
                linked,
                why: c.why.clone(),
                same: same.or(c.same.map(|t| now.saturating_sub(t))),
                part,
            });
        }
        for v in &self.visitors {
            let Some(p) = &v.peer else { continue };
            if p.key.is_none_or(|k| seen.contains(&k)) {
                continue;
            }
            let (linked, same, part) = state(Some(v));
            out.push(Shown {
                address: String::new(),
                name: p.name.clone(),
                typed: false,
                linked,
                why: String::new(),
                same,
                part,
            });
        }
        out
    }

    pub(super) fn peers(&self) -> usize {
        let there = |v: &&Visitor| v.peer.as_ref().is_some_and(|p| p.key.is_some());
        self.visitors.iter().filter(there).count()
    }

    pub(super) fn see_to_links(&mut self, now: u64) {
        if now >= self.links.stamped + STAMP || now < self.links.stamped {
            self.links.stamped = now;
            let at = self.dir.join("on.txt");
            let _ = veil::write(&at, Lock::default(), now.to_string().as_bytes());
        }
        // Who was called and says nothing.
        for v in &mut self.visitors {
            let mute = |p: &Peer| p.key.is_none() && now >= p.since + PATIENCE;
            if v.peer.as_ref().is_some_and(mute) {
                v.heard = 0;
            }
        }
        let enough = self.peers() >= ENOUGH;
        for i in 0..self.links.calls.len() {
            let c = &self.links.calls[i];
            let called_us = c.key.is_some() && !c.reached;
            if now < c.again || !c.typed && enough && !called_us {
                continue;
            }
            // (One that called us is called back once: is it really reached
            // there? Only then others are told of it.)
            let there = |v: &Visitor| {
                v.peer.as_ref().is_some_and(|p| {
                    p.called.as_ref() == Some(&c.address)
                        || c.reached && p.key.is_some() && p.key == c.key
                })
            };
            if self.visitors.iter().any(there) {
                continue;
            }
            let Some(connect) = &mut self.links.connect else {
                return;
            };
            let (address, typed) = (c.address.clone(), c.typed);
            match connect(&address, typed) {
                Err(e) => self.links.calls[i].failed(&e, now),
                Ok(mut link) => {
                    // (Its answer proves who it is; then we prove who we are.)
                    link.send(true, Say::Which.encode());
                    let mut v = self.visitor(link, ([0, 0, 0, 0], 0).into(), now);
                    v.peer = Some(Peer {
                        key: None,
                        run: 0,
                        name: String::new(),
                        called: Some(address),
                        since: now,
                        far: (now, 0),
                    });
                    self.visitors.push(v);
                }
            }
        }
    }

    /// (By way of a relay everybody seems to be.)
    pub(super) fn is_home(&self, at: std::net::SocketAddr) -> bool {
        let ip = at.ip().to_canonical();
        !self.relay && !ip.is_unspecified() && !net::quic::is_outside(ip)
    }

    fn card(&self, link: &dyn Link, home: bool, chosen: bool, now: u64) -> Box<Card> {
        let l = &self.links;
        let c = link.connection().unwrap_or_default();
        Box::new(Card {
            key: self.key.id(),
            proof: prove_directory(&self.key, &c),
            run: l.run,
            address: l.address.clone(),
            port: l.port,
            name: l.name.clone(),
            time: now,
            mark: self.mark,
            lodges: (self.lodges.iter())
                .map(|(m, l)| (*m, l.bytes.clone(), l.sig))
                .collect(),
            known: l.known(home),
            chosen,
            network: self
                .cluster
                .now
                .as_ref()
                .map(crate::network::Network::write),
        })
    }

    fn call(&mut self, address: &str) -> Option<&mut Call> {
        self.links.calls.iter_mut().find(|c| c.address == address)
    }

    /// One we called says something. `false`: it is over.
    pub(super) fn hear_called(&mut self, v: &mut Visitor, m: &[u8], now: u64) -> bool {
        let address = v.peer.as_ref().and_then(|p| p.called.clone());
        let address = address.unwrap_or_default();
        let why = match Tell::decode(m) {
            Some(Tell::Here { .. }) if v.mate.is_none() => {
                let typed = self.call(&address).is_some_and(|c| c.typed);
                let card = self.card(&*v.link, !is_public(&address), typed, now);
                v.link.send(true, Say::Join(card).encode());
                return true;
            }
            Some(Tell::Joined(c)) if v.mate.is_none() => match self.met(v, *c, now) {
                Ok(()) => return true,
                Err(why) => why,
            },
            Some(Tell::Swap(b)) => {
                let Some(mate) = &mut v.mate else {
                    return false;
                };
                #[cfg(test)]
                if self.watch.deaf && b.first() == Some(&4) {
                    return true;
                }
                let done = mate.hear(&b, &mut self.people, now);
                let notes = std::mem::take(&mut mate.notes);
                // (Compared once, and all that was missing came.)
                let all = mate.compared() && !mate.busy() && mate.differ == 0;
                let same = if all { Some(now) } else { mate.same };
                if let Some(c) = self.call(&address) {
                    c.same = same.or(c.same);
                }
                self.note(notes);
                let fine = self.swapped(v, done);
                self.about_names(v, now);
                return fine;
            }
            Some(Tell::Elsewhere(a)) => {
                format!("That directory has no pilots of its own: it uses those of {a}.")
            }
            Some(Tell::No(why)) => why,
            _ => JUNK.into(),
        };
        self.closed(v, &why);
        v.link.close("");
        false
    }

    /// A directory calls us.
    pub(super) fn joined_by(&mut self, v: &mut Visitor, c: Card, now: u64) -> bool {
        if v.mate.is_some() || self.home_over("join", v.from, 600, 60, now) {
            v.link.close(super::SLOWLY);
            return false;
        }
        let ip = v.at.ip().to_canonical();
        let seen = (ip != std::net::IpAddr::from([0, 0, 0, 0]) && c.port >= 1024)
            .then(|| std::net::SocketAddr::from((ip, c.port)).to_string());
        let there = match &c.address[..] {
            "" if !self.relay => seen,
            "" => None,
            a => Some(a.to_owned()),
        };
        v.peer = Some(Peer {
            key: None,
            run: 0,
            name: String::new(),
            called: None,
            since: now,
            far: (now, 0),
        });
        // (Our card first: it has to know who we are even if we hang up.)
        let typed = (self.links.calls.iter()).any(|l| l.typed && l.key == Some(c.key));
        let card = self.card(&*v.link, self.is_home(v.at), typed, now);
        v.link.send(true, Tell::Joined(card).encode());
        match self.met(v, c, now) {
            Ok(()) => {
                if let Some(a) = there {
                    self.links.hear_of(&a);
                    let key = v.peer.as_ref().and_then(|p| p.key);
                    if let Some(c) = self.call(&a) {
                        c.key = key;
                    }
                }
                true
            }
            Err(why) => {
                v.link.close(&why);
                false
            }
        }
    }

    /// Who the other one is. `Err`: no line with him, and why.
    fn met(&mut self, v: &mut Visitor, c: Card, now: u64) -> Result<(), String> {
        let connection = v.link.connection().unwrap_or_default();
        if !proven_directory(&c.key, &connection, &c.proof) {
            return Err("That directory couldn't prove who it is.".into());
        }
        let called = v.peer.as_ref().and_then(|p| p.called.clone());
        if c.key == self.key.id() {
            if c.run == self.links.run {
                if let Some(call) = called.as_ref().and_then(|a| self.call(a)) {
                    call.wait = OURSELVES;
                }
                return Err("That address is this directory itself.".into());
            }
            // The folder was copied: two can't be the same one. Which of
            // them is the copy only their owner knows.
            if self.links.copied.replace(now).is_none() {
                self.log
                    .push("another directory has a copy of this one's folder".into());
            }
            return Err(COPIED.into());
        }
        if self.watch.is_dropped(&c.key) {
            self.show_it_out(v, &c.key);
            return Err(super::watch::TWO_FACED.into());
        }
        // Two lines between the same two: that of the smaller key stays.
        let ours = self.key.id();
        let old = self.visitors.iter_mut().find(|x| {
            let p = x.peer.as_ref().filter(|p| p.key == Some(c.key));
            p.is_some_and(|p| p.run == c.run)
        });
        let good = |we_called: bool| we_called == (ours < c.key);
        if let Some(o) = old {
            let was = o.peer.as_ref().is_some_and(Peer::we_called);
            if good(was) || !good(called.is_some()) {
                if let Some(call) = called.as_ref().and_then(|a| self.call(a)) {
                    (call.key, call.name, call.reached) = (Some(c.key), c.name, true);
                    call.why.clear();
                    call.wait = AGAIN;
                }
                return Err(String::new());
            }
            o.link.close("");
            o.heard = 0;
        }
        let typed = |a: &String| {
            let c = self.links.calls.iter().find(|c| c.address == *a);
            c.is_some_and(|c| c.typed)
        };
        let by_key = |c2: &Call| c2.typed && c2.key == Some(c.key);
        let chosen = called.as_ref().is_some_and(typed) || self.links.calls.iter().any(by_key);
        if let Err(why) = self.meet_network(&c, chosen) {
            if let Some(call) = called.as_ref().and_then(|a| self.call(a)) {
                (call.key, call.name) = (Some(c.key), c.name);
            }
            return Err(why);
        }
        let word = match chosen {
            true => Word::Good {
                from: self.links.off.0,
                to: self.links.off.1,
            },
            false => Word::None,
        };
        if chosen {
            let apart = now as i64 - c.time as i64;
            self.links.slow.retain(|s| s.0 != c.key);
            self.links.slow.push((c.key, apart));
        }
        self.people.near.insert(c.key, if chosen { 2 } else { 1 });
        // We are new: our pilots are of his group.
        if chosen && self.people.is_empty() && self.mark != c.mark {
            self.mark = c.mark;
            veil::write(&self.dir.join("which.bin"), Lock::default(), &c.mark)?;
        }
        for (mark, bytes, sig) in c.lodges {
            self.learn_lodge((mark, bytes, sig), chosen);
        }
        for a in &c.known {
            self.links.hear_of(a);
        }
        if let Some(call) = called.as_ref().and_then(|a| self.call(a)) {
            (call.key, call.name, call.reached) = (Some(c.key), c.name.clone(), true);
            (call.wait, call.again) = (AGAIN, 0);
            call.why.clear();
        }
        self.links.save();
        v.mate = Some(Mate::new(word, Kind::Equals));
        v.peer = Some(Peer {
            key: Some(c.key),
            run: c.run,
            name: c.name.clone(),
            called,
            since: now,
            far: (now, 0),
        });
        self.show_papers(v);
        // (He is to know who is here.)
        self.board.announce(now);
        self.log.push(format!(
            "linked with the directory \"{}\"",
            plain(&c.name, 40)
        ));
        Ok(())
    }

    /// The line ends, or never stood.
    pub(super) fn closed(&mut self, v: &Visitor, why: &str) {
        let Some(a) = v.peer.as_ref().and_then(|p| p.called.clone()) else {
            return;
        };
        if let Some(c) = self.call(&a) {
            why.clone_into(&mut c.why);
        }
    }

    pub(super) fn link_ended(&mut self, number: u64, now: u64) {
        let gone = self.far.all.iter().filter(|w| w.1.line == number);
        for id in gone.map(|w| *w.0).collect::<Vec<_>>() {
            self.board.lost_far(&id);
        }
        for n in &mut self.naming {
            n.waits.remove(&number);
        }
        // (What nobody is there to say counts no more.)
        let here: Vec<Id> = (self.visitors.iter())
            .filter_map(|v| v.peer.as_ref()?.key)
            .collect();
        // (A test's own stays.)
        let test = |k: &Id| cfg!(test) && *k == [1; 32];
        self.links
            .slow
            .retain(|s| here.contains(&s.0) || test(&s.0));
        self.people
            .near
            .retain(|k, near| *near > 1 || here.contains(k));
        let live: Vec<String> = (self.visitors.iter())
            .filter_map(|v| v.peer.as_ref()?.called.clone())
            .collect();
        for c in &mut self.links.calls {
            // (The one that just went.)
            if !live.contains(&c.address) && c.again <= now {
                let why = match &c.why[..] {
                    "" => "It doesn't answer.".to_owned(),
                    w => w.to_owned(),
                };
                c.failed(&why, now);
            }
        }
    }

    /// Again after a moment, as long as it doesn't answer: the line to it may just
    /// be coming.
    pub(super) fn ask_leader(&mut self, n: &mut Naming, now: u64) {
        if now < n.again {
            return;
        }
        n.again = now + 2;
        if let Ok(Some(leader)) = self.names_come_from(now) {
            let b = Body::MayName {
                number: n.number,
                pilot: n.steps[0].signed.pilot,
                name: n.name.clone(),
            };
            self.board.to_far.push((Some(leader), b));
        }
    }

    /// Does any of the others know this name, or gives it out just now?
    pub(super) fn ask_for_name(&mut self, n: &mut Naming, now: u64) {
        let id = n.steps[0].signed.pilot;
        self.links.asks = self.links.asks.wrapping_add(1);
        n.number = self.links.asks;
        n.until = now + NAMES;
        match self.names_come_from(now) {
            Ok(None) => {}
            // (It knows all names, and those it promised just now.)
            Ok(Some(_)) => {
                (n.until, n.asks_leader) = (now + LEADER, true);
                self.ask_leader(n, now);
                return;
            }
            Err(why) => {
                (n.until, n.refused) = (now, Some(why));
                return;
            }
        }
        for v in &mut self.visitors {
            let peer = v.peer.is_some();
            if let Some(m) = v.mate.as_mut().filter(|_| peer) {
                m.ask(n.number, &n.name, id);
                n.waits.insert(v.number);
            }
        }
    }

    /// Its owner says that this folder is the copy: it becomes a directory of
    /// its own, with the same pilots.
    pub fn is_the_copy(&mut self) -> Result<(), String> {
        // (Written first: whatever happens, there is a whole key.)
        let at = self.dir.join("book.key");
        let old = self.dir.join("book.before.key");
        let fail = |e: std::io::Error| e.to_string();
        std::fs::rename(&at, &old).map_err(fail)?;
        match Key::at(&at) {
            Ok(k) => self.key = k,
            Err(e) => {
                std::fs::rename(&old, &at).map_err(fail)?;
                return Err(e);
            }
        }
        self.people.near.insert(self.key.id(), 3);
        self.links.copied = None;
        self.cluster.start = 0;
        self.watch.begin_anew();
        for c in &mut self.links.calls {
            c.again = 0;
        }
        self.log
            .push("this folder is a copy: it has its own key now".into());
        Ok(())
    }

    /// Two lines between the same two, both begun at the same moment: that of
    /// the smaller key stays.
    pub(super) fn one_line_each(&mut self) {
        let ours = self.key.id();
        let mut seen: HashMap<Id, (usize, bool)> = HashMap::new();
        let mut close = Vec::new();
        for (i, v) in self.visitors.iter().enumerate() {
            let Some((p, k)) = v.peer.as_ref().and_then(|p| Some((p, p.key?))) else {
                continue;
            };
            let good = p.we_called() == (ours < k);
            match seen.get(&k) {
                Some((_, true)) => close.push(i),
                Some((j, false)) if good => {
                    close.push(*j);
                    seen.insert(k, (i, good));
                }
                Some(_) => close.push(i),
                None => {
                    seen.insert(k, (i, good));
                }
            }
        }
        for i in close {
            self.visitors[i].link.close("");
            self.visitors[i].heard = 0;
        }
    }

    /// What the board has for other directories leaves.
    pub(super) fn see_to_far(&mut self) {
        for (to, b) in std::mem::take(&mut self.board.to_far) {
            self.far.number += 1;
            let f = Far::new(&self.key, to, self.far.number, &b);
            self.pass_on(&f, 0);
        }
    }

    /// To its goal, or to everybody but where it came from.
    pub(super) fn pass_on(&mut self, f: &Far, from: u64) {
        // (Nothing came from there yet, or that line is gone: by all of them.)
        let way = f.to.and_then(|to| self.far.all.get(&to)).map(|w| w.line);
        let way = way.filter(|w| {
            self.visitors
                .iter()
                .any(|v| v.number == *w && v.peer.is_some())
        });
        for v in &mut self.visitors {
            let goes = match way {
                Some(w) => v.number == w,
                None => v.number != from,
            };
            if let (true, Some(_), Some(m)) = (goes, &v.peer, &mut v.mate) {
                m.far(f.encode());
            }
        }
    }

    /// From other directories. (While all are being served.)
    fn hear_far(&mut self, v: &mut Visitor, mut all: Vec<Vec<u8>>, now: u64) {
        let (me, line) = (self.key.id(), v.number);
        let Some(p) = &mut v.peer else { return };
        if now >= p.far.0 + 10 || now < p.far.0 {
            p.far = (now, 0);
        }
        all.truncate(MOST_FAR.saturating_sub(p.far.1) as usize);
        p.far.1 += all.len() as u32;
        for f in all.iter().filter_map(|b| Far::decode(b)) {
            // (Its own hand is looked at before it changes anything.)
            if f.origin == me {
                continue;
            }
            if self.watch.is_dropped(&f.origin) {
                continue;
            }
            let Some(body) = f.body() else { continue };
            // (Before those are left out that came already: two with one number is
            // what a cheat would send.)
            match &body {
                Body::Sum(s) => self.hear_sum(&f, s, now),
                Body::Proof(a, b) => {
                    // (It goes on in our own hand, if it was news.)
                    self.convict((a.clone(), b.clone()));
                    continue;
                }
                Body::Heard(_) => {
                    // (Also long after it was said.)
                    if self.hear_life(&f) {
                        self.passing.push((f, line));
                    }
                    continue;
                }
                _ => {}
            }
            if !self.far.is_new(&f, line, now) {
                continue;
            }
            if f.to.is_none_or(|t| t == me) && !self.hear_leading(f.origin, &body, now) {
                let b = Books {
                    people: &self.people,
                    key: me,
                };
                self.board.hear_far(f.origin, body, &b, now);
            }
            if f.to != Some(me) {
                self.passing.push((f, line));
            }
        }
    }

    /// Questions about names from the other end, and answers.
    pub(super) fn about_names(&mut self, v: &mut Visitor, now: u64) {
        let Some(m) = &mut v.mate else { return };
        let far = std::mem::take(&mut m.far);
        self.hear_far(v, far, now);
        self.hear_network(v);
        let Some(m) = &mut v.mate else { return };
        let chosen = m.is_chosen();
        let lodges = match v.peer {
            Some(_) => std::mem::take(&mut m.lodges),
            None => {
                self.learn_from_copy(&mut m.lodges);
                Vec::new()
            }
        };
        for (number, name, id) in std::mem::take(&mut m.asks) {
            let known = self
                .people
                .named(&name)
                .filter(|x| *x != id && !self.people.released.contains(x));
            // (Two at the same moment: the smaller number has it.)
            let soon = self.naming.iter().find(|n| {
                let other = n.steps[0].signed.pilot;
                low(&n.name) == low(&name) && other < id
            });
            let proof = match (known, soon) {
                (Some(x), _) => self.people.proof_of_name(&x, &name),
                (None, Some(n)) => {
                    let t = Told {
                        mark: n.mark,
                        work: n.work,
                        steps: n.steps[..1].to_vec(),
                        seen: None,
                    };
                    t.write(net::msg::W(Vec::new())).0
                }
                (None, None) => Vec::new(),
            };
            m.answer(number, proof);
        }
        let answers = std::mem::take(&mut m.answers);
        for (mark, bytes, sig) in lodges {
            self.learn_lodge((mark, bytes, sig), chosen);
        }
        for (number, proof) in answers {
            let Some(i) = self.naming.iter().position(|n| n.number == number) else {
                continue;
            };
            // (Only a word would let anybody keep all new pilots out.)
            if !self.naming[i].waits.remove(&v.number)
                || proof.is_empty()
                || !has_name(&proof, &self.naming[i].name, now)
            {
                continue;
            }
            let n = self.naming.remove(i);
            let no = Tell::No(crate::book::NAME_TAKEN.into());
            // (While all are being served, he isn't in the list.)
            self.late.push((n.visitor, no));
        }
    }
}
