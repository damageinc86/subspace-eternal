//! Runs zones for other computers to join: inside the game as a LAN beacon
//! now, as a program of its own later. No screen, no pictures.
//!
//! [`room::Room`] is one arena, [`door::Door`] the way in; both are ticked by
//! hand (tests do). [`Beacon`] runs them on threads of their own, so nothing the host does with his
//! window holds up the others.

pub mod arena;
pub mod book;
pub mod chain;
pub mod door;
pub mod name;
pub mod records;
pub mod room;

use arena::House;
pub use arena::{Arena, SharedFile};
pub use book::Book;
pub use door::About;
use door::{Corridor, Door};
use net::cert::Identity;
pub use room::Config;
use room::Room;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// First port tried for a beacon.
pub const FIRST_PORT: u16 = 7650;
/// The scores are saved this often (ASSS `Persist:SyncSeconds`: 180 s), and
/// when the beacon ends.
const SAVE: u32 = 1000;
/// Most ticks run in a row to catch up.
const CATCH_UP: i32 = 25;
/// What everybody inside is told when the host shuts it down (owner).
pub const SHUT_DOWN: &str = "The host shut down this LAN beacon.";

/// Makes an arena's game, on the thread it will run on.
pub type Maker = Box<dyn FnOnce() -> Result<Box<dyn Arena>, String> + Send>;

/// Its thread sets this down when it ends, however it ends.
struct Running(Arc<AtomicUsize>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

/// A running zone: a thread for its door and one for each arena. Dropping
/// it shuts it down.
pub struct Beacon {
    port: u16,
    stop: Arc<AtomicBool>,
    players: Vec<Arc<AtomicUsize>>,
    running: Arc<AtomicUsize>,
    log: Arc<Mutex<Vec<String>>>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

/// Run `f` every hundredth of a second, with the zone's clock, until told
/// to stop.
fn every_tick(started: Instant, stop: &AtomicBool, mut f: impl FnMut(u32)) {
    // Everybody in the zone has the same clock.
    let real = || (started.elapsed().as_millis() / 10) as u32;
    let mut tick = real();
    while !stop.load(Relaxed) {
        f(tick);
        tick = tick.wrapping_add(1);
        // A little late: catch up, so no tick of the game is lost. After a
        // hold-up (a sleeping computer), go on from the real time.
        let real = real();
        let behind = real.wrapping_sub(tick) as i32;
        if behind > CATCH_UP {
            tick = real;
        } else if behind <= 0 {
            let next = Duration::from_millis(10) * (tick - real);
            std::thread::sleep(next.min(Duration::from_millis(20)));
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
        let outside = net::quic::Server::start(id, FIRST_PORT)?;
        let port = outside.port();
        let started = Instant::now();
        let house = Arc::new(House::new(arenas.len()));
        let (back, moving) = channel();
        let (ready, made) = channel::<Result<(), String>>();
        let about = Arc::new(about);
        let mut b = Beacon {
            port,
            stop: Arc::default(),
            players: arenas.iter().map(|_| Arc::default()).collect(),
            running: Arc::default(),
            log: Arc::default(),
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
            };
            let name = match about.arenas.get(i) {
                Some(n) if several => format!("arena {n}: "),
                _ => String::new(),
            };
            let (stop, count, lines) = (b.stop.clone(), b.players[i].clone(), b.log.clone());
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
                let mut timing = Timing::default();
                every_tick(started, &stop, |tick| {
                    let began = Instant::now();
                    room.tick(tick);
                    count.store(room.players(), Relaxed);
                    let mut new = room.take_log();
                    if room.players() > 0 {
                        new.extend(timing.add(began.elapsed()));
                    }
                    if !new.is_empty() {
                        if let Ok(mut l) = lines.lock() {
                            l.extend(new.into_iter().map(|l| format!("{name}{l}")));
                        }
                    }
                });
                room.shut_down(SHUT_DOWN);
            })?;
        }
        drop(ready);
        for _ in 0..count {
            // (A game that crashed while it was made says nothing.)
            made.recv()
                .unwrap_or_else(|_| Err("the zone couldn't be started".into()))?;
        }
        let (stop, lines) = (b.stop.clone(), b.log.clone());
        let mut door = Door::new(about, Box::new(outside), ways, moving);
        b.spawn(format!("lan-door-{port}"), move || {
            every_tick(started, &stop, |tick| {
                door.tick(tick);
                let mut new = door.take_log();
                // Not on an arena's time: a disk can be slow.
                if tick.is_multiple_of(SAVE) {
                    if let Some(Err(e)) = book.as_ref().map(|b| b.0.save()) {
                        new.push(format!("ERROR {e}"));
                    }
                }
                if !new.is_empty() {
                    if let Ok(mut l) = lines.lock() {
                        l.extend(new);
                    }
                }
            });
            door.shut_down(SHUT_DOWN);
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
        self.stop.store(true, Relaxed);
    }

    /// What happened since the last call, for the session log.
    pub fn take_log(&self) -> Vec<String> {
        self.log
            .lock()
            .map(|mut l| std::mem::take(&mut *l))
            .unwrap_or_default()
    }
}

impl Drop for Beacon {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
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
}
