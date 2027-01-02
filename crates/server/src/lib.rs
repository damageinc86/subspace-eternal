//! Runs zones for other computers to join: inside the game as a LAN beacon
//! now, as a program of its own later. No screen, no pictures.
//!
//! [`room::Room`] is one arena, [`door::Door`] the way in; both are ticked by
//! hand (tests do). [`Beacon`] runs them on threads of their own, so nothing the host does with his
//! window holds up the others.

pub mod arena;
pub mod bans;
pub mod book;
pub mod chain;
pub mod control;
pub mod door;
pub mod gate;
pub mod listing;
pub mod name;
pub mod pilots;
mod played;
pub mod records;
pub mod results;
pub mod room;

use arena::House;
pub use arena::{Arena, SharedFile};
pub use book::Book;
use control::{Desk, Stop};
pub use control::{End, Grounds, Owners};
pub use door::About;
use door::{Corridor, Door};
use listing::{Listed, Listing};
use net::cert::Identity;
use net::directory::Card;
use net::player::Id;
pub use room::Config;
use room::Room;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// First port tried for a beacon.
pub const FIRST_PORT: u16 = 7650;
/// The scores are saved this often (ASSS `Persist:SyncSeconds`: 180 s), and
/// when the beacon ends.
const SAVE: u32 = 200;
/// Most ticks run in a row to catch up.
const CATCH_UP: i32 = 25;
/// What everybody inside is told when the host shuts it down (owner).
pub const SHUT_DOWN: &str = "The host shut down this LAN beacon.";

/// The same of a public zone.
pub const ZONE_SHUT_DOWN: &str = "This zone was shut down.";
const AGAIN: &str = "This zone is starting again. Come back in a moment.";
const MOVES: &str = "This zone is moving to another computer. Come back in a while.";

/// What makes a zone public.
pub struct Public {
    /// First port tried.
    pub port: u16,
    /// People in it at most.
    pub most: usize,
    /// The key the owner's program proves itself with.
    pub owner: Id,
    /// Who has the owner's rights in the game.
    pub owners: Arc<Owners>,
    /// Whom he keeps out.
    pub bans: Arc<bans::Bans>,
    pub description: String,
    /// What `?getnews` tells.
    pub news: String,
    /// In which directories.
    pub listed: Listed,
    /// The pilots it knows, and what keeps the owner's word about guests.
    pub roll: Option<(Arc<pilots::Roll>, door::KeepGuests)>,
    /// On a server, not at its owner's home.
    pub grounds: Option<Box<dyn Grounds>>,
}

/// Makes an arena's game, on the thread it will run on.
pub type Maker = Box<dyn FnOnce() -> Result<Box<dyn Arena>, String> + Send>;

/// Its thread sets this down when it ends, however it ends.
struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

/// How long the door waits for the arenas when the zone ends.
const ARENAS_END: Duration = Duration::from_secs(5);

/// A running zone: a thread for its door and one for each arena. Dropping
/// it shuts it down.
pub struct Beacon {
    port: u16,
    public: bool,
    stop: Arc<Stop>,
    players: Vec<Arc<AtomicUsize>>,
    running: Arc<AtomicUsize>,
    log: Arc<Mutex<Vec<String>>>,
    /// Lines of it the owner's desk has heard.
    latest: Arc<Mutex<usize>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

enum Moment {
    Tick(u32),
    /// This one comes next.
    Before(u32),
}

/// Between two ticks of an arena with players it is looked so often whether
/// something came in.
const LOOK: Duration = Duration::from_millis(1);

/// Run `f` every hundredth of a second, with the zone's clock, until told
/// to stop.
fn every_tick(started: Instant, stop: &Stop, mut f: impl FnMut(Moment) -> bool) {
    // Everybody in the zone has the same clock.
    let real = || (started.elapsed().as_millis() / 10) as u32;
    let mut tick = real();
    while !stop.is_set() {
        let busy = f(Moment::Tick(tick));
        tick = tick.wrapping_add(1);
        // A little late: catch up, so no tick of the game is lost. After a
        // hold-up (a sleeping computer), go on from the real time.
        let real = real();
        let behind = real.wrapping_sub(tick) as i32;
        if behind > CATCH_UP {
            tick = real;
        } else if behind <= 0 {
            let next = Duration::from_millis(10) * (tick - real);
            let next = Instant::now() + next.min(Duration::from_millis(20));
            while busy && Instant::now() + LOOK < next {
                std::thread::sleep(LOOK);
                f(Moment::Before(tick));
            }
            std::thread::sleep(next.saturating_duration_since(Instant::now()));
        }
    }
}

/// How long an arena's ticks take, told once a minute while somebody is in.
#[derive(Default)]
struct Timing {
    ticks: u32,
    sum: Duration,
    longest: Duration,
}

impl Timing {
    fn add(&mut self, took: Duration) -> Option<String> {
        self.ticks += 1;
        self.sum += took;
        self.longest = self.longest.max(took);
        if self.ticks < 6000 {
            return None;
        }
        let t = std::mem::take(self);
        Some(format!(
            "ticks take {:.2} ms, the longest {:.1} ms",
            t.sum.as_secs_f64() * 1000.0 / f64::from(t.ticks),
            t.longest.as_secs_f64() * 1000.0
        ))
    }
}

impl Beacon {
    /// One `arenas` for each of `about.arenas`.
    pub fn start(
        about: About,
        host_secret: u128,
        id: &Identity,
        arenas: Vec<Maker>,
        book: Option<(Arc<Book>, Vec<usize>)>,
    ) -> Result<Beacon, String> {
        Beacon::run(about, host_secret, id, arenas, book, None)
    }

    /// A zone for the internet, controlled over its own connection
    /// ([`control`]).
    pub fn start_public(
        about: About,
        id: &Identity,
        arenas: Vec<Maker>,
        book: Option<(Arc<Book>, Vec<usize>)>,
        public: Public,
    ) -> Result<Beacon, String> {
        Beacon::run(about, 0, id, arenas, book, Some(public))
    }

    fn run(
        mut about: About,
        host_secret: u128,
        id: &Identity,
        arenas: Vec<Maker>,
        book: Option<(Arc<Book>, Vec<usize>)>,
        mut public: Option<Public>,
    ) -> Result<Beacon, String> {
        about.public = public.is_some();
        let public_zone = about.public;
        let bye = move |why: End| match why {
            _ if !public_zone => SHUT_DOWN,
            End::ShutDown => ZONE_SHUT_DOWN,
            End::Restart => AGAIN,
            End::GoHome => MOVES,
        };
        let first = public.as_ref().map_or(FIRST_PORT, |p| p.port);
        let owners = public
            .as_ref()
            .map(|p| p.owners.clone())
            .unwrap_or_default();
        let bans = (public.as_ref()).map_or_else(Default::default, |p| p.bans.clone());
        let (roll, keep_guests) = match public.as_mut().and_then(|p| p.roll.take()) {
            Some((r, k)) => (Some(r), Some(k)),
            None => (None, None),
        };
        let most = public.as_ref().map_or(room::MOST_PLAYERS, |p| p.most);
        let mut lines = Vec::new();
        let outside = net::quic::Server::start(id, first)?;
        let port = outside.port();
        let started = Instant::now();
        let house = Arc::new(House::new(arenas.len()));
        house.set_news(public.as_ref().map_or("", |p| &p.news[..]));
        let (back, moving) = channel();
        let (ready, made) = channel::<Result<(), String>>();
        let about = Arc::new(about);
        let mut b = Beacon {
            port,
            public: about.public,
            stop: Arc::default(),
            players: arenas.iter().map(|_| Arc::default()).collect(),
            running: Arc::default(),
            log: Arc::default(),
            latest: Arc::default(),
            threads: Vec::new(),
        };
        let several = arenas.len() > 1;
        let mut ways = Vec::new();
        let count = arenas.len();
        for (i, make) in arenas.into_iter().enumerate() {
            let (way, guests) = channel();
            ways.push(way);
            let config = Config {
                zone: about.zone.clone(),
                zone_name: about.zone_name.clone(),
                version: about.version.clone(),
                host_secret,
                arena: i as u16,
                house: house.clone(),
                door: Some(back.clone()),
                book: (book.as_ref()).and_then(|(b, at)| Some((b.clone(), *at.get(i)?))),
                also: match &book {
                    Some((_, at)) => (about.copies.iter().enumerate())
                        .filter(|(j, of)| *j != i && Some(*of) == about.copies.get(i))
                        .filter_map(|(j, _)| at.get(j).copied())
                        .collect(),
                    None => Vec::new(),
                },
                owners: owners.clone(),
                bans: bans.clone(),
                roll: roll.clone(),
                hand: roll.is_some().then(|| Arc::new(id.clone())),
                most,
            };
            let (line, wire) = control::wire();
            let wire = about.public.then_some(wire);
            lines.push((about.arenas.get(i).cloned().unwrap_or_default(), line));
            let name = match about.arenas.get(i) {
                Some(n) if several => format!("arena {n}: "),
                _ => String::new(),
            };
            let (stop, count, log) = (b.stop.clone(), b.players[i].clone(), b.log.clone());
            let ready = ready.clone();
            b.spawn(format!("lan-arena-{port}-{i}"), move || {
                let game = match make() {
                    Ok(g) => g,
                    Err(e) => {
                        let _ = ready.send(Err(e));
                        return;
                    }
                };
                let _ = ready.send(Ok(()));
                drop(ready);
                let mut room = Room::new(config, Box::new(Corridor(guests)), game);
                if let Some(w) = wire {
                    room.obey(w);
                }
                let mut timing = Timing::default();
                every_tick(started, &stop, |moment| {
                    let tick = match moment {
                        Moment::Tick(t) => t,
                        Moment::Before(t) => {
                            room.pass_on(t);
                            return true;
                        }
                    };
                    let began = Instant::now();
                    room.tick(tick);
                    room.took(began.elapsed().as_micros() as f32);
                    count.store(room.players(), Relaxed);
                    let mut new = room.take_log();
                    if room.players() > 0 {
                        new.extend(timing.add(began.elapsed()));
                    }
                    if !new.is_empty() {
                        if let Ok(mut l) = log.lock() {
                            l.extend(new.into_iter().map(|l| format!("{name}{l}")));
                        }
                    }
                    // (Alone there is nobody to tell.)
                    room.players() > 1
                });
                room.shut_down(bye(stop.why()));
            })?;
        }
        let mut reception = None;
        drop(ready);
        for _ in 0..count {
            // (A game that crashed while it was made says nothing.)
            made.recv()
                .unwrap_or_else(|_| Err("the zone couldn't be started".into()))?;
        }
        let (stop, log) = (b.stop.clone(), b.log.clone());
        if let Some(r) = &roll {
            let (to, from) = channel();
            let (r, ways) = (r.clone(), ways.clone());
            b.spawn(format!("lan-reception-{port}"), move || {
                door::receive(&r, &from, &ways)
            })?;
            reception = Some(to);
        }
        let mut door = Door::new(about.clone(), Box::new(outside), ways, moving);
        door.reception = reception;
        let me = (id, &about.zone_name[..]);
        let records = book.clone().map(|b| b.0);
        door.clerk = roll.map(|r| {
            let mut c = pilots::Clerk::new(r, house.clone(), me);
            c.book = records;
            c
        });
        door.keep_guests = keep_guests;
        door.desk = public.map(|p| {
            let (name, version) = (&about.zone_name, &about.version);
            let card = Card {
                name: name.clone(),
                description: p.description,
                most: p.most as u16,
                arenas: count as u16,
                protocol: net::msg::PROTOCOL,
                version: version.clone(),
                ..Default::default()
            };
            let who = (port, id.fingerprint());
            let house = house.clone();
            door.listing = Some(Listing::new(
                who,
                card,
                Box::new(move || house.people()),
                p.listed,
            ));
            let mut d = Desk::new(p.owner, name, version, lines, b.stop.clone(), p.grounds);
            d.bans = p.bans;
            d
        });
        let latest = b.latest.clone();
        let running = b.running.clone();
        b.spawn(format!("lan-door-{port}"), move || {
            every_tick(started, &stop, |moment| {
                let (Moment::Tick(tick) | Moment::Before(tick)) = moment;
                door.tick(tick);
                let mut new = door.take_log();
                // Not on an arena's time: a disk can be slow.
                if tick.is_multiple_of(SAVE) {
                    if let Some(Err(e)) = book.as_ref().map(|b| b.0.save()) {
                        new.push(format!("ERROR {e}"));
                    }
                }
                if let Ok(mut l) = log.lock() {
                    l.extend(new);
                    // What everybody wrote since the last time, for the owner.
                    if let Some(d) = &mut door.desk {
                        let mut seen = latest.lock().unwrap_or_else(|e| e.into_inner());
                        d.log(l.get(*seen..).unwrap_or(&l));
                        *seen = l.len();
                    }
                }
                false
            });
            door.shut_down(bye(stop.why()));
            // The connections are the door's, and go with it: the arenas say
            // their goodbyes first (they may wait for signatures, and save).
            // (Nobody comes any more: that thread ends, too.)
            drop(door.reception.take());
            let until = Instant::now() + ARENAS_END;
            while running.load(Relaxed) > 1 && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(5));
            }
        })?;
        Ok(b)
    }

    fn spawn(&mut self, name: String, f: impl FnOnce() + Send + 'static) -> Result<(), String> {
        self.running.fetch_add(1, Relaxed);
        let running = Running(self.running.clone());
        let t = std::thread::Builder::new()
            .name(name)
            .spawn(move || {
                let _running = running;
                f();
            })
            .map_err(|e| e.to_string())?;
        self.threads.push(t);
        Ok(())
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Players inside.
    pub fn players(&self) -> usize {
        self.players.iter().map(|p| p.load(Relaxed)).sum()
    }

    /// Whether it still runs (it stops by itself only if it fails).
    pub fn running(&self) -> bool {
        self.running.load(Relaxed) == self.threads.len()
    }

    /// Start shutting down without waiting for it (dropping waits).
    pub fn stop(&self) {
        self.stop.set(End::ShutDown);
    }

    /// Whether it was told to stop.
    pub fn stopping(&self) -> bool {
        self.stop.is_set()
    }

    /// Why.
    pub fn why(&self) -> End {
        self.stop.why()
    }

    /// What happened since the last call, for the session log.
    pub fn take_log(&self) -> Vec<String> {
        let Ok(mut l) = self.log.lock() else {
            return Vec::new();
        };
        let mut seen = self.latest.lock().unwrap_or_else(|e| e.into_inner());
        // (The desk hears the rest of them the next time.)
        let n = if self.public {
            (*seen).min(l.len())
        } else {
            l.len()
        };
        *seen -= n.min(*seen);
        l.drain(..n).collect()
    }
}

impl Drop for Beacon {
    fn drop(&mut self) {
        self.stop.set(End::ShutDown);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net::link::{Link, LinkEvent};
    use net::msg::{ToClient, ToServer, Who, PROTOCOL};

    fn hello(arena: u16) -> Vec<u8> {
        ToServer::Hello {
            protocol: PROTOCOL,
            version: "t".into(),
            arena,
            who: Who::Guest("Dave".into()),
            ship: 0,
            host_secret: 0,
            key: [0; 32],
            proof: [0; 64],
        }
        .encode()
    }

    fn two() -> (Identity, Result<Beacon, String>) {
        let about = About {
            zone: "night".into(),
            arenas: vec!["a".into(), "b".into()],
            ..Default::default()
        };
        let bare = || -> Maker { Box::new(|| Ok(Box::<room::tests::Bare>::default())) };
        let id = Identity::make().unwrap();
        let b = Beacon::start(about, 5, &id, vec![bare(), bare()], None);
        (id, b)
    }

    /// What comes next that `pick` wants.
    fn next<T>(c: &mut impl Link, pick: impl Fn(LinkEvent) -> Option<T>) -> T {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            match c.poll().map(&pick) {
                Some(Some(t)) => return t,
                Some(None) => continue,
                None => std::thread::sleep(Duration::from_millis(5)),
            }
            assert!(Instant::now() < end);
        }
    }

    fn welcome(e: LinkEvent) -> Option<(u16, String)> {
        match e {
            LinkEvent::Message(m) => match ToClient::decode(&m) {
                Some(ToClient::Welcome { arena, name, .. }) => Some((arena, name)),
                _ => None,
            },
            LinkEvent::Closed(why) => panic!("{why}"),
        }
    }

    /// The real thing, over the real network code: in, on to the other
    /// arena under the same name, and out.
    #[test]
    fn a_beacon_lets_somebody_in_and_says_goodbye() {
        let (id, b) = two();
        let b = b.unwrap();
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, b.port()));
        let mut c = net::quic::connect(to, Some(id.fingerprint())).unwrap();
        for arena in [0, 1, 1, 0] {
            c.send(true, hello(arena));
            assert_eq!(next(&mut c, welcome), (arena, "Dave".into()));
            assert_eq!(c.server(), Some(id.fingerprint()));
            // Everybody hears how many are where.
            let mut want = vec![0; 2];
            want[arena as usize] = 1;
            next(&mut c, |e| match e {
                LinkEvent::Message(m) => {
                    (ToClient::decode(&m) == Some(ToClient::Arenas(want.clone()))).then_some(())
                }
                LinkEvent::Closed(why) => panic!("{why}"),
            });
            assert_eq!(b.players(), 1);
        }
        assert!(b.running() && !b.take_log().is_empty());
        drop(b);
        let why = next(&mut c, |e| match e {
            LinkEvent::Closed(why) => Some(why),
            _ => None,
        });
        assert_eq!(why, SHUT_DOWN);
    }

    /// An arena waits for the last signatures and saves its book. Its players
    /// still hear why it ended, not that the connection was lost.
    #[test]
    fn a_slow_arena_still_says_goodbye() {
        let about = About {
            arenas: vec!["a".into()],
            ..Default::default()
        };
        let slow: Maker = Box::new(|| {
            let mut a = room::tests::Bare::default();
            a.3 = Duration::from_millis(2500);
            Ok(Box::new(a))
        });
        let id = Identity::make().unwrap();
        let b = Beacon::start(about, 5, &id, vec![slow], None).unwrap();
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, b.port()));
        let mut c = net::quic::connect(to, Some(id.fingerprint())).unwrap();
        c.send(true, hello(0));
        next(&mut c, welcome);
        drop(b);
        let why = next(&mut c, |e| match e {
            LinkEvent::Closed(why) => Some(why),
            _ => None,
        });
        assert_eq!(why, SHUT_DOWN);
    }

    #[test]
    fn an_arena_that_cant_be_made_is_no_beacon() {
        let id = Identity::make().unwrap();
        let about = About {
            arenas: vec!["a".into(), "b".into()],
            ..Default::default()
        };
        let good: Maker = Box::new(|| Ok(Box::<room::tests::Bare>::default()));
        let e = Beacon::start(
            about,
            5,
            &id,
            vec![good, Box::new(|| Err("the map is missing".into()))],
            None,
        );
        assert_eq!(e.err().as_deref(), Some("the map is missing"));
    }

    #[test]
    fn a_crash_is_noticed() {
        struct Bad;
        impl Arena for Bad {
            fn enter(&mut self, _: &str, _: u8, _: bool) -> (u16, net::msg::Flying) {
                panic!("on purpose")
            }
            fn leave(&mut self, _: u16) {}
            fn hear(&mut self, _: u16, _: &ToServer, _: u32) -> bool {
                true
            }
            fn tick(&mut self, now: u32) {
                assert!(now < 20, "on purpose");
            }
        }
        let id = Identity::make().unwrap();
        let about = About {
            arenas: vec!["a".into()],
            ..Default::default()
        };
        let b = Beacon::start(about, 5, &id, vec![Box::new(|| Ok(Box::new(Bad)))], None).unwrap();
        let end = Instant::now() + Duration::from_secs(5);
        while b.running() {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// An arena that remembers how its bots should be.
    #[derive(Default)]
    struct Obedient(room::tests::Bare, arena::BotsNow, Vec<(u16, bool)>);

    impl Arena for Obedient {
        fn enter(&mut self, n: &str, s: u8, h: bool) -> (u16, net::msg::Flying) {
            self.0.enter(n, s, h)
        }
        fn leave(&mut self, id: u16) {
            self.0.leave(id)
        }
        fn hear(&mut self, id: u16, m: &ToServer, now: u32) -> bool {
            self.0.hear(id, m, now)
        }
        fn tick(&mut self, _: u32) {}
        fn set_host(&mut self, id: u16, is: bool) {
            self.2.push((id, is));
        }
        fn order(&mut self, o: &arena::BotOrder) -> Result<(), String> {
            match o {
                arena::BotOrder::Bots(b) => self.1.bots = b.clone(),
                arena::BotOrder::Rule(r) if r == "bad" => return Err("No.".into()),
                arena::BotOrder::Rule(r) => self.1.rule.clone_from(r),
                arena::BotOrder::Keep => self.1.as_started = true,
                arena::BotOrder::Starting => self.1.bots = Default::default(),
            }
            Ok(())
        }
        fn bots_now(&self) -> arena::BotsNow {
            self.1.clone()
        }
    }

    struct Zone {
        id: Identity,
        beacon: Beacon,
        dir: std::path::PathBuf,
        /// Owners in the game, as last kept.
        kept: Arc<Mutex<Vec<Id>>>,
    }

    fn public(name: &str, most: usize) -> Zone {
        let dir = std::env::temp_dir().join(format!("sse-public-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let id = Identity::make().unwrap();
        let kept = Arc::<Mutex<Vec<Id>>>::default();
        let k = kept.clone();
        let changed = Box::new(move |all: &[Id]| *k.lock().unwrap() = all.to_vec());
        let one = || -> Maker { Box::new(|| Ok(Box::<Obedient>::default())) };
        let about = About {
            zone_name: "Night".into(),
            arenas: vec!["a".into(), "b".into()],
            version: "1".into(),
            ..Default::default()
        };
        let p = Public {
            port: 48150,
            most,
            owner: key(&dir, "owner").id(),
            owners: Arc::new(Owners::new(&[], changed)),
            bans: Default::default(),
            description: String::new(),
            news: String::new(),
            listed: Default::default(),
            roll: None,
            grounds: None,
        };
        let beacon = Beacon::start_public(about, &id, vec![one(), one()], None, p).unwrap();
        Zone {
            id,
            beacon,
            dir,
            kept,
        }
    }

    fn key(dir: &std::path::Path, name: &str) -> net::player::Key {
        net::player::Key::at(&dir.join(name)).unwrap()
    }

    impl Zone {
        fn at(&self) -> std::net::SocketAddr {
            (std::net::Ipv4Addr::LOCALHOST, self.beacon.port()).into()
        }
        fn controls(&self, name: &str) -> net::control::Remote {
            let print = Some(self.id.fingerprint());
            net::control::Remote::connect(self.at(), print, key(&self.dir, name)).unwrap()
        }
        fn join(&self, name: &str) -> net::quic::QuicLink {
            let mut c = net::quic::connect(self.at(), Some(self.id.fingerprint())).unwrap();
            let end = Instant::now() + Duration::from_secs(10);
            let number = loop {
                if let Some(n) = c.connection() {
                    break n;
                }
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(2));
            };
            let k = key(&self.dir, name);
            let hello = ToServer::Hello {
                protocol: PROTOCOL,
                version: "1".into(),
                arena: 0,
                who: Who::Guest(name.into()),
                ship: 0,
                host_secret: 0,
                key: k.id(),
                proof: k.prove(&number),
            };
            c.send(true, hello.encode());
            c
        }
    }

    fn until(
        all: &mut [&mut net::control::Remote],
        f: impl Fn(&[&mut net::control::Remote]) -> bool,
    ) {
        let end = Instant::now() + Duration::from_secs(10);
        loop {
            for r in all.iter_mut() {
                r.poll().unwrap();
            }
            if f(all) {
                return;
            }
            assert!(Instant::now() < end, "never happens");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn some_bots() -> net::msg::Bots {
        net::msg::Bots {
            teams: "set".into(),
            deploy: true,
            bots: vec![net::msg::Bot {
                name: "Ace".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn only_the_owners_key_gets_to_the_controls() {
        let z = public("key", 9);
        let mut r = z.controls("somebody");
        let end = Instant::now() + Duration::from_secs(10);
        let why = loop {
            if let Err(e) = r.poll() {
                break e;
            }
            assert!(Instant::now() < end);
        };
        assert!(why.contains("isn't the owner"), "{why}");
        // The owner's key with a player's proof, and with a proof of another
        // connection.
        for wrong in [true, false] {
            let mut c = net::quic::connect(z.at(), None).unwrap();
            let end = Instant::now() + Duration::from_secs(10);
            while c.connection().is_none() {
                assert!(Instant::now() < end);
            }
            let k = key(&z.dir, "owner");
            let proof = if wrong {
                k.prove(&c.connection().unwrap())
            } else {
                k.prove_owner(&[1; 32])
            };
            let m = ToServer::Control {
                protocol: PROTOCOL,
                key: k.id(),
                proof,
            };
            c.send(true, m.encode());
            let why = next(&mut c, |e| match e {
                LinkEvent::Closed(w) => Some(w),
                _ => None,
            });
            assert!(why.contains("isn't the owner"), "{why}");
        }
        // A LAN beacon has no such controls at all.
        let (id, b) = two();
        let b = b.unwrap();
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, b.port()));
        let k = key(&z.dir, "owner");
        let mut r = net::control::Remote::connect(to, Some(id.fingerprint()), k).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while r.poll().is_ok() {
            assert!(Instant::now() < end);
        }
        assert!(!r.ready());
    }

    #[test]
    fn orders_do_what_they_say_and_two_desks_agree() {
        use net::control::Order;
        let z = public("orders", 9);
        let (mut a, mut b) = (z.controls("owner"), z.controls("owner"));
        until(&mut [&mut a, &mut b], |r| r.iter().all(|r| r.ready()));
        assert_eq!((&a.name[..], a.arenas.len()), ("Night", 2));
        a.order_bots(1, some_bots());
        let rule = |arena, r: &str| Order::Rule {
            arena,
            rule: r.into(),
        };
        a.order(&rule(1, "who = everyone\n"));
        until(&mut [&mut a, &mut b], |r| {
            r.iter()
                .all(|r| r.arenas[1].1.bots == some_bots() && !r.arenas[1].1.rule.is_empty())
        });
        assert!(a.arenas[0].1.bots.bots.is_empty(), "only that arena");
        b.order(&Order::KeepBots { arena: 1 });
        b.order(&rule(0, "bad"));
        b.order(&rule(7, ""));
        until(&mut [&mut a, &mut b], |r| {
            r[0].arenas[1].1.as_started && r[1].refused.len() == 2
        });
        b.refused.sort();
        assert_eq!(b.refused, ["No.", "That arena doesn't run."]);
        assert!(a.refused.is_empty(), "he didn't ask");

        // A player: seen, made an owner, told so, and remembered.
        let mut ann = z.join("ann");
        assert_eq!(next(&mut ann, welcome), (0, "ann".into()));
        until(&mut [&mut a], |r| r[0].arenas[0].1.people.len() == 1);
        let p = a.arenas[0].1.people[0].clone();
        assert!(p.name == "ann" && !p.owner);
        let owner = |is| Order::Owner {
            arena: 0,
            player: p.id,
            name: p.name.clone(),
            is,
        };
        a.order(&owner(true));
        until(&mut [&mut a], |r| r[0].arenas[0].1.people[0].owner);
        assert_eq!(*z.kept.lock().unwrap(), [key(&z.dir, "ann").id()]);
        a.order(&Order::Say("Hello there".into()));
        next(&mut ann, |e| match e {
            LinkEvent::Message(m) => match ToClient::decode(&m) {
                Some(ToClient::Chat { text, .. }) => (text == "Hello there").then_some(()),
                _ => None,
            },
            LinkEvent::Closed(why) => panic!("{why}"),
        });
        a.order(&owner(false));
        until(&mut [&mut a], |r| !r[0].arenas[0].1.people[0].owner);
        assert!(z.kept.lock().unwrap().is_empty());
        // The log comes along.
        until(&mut [&mut a], |r| {
            r[0].log.iter().any(|l| l.contains("\"ann\" entered"))
        });
        // A player's own connection gives no orders: they are nonsense there.
        ann.send(true, Order::ShutDown.encode());
        let why = next(&mut ann, |e| match e {
            LinkEvent::Closed(w) => Some(w),
            _ => None,
        });
        assert!(why.contains("can't read"), "{why}");
        assert!(z.beacon.running());

        a.order(&Order::ShutDown);
        let end = Instant::now() + Duration::from_secs(10);
        let why = loop {
            if let Err(e) = b.poll() {
                break e;
            }
            assert!(Instant::now() < end);
        };
        assert_eq!(why, ZONE_SHUT_DOWN);
        assert!(z.beacon.stopping());
    }

    #[test]
    fn most_players_holds_but_not_for_an_owner() {
        let z = public("full", 2);
        let mut a = z.controls("owner");
        until(&mut [&mut a], |r| r[0].ready());
        let mut ann = z.join("ann");
        next(&mut ann, welcome);
        let mut bob = z.join("bob");
        next(&mut bob, welcome);
        let mut cy = z.join("cy");
        let why = next(&mut cy, |e| match e {
            LinkEvent::Closed(w) => Some(w),
            _ => None,
        });
        assert_eq!(why, "This zone is full.");
        // Bob is made an owner and goes; another takes the place; he is
        // let in all the same.
        until(&mut [&mut a], |r| r[0].arenas[0].1.people.len() == 2);
        let id = a.arenas[0]
            .1
            .people
            .iter()
            .find(|p| p.name == "bob")
            .unwrap()
            .id;
        a.order(&net::control::Order::Owner {
            arena: 0,
            player: id,
            name: "bob".into(),
            is: true,
        });
        until(&mut [&mut a], |r| {
            r[0].arenas[0].1.people.iter().any(|p| p.owner)
        });
        bob.close("");
        until(&mut [&mut a], |r| r[0].arenas[0].1.people.len() == 1);
        let mut cy = z.join("cy");
        next(&mut cy, welcome);
        let mut bob = z.join("bob");
        let host = next(&mut bob, |e| match e {
            LinkEvent::Message(m) => match ToClient::decode(&m) {
                Some(ToClient::Welcome { host, .. }) => Some(host),
                _ => None,
            },
            LinkEvent::Closed(why) => panic!("{why}"),
        });
        assert!(host, "and an owner still");
    }

    /// How long a position takes from one game to all others in one big fight,
    /// through the real network code; `many` from the environment.
    #[test]
    #[ignore = "a measurement"]
    fn a_big_fight() {
        let many: usize = std::env::var("MANY").map_or(100, |t| t.parse().unwrap());
        // (The zone's clock, near enough.)
        let began = Instant::now();
        let z = public("fight", 200);
        let mut all: Vec<_> = (0..many).map(|i| z.join(&format!("p{i}"))).collect();
        let mut took: Vec<u32> = Vec::new();
        let (mut got, mut bytes) = (0u64, 0u64);
        let mut next: Vec<u64> = (0..many)
            .map(|i| 3000 + i as u64 * 100 / many as u64)
            .collect();
        let mut joined = 0;
        let end = 13_000;
        while (began.elapsed().as_millis() as u64) < end {
            for (i, l) in all.iter_mut().enumerate() {
                while let Some(e) = l.poll() {
                    let LinkEvent::Message(m) = e else {
                        panic!("{e:?}")
                    };
                    let n = m.len() as u64;
                    match ToClient::decode(&m) {
                        Some(ToClient::Welcome { .. }) => {
                            joined += 1;
                        }
                        Some(ToClient::Position { at, .. }) => {
                            let now = began.elapsed().as_micros() as u32;
                            took.push(now.wrapping_sub(at.items));
                            (got, bytes) = (got + 1, bytes + n);
                        }
                        _ => {}
                    }
                }
                let now = began.elapsed().as_millis() as u64;
                if now >= next[i] {
                    next[i] += 100;
                    let p = net::msg::Position {
                        time: (began.elapsed().as_millis() / 10) as u32,
                        x: 8000 + i as i16,
                        y: 8000,
                        items: began.elapsed().as_micros() as u32,
                        ..Default::default()
                    };
                    l.send(false, ToServer::Position(p).encode());
                }
            }
            std::thread::sleep(Duration::from_micros(300));
        }
        took.sort_unstable();
        let at = |p: usize| took[(took.len() - 1) * p / 1000] as f64 / 1000.0;
        println!(
            "{many} ({joined} in): {got} positions, {:.1}% of all, {} bytes each, ms: half {:.1}, 99% {:.1}, 99.9% {:.1}, worst {:.1}",
            got as f64 * 100.0 / (many * (many - 1) * 100) as f64,
            bytes / got.max(1),
            at(500),
            at(990),
            at(999),
            at(1000)
        );
        let h: Vec<_> = all.iter().filter_map(|l| l.health()).collect();
        println!(
            "packets each game sent: {}",
            h.iter().map(|h| h.sent).sum::<u64>() / many as u64
        );
        for l in z.beacon.take_log().iter().filter(|l| l.contains("ticks")) {
            println!("{l}");
        }
    }
}
