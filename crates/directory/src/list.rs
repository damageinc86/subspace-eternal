//! The list itself: who is on it, who may see what, and who isn't believed.

use accounts::desk::Desk;
use accounts::say::{is_ours, Tell};
use net::cert::Fingerprint;
use net::directory::{
    held, question, speaks, Answer, Ask, Card, Listed, State, Token, PAGE, SPEAKS,
};
use net::link::{Acceptor, Link, LinkEvent, Nobody};
use net::quic::{connect_to, is_outside, one_home, Reach, Target};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};

/// Zones in all, and from one address.
const MOST_ZONES: usize = 1000;
const FROM_ONE: usize = 20;
/// Zones looked for at the same time.
const CHECKS: usize = 30;
/// Times are in milliseconds. To say something after connecting:
const PATIENCE: u64 = 15_000;
/// A game that looks at the list asks again well within this.
const LOOKING: u64 = 60_000;
/// Without a sign of life (three missed).
const GONE: u64 = 180_000;
const CHECK: u64 = 12_000;
/// Until a failed one is looked for again; the longest wait.
const RETRY: u64 = 20_000;
const LONGEST: u64 = 600_000;
/// Whether it can still be reached.
const RECHECK: u64 = 600_000;
/// In one minute from one home: looks for its zones, and lines in the log.
const MOST_LOOKS: u32 = 30;
const MOST_LINES: u32 = 20;
/// So many bytes wait for somebody who doesn't take them: he goes.
const STUCK: usize = 1 << 20;
/// Messages from one of them in ten seconds.
const MOST_MESSAGES: u32 = 40;

const CLOSED: &str = "Players can't reach your zone from the internet. Its port is probably \
                      closed on your router: press [How?] on the Zone page.";

/// To who asks a pilot database for zones.
pub const NO_ZONES: &str = "This is a pilot database. It has no list of zones: type the address \
                            of a directory.";
/// To who asks a directory that knows none.
pub const NO_PILOTS: &str = "This directory has no pilot database.";

struct Check {
    link: Box<dyn Link>,
    until: u64,
}

struct Zone {
    from: SocketAddr,
    port: u16,
    fingerprint: Fingerprint,
    /// Given by its owner; none: where it connects from.
    address: Option<Target>,
    card: Card,
    token: Token,
    state: State,
    check: Option<Check>,
    /// When to look for it (again), and how long to wait after that.
    due: u64,
    wait: u64,
    /// Listed, but not found the last time.
    missed: bool,
}

enum Kind {
    New,
    Game,
    Zone(Box<Zone>),
}

struct Visitor {
    link: Box<dyn Link>,
    from: SocketAddr,
    heard: u64,
    /// Messages since then.
    count: (u64, u32),
    kind: Kind,
    /// When he got the list last.
    listed: Option<u64>,
    /// Another connection took his place.
    over: bool,
}

/// What came from one home within a minute.
#[derive(Clone, Copy, Default)]
struct Home {
    since: u64,
    looks: u32,
    lines: u32,
}

/// A zone as the directory's owner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub card: Card,
    pub fingerprint: Fingerprint,
    pub state: State,
    /// Where players are sent.
    pub address: String,
}

type Connect = Box<dyn Fn(Target, Fingerprint, Reach) -> Result<Box<dyn Link>, String> + Send>;

/// Who answers for pilots here.
pub enum Keeper {
    Off,
    Here(Box<Desk>),
    /// Another directory's database.
    At(String),
}

impl Keeper {
    pub fn tick(&mut self, mails: bool) {
        if let Keeper::Here(d) = self {
            d.mails = mails;
            d.tick(accounts::pilot::unix());
        }
    }

    fn is_quiet(&self) -> bool {
        match self {
            Keeper::Here(d) => d.is_quiet(),
            _ => true,
        }
    }

    pub fn shown(&self) -> Option<accounts::desk::Shown> {
        match self {
            Keeper::Here(d) => Some(d.shown(accounts::pilot::unix())),
            _ => None,
        }
    }

    /// How it is with the network of directories.
    fn health(&self) -> Option<net::directory::Health> {
        match self {
            Keeper::Here(d) => d.network(accounts::pilot::unix()).map(|n| n.health),
            _ => None,
        }
    }

    /// Pilots whose name begins so.
    pub fn names(&self, start: &str) -> Vec<String> {
        let Keeper::Here(d) = self else {
            return Vec::new();
        };
        let all = d.people.names_like(start, 50).into_iter();
        all.filter_map(|id| d.people.shown(&id)).collect()
    }

    pub fn take_log(&mut self, log: &mut Vec<String>) {
        if let Keeper::Here(d) = self {
            let new = d.log.drain(..).map(|l| match l.strip_prefix("ERROR ") {
                Some(l) => format!("ERROR pilots: {l}"),
                None => format!("pilots: {l}"),
            });
            log.extend(new);
        }
    }

    pub fn shut_down(&mut self) {
        if let Keeper::Here(d) = self {
            d.shut_down("This directory was shut down.");
        }
    }
}

pub struct List {
    pub pilots: Keeper,
    /// It lists zones; else it is here for pilots only.
    pub lists: bool,
    outside: Box<dyn Acceptor>,
    fingerprint: Fingerprint,
    pub name: String,
    visitors: Vec<Visitor>,
    connect: Connect,
    /// Everybody comes to us by way of a relay: nobody's address is known.
    pub relay: bool,
    homes: HashMap<IpAddr, Home>,
    /// Told something, and so many ticks until we forget them.
    leaving: Vec<(Box<dyn Link>, u32)>,
    pub log: Vec<String>,
}

/// Where he is, for somebody at home; to others a home's address is useless
/// and tells about it.
fn at_home(a: IpAddr) -> bool {
    !is_outside(a)
}

impl Zone {
    /// Where the directory itself looks for it, and players go.
    fn target(&self) -> Target {
        match &self.address {
            Some(a) => a.clone(),
            None => Target::At((self.from.ip().to_canonical(), self.port).into()),
        }
    }

    /// Where `asker` is sent: empty for "where you found the directory".
    fn for_asker(&self, asker: IpAddr) -> (String, u16) {
        if let Some(a) = &self.address {
            return (a.text(), a.port());
        }
        let ip = self.from.ip().to_canonical();
        if ip.is_loopback() || at_home(ip) && !at_home(asker) {
            return (String::new(), self.port);
        }
        (SocketAddr::from((ip, self.port)).to_string(), self.port)
    }
}

impl List {
    pub fn new(outside: Box<dyn Acceptor>, fingerprint: Fingerprint, name: &str) -> List {
        List {
            pilots: Keeper::Off,
            lists: true,
            outside,
            fingerprint,
            name: name.to_owned(),
            visitors: Vec::new(),
            connect: Box::new(|to, f, reach| Ok(Box::new(connect_to(to, Some(f), reach)?))),
            relay: false,
            homes: HashMap::new(),
            leaving: Vec::new(),
            log: Vec::new(),
        }
    }

    fn home(&mut self, a: IpAddr, now: u64) -> &mut Home {
        let h = self.homes.entry(one_home(a)).or_default();
        if now.saturating_sub(h.since) >= 60_000 {
            *h = Home {
                since: now,
                ..Default::default()
            };
        }
        h
    }

    /// (Nobody can fill the log.)
    fn note(&mut self, from: IpAddr, now: u64, line: String) {
        let h = self.home(from, now);
        h.lines += 1;
        if h.lines <= MOST_LINES {
            self.log.push(line);
        }
    }

    fn zones(&self) -> impl Iterator<Item = &Zone> {
        self.visitors.iter().filter_map(|v| match &v.kind {
            Kind::Zone(z) => Some(&**z),
            _ => None,
        })
    }

    pub fn games(&self) -> usize {
        let looks = |v: &&Visitor| matches!(v.kind, Kind::Game);
        self.visitors.iter().filter(looks).count()
    }

    pub fn infos(&self) -> Vec<Info> {
        let mut all: Vec<Info> = self
            .zones()
            .map(|z| Info {
                card: z.card.clone(),
                fingerprint: z.fingerprint,
                state: z.state.clone(),
                address: z.target().text(),
            })
            .collect();
        all.sort_by_key(|i| (i.card.name.to_lowercase(), i.fingerprint));
        all
    }

    /// Nobody is connected.
    pub fn is_quiet(&self) -> bool {
        self.visitors.is_empty() && self.leaving.is_empty() && self.pilots.is_quiet()
    }

    pub fn tick(&mut self, now: u64) {
        self.leaving.retain_mut(|(l, left)| {
            *left -= 1;
            *left > 0 && !matches!(l.poll(), Some(LinkEvent::Closed(_)))
        });
        while let Some(link) = self.outside.accept() {
            // (Only the network's own links know it; else nobody's address.)
            let from = link.from().unwrap_or(([0, 0, 0, 0], 0).into());
            self.visitors.push(Visitor {
                link,
                from,
                heard: now,
                count: (now, 0),
                kind: Kind::New,
                listed: None,
                over: false,
            });
        }
        for i in (0..self.visitors.len()).rev() {
            if let Err(why) = self.hear(i, now) {
                let mut v = self.visitors.swap_remove(i);
                v.link.close(&why);
                if let Kind::Zone(z) = v.kind {
                    let line = format!(
                        "zone \"{}\" is gone{}",
                        z.card.name,
                        if why.is_empty() {
                            String::new()
                        } else {
                            format!(": {why}")
                        }
                    );
                    self.note(v.from.ip(), now, line);
                }
            }
        }
        for i in 0..self.visitors.len() {
            self.look_for(i, now);
        }
        if self.homes.len() > 5000 {
            self.homes
                .retain(|_, h| now.saturating_sub(h.since) < 60_000);
        }
    }

    /// `Err`: he goes, and what he is told.
    fn hear(&mut self, i: usize, now: u64) -> Result<(), String> {
        loop {
            let v = &mut self.visitors[i];
            if v.over || v.link.queued() > STUCK {
                return Err(String::new());
            }
            let patience = match v.kind {
                Kind::New => PATIENCE,
                Kind::Game => LOOKING,
                Kind::Zone(_) => GONE,
            };
            let m = match v.link.poll() {
                None if now.saturating_sub(v.heard) < patience => return Ok(()),
                None | Some(LinkEvent::Closed(_)) => return Err(String::new()),
                Some(LinkEvent::Message(m)) => m,
            };
            v.heard = now;
            if now.saturating_sub(v.count.0) >= 10_000 {
                v.count = (now, 0);
            }
            v.count.1 += 1;
            if v.count.1 > MOST_MESSAGES {
                return Err("Too many messages.".into());
            }
            if is_ours(&m) && matches!(v.kind, Kind::New) {
                let link = std::mem::replace(&mut v.link, Box::new(Nobody));
                self.about_pilots(link, self.visitors[i].from, &m);
                return Err(String::new());
            }
            if speaks(&m).is_some_and(|n| n != SPEAKS) {
                return Err(
                    "This directory has another version than you: one of you needs a newer \
                            build of Subspace Eternal."
                        .into(),
                );
            }
            if !self.lists {
                return Err(NO_ZONES.into());
            }
            match (Ask::decode(&m), &mut v.kind) {
                (Some(Ask::List), Kind::New | Kind::Game) => {
                    v.kind = Kind::Game;
                    // (No more often than anybody could look.)
                    if v.listed.is_none_or(|t| now.saturating_sub(t) >= 1000) {
                        v.listed = Some(now);
                        self.show(i);
                    }
                }
                (Some(Ask::Card(c)), Kind::Zone(z)) => {
                    z.card = c;
                    if z.card.name.is_empty() {
                        z.card.name = "?".into();
                    }
                }
                (
                    Some(Ask::Announce {
                        port,
                        fingerprint,
                        address,
                        card,
                    }),
                    Kind::New,
                ) => self.announced(i, (port, fingerprint), &address, card, now)?,
                _ => return Err("That didn't look like this game.".into()),
            }
        }
    }

    /// He is here for the pilots, not for the list.
    fn about_pilots(&mut self, mut link: Box<dyn Link>, from: SocketAddr, m: &[u8]) {
        match &mut self.pilots {
            Keeper::Off => link.close(NO_PILOTS),
            Keeper::At(a) => link.send(true, Tell::Elsewhere(a.clone()).encode()),
            Keeper::Here(d) => {
                d.relay = self.relay;
                return d.meet(link, from, m, accounts::pilot::unix());
            }
        }
        // (He closes it once he has read that.)
        self.leaving.push((link, 500));
    }

    fn announced(
        &mut self,
        i: usize,
        (port, fingerprint): (u16, Fingerprint),
        address: &str,
        mut card: Card,
        now: u64,
    ) -> Result<(), String> {
        if self.relay && address.is_empty() {
            return Err(
                "This directory is behind a relay, so it can't see where your zone is. \
                        Set \"Address players use\" on the Zone page."
                    .into(),
            );
        }
        let from = self.visitors[i].from;
        let shared = self.relay && from.ip().to_canonical().is_loopback();
        let home = one_home(from.ip());
        let same = (self.zones().filter(|z| one_home(z.from.ip()) == home)).count();
        if !shared && same >= FROM_ONE || self.zones().count() >= MOST_ZONES {
            return Err("This directory is full.".into());
        }
        let address = match address {
            "" => None,
            a => Some(Target::read(a, port)?),
        };
        if port < 1024 || address.as_ref().is_some_and(|a| a.port() < 1024) {
            return Err("A zone's port is 1024 or higher.".into());
        }
        if card.name.is_empty() {
            card.name = "?".into();
        }
        let token = net::player::random()?;
        let v = &mut self.visitors[i];
        v.link.send(true, Answer::Token(token).encode());
        v.link.send(true, Answer::State(State::Checking).encode());
        let line = format!(
            "zone \"{}\" wants to be listed ({} players, version {})",
            card.name, card.players, card.version
        );
        v.kind = Kind::Zone(Box::new(Zone {
            from,
            port,
            fingerprint,
            address,
            card,
            token,
            state: State::Checking,
            check: None,
            // (It has to get the token first.)
            due: now + 200,
            wait: RETRY,
            missed: false,
        }));
        self.note(from.ip(), now, line);
        Ok(())
    }

    /// Is the zone where it says?
    fn look_for(&mut self, i: usize, now: u64) {
        let busy = self.zones().filter(|z| z.check.is_some()).count();
        let ours = self.fingerprint;
        let from = self.visitors[i].from.ip();
        let shared = self.relay && from.to_canonical().is_loopback();
        let starts =
            matches!(&self.visitors[i].kind, Kind::Zone(z) if z.check.is_none() && now >= z.due);
        let tired = starts && busy < CHECKS && {
            let h = self.home(from, now);
            h.looks += 1;
            !shared && h.looks > MOST_LOOKS
        };
        let Kind::Zone(z) = &mut self.visitors[i].kind else {
            return;
        };
        let Some(c) = &mut z.check else {
            if now < z.due || busy >= CHECKS {
                return;
            }
            if tired {
                z.due = now + 10_000;
                return;
            }
            // A stranger's word must not lead us into our own home.
            let reach = match &z.address {
                Some(_) => Reach::Outside,
                None => Reach::Anywhere,
            };
            match (self.connect)(z.target(), z.fingerprint, reach) {
                Ok(mut link) => {
                    link.send(true, question(&z.token));
                    z.check = Some(Check {
                        link,
                        until: now + CHECK,
                    });
                }
                Err(e) => self.found(i, Err(e), now),
            }
            return;
        };
        let said = match c.link.poll() {
            Some(LinkEvent::Message(m)) if m == held(&z.token, &ours) => Ok(()),
            Some(LinkEvent::Message(_)) => {
                Err("Something else answers at that address than this zone.".into())
            }
            Some(LinkEvent::Closed(why)) => Err(why),
            None if now >= c.until => Err(String::new()),
            None => return,
        };
        c.link.close("");
        z.check = None;
        self.found(i, said, now);
    }

    fn found(&mut self, i: usize, said: Result<(), String>, now: u64) {
        let Kind::Zone(z) = &self.visitors[i].kind else {
            return;
        };
        // The same zone is here already, over another connection. If at the
        // same address it came back after a crash, and the old one is over.
        let (print, target) = (z.fingerprint, z.target());
        let mut twice = false;
        for (j, v) in self.visitors.iter_mut().enumerate() {
            let Kind::Zone(o) = &v.kind else { continue };
            if j != i && !v.over && o.fingerprint == print && o.state.is_listed() && said.is_ok() {
                v.over = o.target() == target;
                twice |= !v.over;
            }
        }
        let v = &mut self.visitors[i];
        let Kind::Zone(z) = &mut v.kind else { return };
        let was = z.state.clone();
        z.state = match said {
            Ok(()) if twice => State::No(
                "This zone is listed here already, from another place. It must run in one place \
                 only, or its records split."
                    .into(),
            ),
            Ok(()) if z.address.is_none() && at_home(z.from.ip()) => State::AtHome,
            Ok(()) => State::Listed,
            // One miss may be anything.
            Err(_) if was.is_listed() && !z.missed => {
                z.missed = true;
                (z.due, z.wait) = (now + RETRY, RETRY);
                return;
            }
            Err(why) if z.address.is_some() => State::No(format!(
                "Your zone doesn't answer at the address players use. {}",
                if why.starts_with("No answer") || why.is_empty() {
                    "Does the relay run, and does it pass UDP on to your zone's port?"
                } else {
                    &why
                }
            )),
            Err(why) if why.starts_with("Too many") => State::No(
                "Your zone is full, so the directory couldn't look at it. It tries again.".into(),
            ),
            Err(why) if why.starts_with("The network can't") => State::No(
                "The directory couldn't look for your zone just now. It tries again.".into(),
            ),
            Err(why) if why.starts_with("Something else") || why.starts_with("Another server") => {
                State::No(
                    "Another zone answers at your address and port. Is that port open to another \
                     computer?"
                        .into(),
                )
            }
            Err(_) => State::No(CLOSED.into()),
        };
        z.missed = false;
        if z.state.is_listed() {
            (z.due, z.wait) = (now + RECHECK, RETRY);
        } else {
            z.due = now + z.wait;
            z.wait = (z.wait * 2).min(LONGEST);
        }
        if z.state != was {
            v.link.send(true, Answer::State(z.state.clone()).encode());
            let how = match &z.state {
                State::No(why) => format!("not listed: {why}"),
                _ => "listed".into(),
            };
            let (line, from) = (format!("zone \"{}\" is {how}", z.card.name), v.from.ip());
            self.note(from, now, line);
        }
    }

    fn show(&mut self, i: usize) {
        let asker = self.visitors[i].from.ip();
        let mut all: Vec<Listed> = (self.zones())
            .filter(|z| !self.relay || z.address.is_some())
            .filter(|z| z.state.is_listed())
            .map(|z| {
                let (address, port) = z.for_asker(asker);
                Listed {
                    address,
                    port,
                    fingerprint: z.fingerprint,
                    card: z.card.clone(),
                }
            })
            .collect();
        all.sort_by_key(|z| {
            (
                std::cmp::Reverse(z.card.players),
                z.card.name.to_lowercase(),
            )
        });
        let health = self.pilots.health();
        let pages = all.len().div_ceil(PAGE).max(1);
        for p in 0..pages {
            let zones = all.iter().skip(p * PAGE).take(PAGE).cloned().collect();
            let m = Answer::Zones {
                directory: self.name.clone(),
                first: p == 0,
                last: p + 1 == pages,
                health,
                zones,
            };
            self.visitors[i].link.send(true, m.encode());
        }
    }

    pub fn shut_down(&mut self) {
        self.pilots.shut_down();
        for v in &mut self.visitors {
            v.link.close("This directory was shut down.");
        }
        self.visitors.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net::cert::Identity;
    use net::memory::{MemLink, Net};
    use std::sync::{Arc, Mutex};

    const OURS: Fingerprint = [9; 32];

    /// Links that know where they come from.
    struct From(Box<dyn Link>, SocketAddr);
    impl Link for From {
        fn send(&mut self, r: bool, d: Vec<u8>) {
            self.0.send(r, d);
        }
        fn poll(&mut self) -> Option<LinkEvent> {
            self.0.poll()
        }
        fn close(&mut self, why: &str) {
            self.0.close(why);
        }
        fn from(&self) -> Option<SocketAddr> {
            Some(self.1)
        }
    }

    struct Way(net::memory::MemAcceptor, Arc<Mutex<SocketAddr>>);
    impl Acceptor for Way {
        fn accept(&mut self) -> Option<Box<dyn Link>> {
            let l = self.0.accept()?;
            Some(Box::new(From(l, *self.1.lock().unwrap())))
        }
    }

    /// What stands at an address: a zone with these tokens, or a wall.
    type There = Arc<Mutex<Vec<(String, Fingerprint, Vec<(Token, Fingerprint)>)>>>;

    /// The far end of a check, played at once.
    struct Far(Option<LinkEvent>, There, usize);
    impl Link for Far {
        fn send(&mut self, _: bool, d: Vec<u8>) {
            let t = net::directory::read_question(&d).unwrap();
            let all = self.1.lock().unwrap();
            let has = all[self.2].2.iter().find(|h| h.0 == t);
            let answer = has.map_or([0; 32], |h| held(&t, &h.1));
            self.0 = Some(LinkEvent::Message(answer.to_vec()));
        }
        fn poll(&mut self) -> Option<LinkEvent> {
            self.0.take()
        }
        fn close(&mut self, _: &str) {}
    }

    struct Test {
        net: Net,
        from: Arc<Mutex<SocketAddr>>,
        there: There,
        tried: Arc<Mutex<Vec<(String, Reach)>>>,
        list: List,
        now: u64,
    }

    impl Test {
        fn new() -> Test {
            let net = Net::new(3, 0, 0, 0);
            let from = Arc::new(Mutex::new("203.0.113.1:5000".parse().unwrap()));
            let way = Way(net.acceptor(), from.clone());
            let mut list = List::new(Box::new(way), OURS, "Dave's");
            let (there, tried) = (There::default(), Arc::<Mutex<Vec<_>>>::default());
            let (t, tr) = (there.clone(), tried.clone());
            list.connect = Box::new(move |to, f, reach| {
                tr.lock().unwrap().push((to.text(), reach));
                let all = t.lock().unwrap();
                match all.iter().position(|x| x.0 == to.text()) {
                    Some(i) if all[i].1 == f => Ok(Box::new(Far(None, t.clone(), i))),
                    Some(_) => Err("Another server answered than the one in the list.".into()),
                    None => Err("No answer from the host.".into()),
                }
            });
            Test {
                net,
                from,
                there,
                tried,
                list,
                now: 0,
            }
        }

        fn run(&mut self, ms: u64) {
            for _ in 0..ms.div_ceil(100) {
                self.now += 100;
                self.net.advance();
                self.list.tick(self.now);
            }
        }

        fn come(&mut self, from: &str, m: &Ask) -> MemLink {
            *self.from.lock().unwrap() = from.parse().unwrap();
            let mut l = self.net.connect();
            l.send(true, m.encode());
            self.run(100);
            l
        }

        /// A zone at `at` announces itself and holds what it is given.
        fn zone(&mut self, name: &str, from: &str, at: &str, address: &str, f: u8) -> MemLink {
            self.there
                .lock()
                .unwrap()
                .push((at.into(), [f; 32], vec![]));
            let i = self.there.lock().unwrap().len() - 1;
            let mut l = self.come(from, &announce(name, address, f));
            let Some(Answer::Token(t)) = next(&mut l) else {
                panic!("no token")
            };
            self.there.lock().unwrap()[i].2.push((t, OURS));
            self.run(500);
            l
        }

        fn seen(&mut self, from: &str) -> Vec<(String, String, u16)> {
            let mut l = self.come(from, &Ask::List);
            let Some(Answer::Zones { zones, .. }) = next(&mut l) else {
                panic!("no list")
            };
            let all = zones.into_iter();
            all.map(|z| (z.card.name, z.address, z.port)).collect()
        }
    }

    fn card(name: &str) -> Card {
        Card {
            name: name.into(),
            players: 3,
            ..Default::default()
        }
    }

    fn announce(name: &str, address: &str, f: u8) -> Ask {
        Ask::Announce {
            port: 7650,
            fingerprint: [f; 32],
            address: address.into(),
            card: card(name),
        }
    }

    fn next(l: &mut MemLink) -> Option<Answer> {
        match l.poll()? {
            LinkEvent::Message(m) => Some(Answer::decode(&m).unwrap()),
            LinkEvent::Closed(w) => panic!("closed: {w}"),
        }
    }

    fn last(l: &mut MemLink) -> State {
        let mut s = State::Connecting;
        while let Some(a) = next(l) {
            if let Answer::State(n) = a {
                s = n;
            }
        }
        s
    }

    fn end(l: &mut MemLink) -> Option<String> {
        while let Some(e) = l.poll() {
            if let LinkEvent::Closed(w) = e {
                return Some(w);
            }
        }
        None
    }

    const OUT: &str = "198.51.100.9:1234";
    const HOME: &str = "192.168.1.5:1234";

    #[test]
    fn a_zone_that_answers_is_listed_until_it_goes() {
        let mut t = Test::new();
        let mut z = t.zone("Night", "203.0.113.1:5000", "203.0.113.1:7650", "", 1);
        assert_eq!(last(&mut z), State::Listed);
        let night = ("Night".to_owned(), "203.0.113.1:7650".to_owned(), 7650);
        for asker in [OUT, HOME] {
            assert_eq!(t.seen(asker), std::slice::from_ref(&night));
        }
        // What it says of itself later counts.
        z.send(true, Ask::Card(card("Day")).encode());
        t.run(100);
        assert_eq!(t.seen(OUT)[0].0, "Day");
        z.close("");
        t.run(100);
        assert!(t.seen(OUT).is_empty());
        // One that says nothing more goes after three minutes.
        let _silent = t.zone("Quiet", "203.0.113.2:5000", "203.0.113.2:7650", "", 2);
        t.run(GONE - 5000);
        assert_eq!(t.seen(OUT).len(), 1);
        t.run(6000);
        assert!(t.seen(OUT).is_empty());
    }

    #[test]
    fn nobody_can_invent_or_take_a_zone() {
        let mut t = Test::new();
        // The port is closed.
        let mut z = t.come("203.0.113.1:5000", &announce("Shut", "", 1));
        t.run(500);
        assert!(matches!(last(&mut z), State::No(w) if w.contains("closed on your router")));
        // Somebody else's zone: it never got the token.
        let _real = t.zone("Real", "203.0.113.5:1", "203.0.113.5:7650", "", 5);
        let mut thief = t.come("203.0.113.6:1", &announce("Fake", "203.0.113.5:7650", 5));
        t.run(500);
        assert!(matches!(last(&mut thief), State::No(_)));
        // The token reached it by way of a dishonest directory.
        let mut thief = t.come("203.0.113.6:1", &announce("Fake", "203.0.113.5:7650", 5));
        let Some(Answer::Token(token)) = next(&mut thief) else {
            panic!()
        };
        t.there.lock().unwrap()[0].2.push((token, [66; 32]));
        t.run(500);
        assert!(matches!(last(&mut thief), State::No(_)));
        // Another server is at the address.
        let mut z = t.come("203.0.113.5:2", &announce("Other", "", 6));
        t.run(500);
        assert!(matches!(last(&mut z), State::No(w) if w.contains("Another zone")));
        assert_eq!(t.seen(OUT).len(), 1);
        assert_eq!(t.seen(OUT)[0].0, "Real");
    }

    /// (Owner, 2026-12-25: who gives another address doesn't show his own.)
    #[test]
    fn a_relays_address_is_listed_and_never_the_real_one() {
        let mut t = Test::new();
        let relay = "a.ply.gg:41000";
        let mut z = t.zone("Night", "203.0.113.1:5000", relay, relay, 1);
        assert_eq!(last(&mut z), State::Listed);
        for asker in [OUT, HOME] {
            assert_eq!(t.seen(asker), [("Night".into(), relay.into(), 41000)]);
        }
        assert_eq!(t.tried.lock().unwrap()[0], (relay.into(), Reach::Outside));
        // The relay stops: not listed after the second miss, and the real
        // address isn't shown instead.
        t.there.lock().unwrap().clear();
        for i in 0..6 {
            t.run(RECHECK / 5);
            z.send(true, Ask::Card(card("Night")).encode());
            t.run(100);
            let _ = i;
        }
        assert!(matches!(last(&mut z), State::No(w) if w.contains("relay")));
        assert!(t.seen(OUT).is_empty());
        let tried = t.tried.lock().unwrap().clone();
        assert!(tried.iter().all(|x| x.0 == relay), "{tried:?}");
    }

    #[test]
    fn a_zone_in_the_same_home() {
        let mut t = Test::new();
        let mut z = t.zone("Lan", "192.168.1.30:5", "192.168.1.30:7650", "", 1);
        assert_eq!(last(&mut z), State::AtHome);
        let mut z = t.zone("Own", "127.0.0.1:5", "127.0.0.1:7650", "", 2);
        assert_eq!(last(&mut z), State::AtHome);
        // Outside nobody is told of the home's addresses.
        let mut out = t.seen(OUT);
        out.sort();
        assert_eq!(
            out,
            [
                ("Lan".into(), String::new(), 7650),
                ("Own".into(), String::new(), 7650)
            ]
        );
        let mut home = t.seen(HOME);
        home.sort();
        assert_eq!(home[0].1, "192.168.1.30:7650");
        assert_eq!(home[1].1, "");
    }

    #[test]
    fn the_same_zone_twice_and_too_many() {
        let mut t = Test::new();
        let mut a = t.zone("Night", "203.0.113.1:5", "203.0.113.1:7650", "", 1);
        let mut b = t.zone("Night", "203.0.113.2:5", "203.0.113.2:7650", "", 1);
        assert_eq!(last(&mut a), State::Listed);
        assert!(matches!(last(&mut b), State::No(w) if w.contains("one place only")));
        // The first is gone: the other's turn, without asking.
        a.close("");
        t.run(RETRY);
        assert_eq!(last(&mut b), State::Listed);
        let mut all: Vec<_> = (0..30)
            .map(|i| t.come("203.0.113.9:5", &announce("Many", "", 100 + i)))
            .collect();
        let full = all
            .iter_mut()
            .filter_map(end)
            .filter(|w| w.contains("full"));
        assert_eq!(full.count(), 30 - FROM_ONE);
    }

    /// Back after a crash, before the old connection is given up.
    #[test]
    fn a_zone_that_comes_back_takes_its_own_place() {
        let mut t = Test::new();
        let mut a = t.zone("Night", "203.0.113.1:5", "203.0.113.1:7650", "", 1);
        assert_eq!(last(&mut a), State::Listed);
        // (The same address: the first entry answers for both.)
        let mut b = t.come("203.0.113.1:6", &announce("Night", "", 1));
        let Some(Answer::Token(token)) = next(&mut b) else {
            panic!()
        };
        t.there.lock().unwrap()[0].2.push((token, OURS));
        t.run(500);
        assert_eq!(last(&mut b), State::Listed);
        assert!(end(&mut a).is_some());
        assert_eq!(t.seen(OUT).len(), 1);
    }

    /// Behind a relay everybody seems to come from this very computer.
    #[test]
    fn behind_a_relay_no_address_is_guessed_or_told() {
        let mut t = Test::new();
        let _lan = t.zone("Lan", "192.168.1.30:5", "192.168.1.30:7650", "", 1);
        assert_eq!(t.seen("127.0.0.1:9").len(), 1);
        t.list.relay = true;
        assert!(t.seen("127.0.0.1:9").is_empty());
        let mut z = t.come("127.0.0.1:7", &announce("Night", "", 2));
        assert!(end(&mut z).unwrap().contains("behind a relay"));
        for i in 0..25u8 {
            let at = format!("z{i}.ply.gg:41000");
            let mut z = t.zone("Night", "127.0.0.1:7", &at, &at, 10 + i);
            assert_eq!(last(&mut z), State::Listed, "{i}");
            std::mem::forget(z);
        }
        assert_eq!(t.seen("127.0.0.1:9").len(), 25);
    }

    /// Coming and going all the time: few looks at others, and few lines.
    #[test]
    fn one_home_cant_wear_it_out() {
        let mut t = Test::new();
        for i in 0..150 {
            let at = format!("198.51.100.{}:7650", i);
            let mut z = t.come("203.0.113.1:5", &announce("Pest", &at, 1));
            t.run(200);
            z.close("");
        }
        assert!(t.now < 60_000, "{}", t.now);
        assert!(t.tried.lock().unwrap().len() <= MOST_LOOKS as usize);
        assert!(t.list.log.len() <= MOST_LINES as usize);
        let mut z = t.zone("Good", "203.0.113.2:5", "203.0.113.2:7650", "", 2);
        assert_eq!(last(&mut z), State::Listed);
    }

    #[test]
    fn floods_nonsense_and_the_silent_are_let_go() {
        let mut t = Test::new();
        let mut l = t.come(OUT, &Ask::List);
        for _ in 0..100 {
            l.send(true, Ask::List.encode());
        }
        t.run(100);
        assert!(end(&mut l).unwrap().contains("Too many"));
        let mut l = t.net.connect();
        l.send(true, vec![1, 2]);
        t.run(100);
        assert!(end(&mut l).unwrap().contains("look like"));
        let mut l = t.net.connect();
        l.send(true, vec![3, 200, 0]);
        t.run(100);
        assert!(end(&mut l).unwrap().contains("another version"));
        let mut l = t.net.connect();
        t.run(PATIENCE + 200);
        assert_eq!(end(&mut l), Some(String::new()));
        // A game that is a zone too, no.
        let mut l = t.come(OUT, &Ask::List);
        l.send(true, announce("Both", "", 3).encode());
        t.run(100);
        assert!(end(&mut l).is_some());
    }

    #[test]
    fn a_thousand_zones_come_in_pages() {
        let mut t = Test::new();
        for i in 0..150u32 {
            let ip = format!("203.0.{}.{}", 1 + i / 100, 1 + i % 100);
            let from = format!("{ip}:9");
            t.there
                .lock()
                .unwrap()
                .push((format!("{ip}:7650"), [i as u8; 32], vec![]));
            let mut l = t.come(&from, &announce(&format!("Z{i}"), "", i as u8));
            let Some(Answer::Token(tok)) = next(&mut l) else {
                panic!()
            };
            t.there.lock().unwrap()[i as usize].2.push((tok, OURS));
            std::mem::forget(l);
        }
        t.run(2000);
        let mut l = t.come(OUT, &Ask::List);
        let (mut n, mut pages) = (0, 0);
        while let Some(Answer::Zones {
            zones, first, last, ..
        }) = next(&mut l)
        {
            assert_eq!(first, pages == 0);
            pages += 1;
            n += zones.len();
            assert_eq!(last, n == 150);
        }
        assert_eq!((n, pages), (150, 3));
    }

    /// Everything for real: a public zone's own announcer, over the network.
    #[test]
    fn a_real_zone_over_the_network() {
        use server::listing::{Listed as Wanted, Listing};
        let dir = std::env::temp_dir().join(format!("sse-directory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let s = crate::Settings {
            port: 48950,
            ..Default::default()
        };
        let d = crate::start(&dir, &s).unwrap();
        assert!(crate::start(&dir, &s)
            .err()
            .unwrap()
            .contains("already running"));
        let id = Identity::make().unwrap();
        let mut outside = net::quic::Server::start(&id, 48960).unwrap();
        let wanted = Wanted {
            directories: vec![format!("127.0.0.1:{}", d.port())],
            ..Default::default()
        };
        let who = (outside.port(), id.fingerprint());
        let mut z = Listing::new(who, card("Night"), Box::new(|| 7), wanted);
        let mut doors: Vec<Box<dyn Link>> = Vec::new();
        let mut game = net::quic::connect(
            SocketAddr::from(([127, 0, 0, 1], d.port())),
            Some(d.fingerprint),
        )
        .unwrap();
        let began = std::time::Instant::now();
        let mut asked = 0;
        let got = loop {
            let ms = began.elapsed().as_millis() as u32;
            assert!(ms < 20_000, "{:?} {:?}", z.states(), d.take_log());
            z.tick(ms / 10);
            doors.extend(outside.accept());
            for l in &mut doors {
                if let Some(LinkEvent::Message(m)) = l.poll() {
                    let t = net::directory::read_question(&m).unwrap();
                    l.send(true, z.answer(&t).to_vec());
                }
            }
            if z.states()[0].1.is_listed() && ms > asked {
                asked = ms + 1100;
                game.send(true, Ask::List.encode());
            }
            if let Some(LinkEvent::Message(m)) = game.poll() {
                if let Some(Answer::Zones { zones, .. }) = Answer::decode(&m) {
                    if zones.first().is_some_and(|z| z.card.players == 7) {
                        break zones;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!((got[0].address.as_str(), got[0].port), ("", outside.port()));
        // (What is shown is put together anew once somebody looks.)
        while d.shown().zones.len() != 1 {
            assert!(began.elapsed().as_secs() < 20);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        drop(d);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
