//! Runs zones for other computers to join: inside the game as a LAN beacon
//! now, as a program of its own later. No screen, no pictures.
//!
//! [`room::Room`] is the zone itself, ticked by hand (tests do);
//! [`Beacon`] runs one on its own thread, so nothing the host does with his
//! window holds up the others.

pub mod arena;
pub mod name;
pub mod room;

pub use arena::Arena;
use net::cert::Identity;
pub use room::Config;
use room::Room;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// First port tried for a beacon.
pub const FIRST_PORT: u16 = 7650;
/// Most ticks run in a row to catch up.
const CATCH_UP: i32 = 25;
/// What everybody inside is told when the host shuts it down (owner).
pub const SHUT_DOWN: &str = "The host shut down this LAN beacon.";

/// A running zone. Dropping it shuts it down.
pub struct Beacon {
    port: u16,
    stop: Arc<AtomicBool>,
    players: Arc<AtomicUsize>,
    log: Arc<Mutex<Vec<String>>>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Beacon {
    /// `arena` makes the game that runs in it (on the beacon's own thread).
    pub fn start(
        config: Config,
        id: &Identity,
        arena: impl FnOnce() -> Box<dyn Arena> + Send + 'static,
    ) -> Result<Beacon, String> {
        let door = net::quic::Server::start(id, FIRST_PORT)?;
        let port = door.port();
        let stop = Arc::new(AtomicBool::new(false));
        let players = Arc::new(AtomicUsize::new(0));
        let log = Arc::new(Mutex::new(Vec::new()));
        let (halt, count, lines) = (stop.clone(), players.clone(), log.clone());
        let thread = std::thread::Builder::new()
            .name(format!("lan-beacon-{port}"))
            .spawn(move || {
                let mut room = Room::new(config, Box::new(door), arena());
                let started = Instant::now();
                let mut tick = 0u32;
                while !halt.load(Relaxed) {
                    room.tick(tick);
                    count.store(room.players(), Relaxed);
                    let new = room.take_log();
                    if !new.is_empty() {
                        if let Ok(mut l) = lines.lock() {
                            l.extend(new);
                        }
                    }
                    tick = tick.wrapping_add(1);
                    // A little late: catch up, so no tick of the game is
                    // lost. After a hold-up (a sleeping computer), go on
                    // from the real time.
                    let real = (started.elapsed().as_millis() / 10) as u32;
                    let behind = real.wrapping_sub(tick) as i32;
                    if behind > CATCH_UP {
                        tick = real;
                    } else if behind <= 0 {
                        let next = Duration::from_millis(10) * (tick - real);
                        std::thread::sleep(next.min(Duration::from_millis(20)));
                    }
                }
                room.shut_down(SHUT_DOWN);
            })
            .map_err(|e| e.to_string())?;
        Ok(Beacon {
            port,
            stop,
            players,
            log,
            thread: Some(thread),
        })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    /// Players inside.
    pub fn players(&self) -> usize {
        self.players.load(Relaxed)
    }

    /// Whether it still runs (it stops by itself only if it fails).
    pub fn running(&self) -> bool {
        self.thread.as_ref().is_some_and(|t| !t.is_finished())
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
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net::link::{Link, LinkEvent};
    use net::msg::{ToClient, ToServer, Who, PROTOCOL};

    /// The real thing, over the real network code.
    #[test]
    fn a_beacon_lets_somebody_in_and_says_goodbye() {
        let id = Identity::make().unwrap();
        let b = Beacon::start(room::tests::config(), &id, || {
            Box::<room::tests::Bare>::default()
        })
        .unwrap();
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, b.port()));
        let mut c = net::quic::connect(to, Some(id.fingerprint())).unwrap();
        let hello = ToServer::Hello {
            protocol: PROTOCOL,
            version: "t".into(),
            who: Who::Guest("Dave".into()),
            ship: 0,
            host_secret: 0,
        };
        c.send(true, hello.encode());
        let mut next = || {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                if let Some(e) = c.poll() {
                    return e;
                }
                assert!(Instant::now() < end);
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let LinkEvent::Message(m) = next() else {
            panic!("not let in");
        };
        assert!(matches!(
            ToClient::decode(&m),
            Some(ToClient::Welcome { .. })
        ));
        let end = Instant::now() + Duration::from_secs(5);
        while b.players() != 1 {
            assert!(Instant::now() < end);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(b.running() && !b.take_log().is_empty());
        drop(b);
        assert_eq!(next(), LinkEvent::Closed(SHUT_DOWN.into()));
    }
}
