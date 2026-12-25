//! Finding beacons on the LAN.
//!
//! Whoever has Local VS. open asks by broadcast; each host answers the asker
//! directly. Because the answer belongs to a question, a computer that only
//! joins should need no opening in its firewall.

use crate::cert::Fingerprint;
use std::net::{IpAddr, Ipv4Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PORT: u16 = 7649;
const EVERY: Duration = Duration::from_secs(2);
const FORGET: Duration = Duration::from_secs(6);
const MAGIC: &[u8; 8] = b"SSETLAN1";
const MOST_BEACONS: usize = 12;
const MOST_FOUND: usize = 200;
const MAX_NAME: usize = 48;

/// What a host says about one beacon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub port: u16,
    pub protocol: u16,
    pub version: String,
    pub zone_name: String,
    pub host: String,
    pub players: u16,
    pub fingerprint: Fingerprint,
    /// A number made up anew by every running game: the same beacon heard
    /// over two adapters has the same one, two computers never do (also when
    /// one game folder, certificate and all, was copied to the other).
    pub run: u64,
}

/// A beacon found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub address: SocketAddr,
    pub notice: Notice,
    /// The answer's round trip, in milliseconds.
    pub ping: u32,
    seen: Instant,
}

fn question(number: u32) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.push(0);
    b.extend(number.to_le_bytes());
    b
}

fn read_question(b: &[u8]) -> Option<u32> {
    let rest = b.strip_prefix(MAGIC)?.strip_prefix(&[0])?;
    Some(u32::from_le_bytes(rest.try_into().ok()?))
}

fn answer(number: u32, beacons: &[Notice]) -> Vec<u8> {
    let mut b = MAGIC.to_vec();
    b.push(1);
    b.extend(number.to_le_bytes());
    for n in beacons.iter().take(MOST_BEACONS) {
        b.extend(n.port.to_le_bytes());
        b.extend(n.protocol.to_le_bytes());
        b.extend(n.players.to_le_bytes());
        b.extend(n.fingerprint);
        b.extend(n.run.to_le_bytes());
        for s in [&n.version, &n.zone_name, &n.host] {
            let s = crate::msg::cut(s, MAX_NAME);
            b.push(s.len() as u8);
            b.extend(s.as_bytes());
        }
    }
    b
}

fn read_answer(b: &[u8]) -> Option<(u32, Vec<Notice>)> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
        let (a, rest) = b.split_at_checked(n)?;
        *b = rest;
        Some(a)
    }
    let mut b = b.strip_prefix(MAGIC)?.strip_prefix(&[1])?;
    let number = u32::from_le_bytes(take(&mut b, 4)?.try_into().ok()?);
    let mut out = Vec::new();
    while !b.is_empty() {
        if out.len() == MOST_BEACONS {
            return None;
        }
        let mut n16 = || Some(u16::from_le_bytes(take(&mut b, 2)?.try_into().ok()?));
        let (port, protocol, players) = (n16()?, n16()?, n16()?);
        let fingerprint = take(&mut b, 32)?.try_into().ok()?;
        let run = u64::from_le_bytes(take(&mut b, 8)?.try_into().ok()?);
        let mut text = || {
            let n = usize::from(take(&mut b, 1)?[0]);
            if n > MAX_NAME {
                return None;
            }
            String::from_utf8(take(&mut b, n)?.to_vec()).ok()
        };
        out.push(Notice {
            version: text()?,
            zone_name: text()?,
            host: text()?,
            port,
            protocol,
            players,
            fingerprint,
            run,
        });
    }
    Some((number, out))
}

/// Answers questions about this computer's beacons, on its own thread.
pub struct Responder {
    stop: Arc<AtomicBool>,
    asked: Arc<AtomicU64>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl Responder {
    pub fn start(beacons: Arc<Mutex<Vec<Notice>>>) -> Result<Responder, String> {
        Self::start_on(beacons, PORT)
    }

    fn start_on(beacons: Arc<Mutex<Vec<Notice>>>, port: u16) -> Result<Responder, String> {
        let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port))
            .map_err(|e| format!("port {port} can't be used ({e})"))?;
        socket
            .set_read_timeout(Some(Duration::from_millis(200)))
            .map_err(|e| e.to_string())?;
        let stop = Arc::new(AtomicBool::new(false));
        let asked = Arc::new(AtomicU64::new(0));
        let (halt, count) = (stop.clone(), asked.clone());
        let thread = std::thread::Builder::new()
            .name("lan-discovery".into())
            .spawn(move || {
                let mut b = [0; 64];
                while !halt.load(Relaxed) {
                    // Errors (a time-out, or Windows reporting an earlier
                    // answer as undeliverable) just mean: try again.
                    let (n, from) = match socket.recv_from(&mut b) {
                        Ok(r) => r,
                        Err(e) => {
                            use std::io::ErrorKind::{TimedOut, WouldBlock};
                            if !matches!(e.kind(), TimedOut | WouldBlock) {
                                std::thread::sleep(Duration::from_millis(5));
                            }
                            continue;
                        }
                    };
                    let Some(number) = read_question(&b[..n]) else {
                        continue;
                    };
                    if !from.ip().is_loopback() {
                        count.fetch_add(1, Relaxed);
                    }
                    let list = beacons.lock().map(|l| l.clone()).unwrap_or_default();
                    if !list.is_empty() {
                        let _ = socket.send_to(&answer(number, &list), from);
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Responder {
            stop,
            asked,
            thread: Some(thread),
        })
    }

    /// Questions heard from other computers: none ever, while somebody is
    /// looking, points at the firewall.
    pub fn asked(&self) -> u64 {
        self.asked.load(Relaxed)
    }
}

impl Drop for Responder {
    fn drop(&mut self) {
        self.stop.store(true, Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Asks, and keeps the list of beacons that answered.
pub struct Finder {
    /// One socket per network adapter, and where it asks.
    sockets: Vec<(UdpSocket, Vec<SocketAddr>)>,
    port: u16,
    asked: Option<Instant>,
    number: u32,
    found: Vec<Found>,
}

/// This computer's IPv4 adapters: their address and broadcast address.
fn adapters() -> Vec<(Ipv4Addr, Option<Ipv4Addr>)> {
    if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(a) if !a.ip.is_loopback() => Some((a.ip, a.broadcast)),
            _ => None,
        })
        .collect()
}

/// The address to tell friends: the one this computer reaches the world
/// from, else any LAN address.
pub fn own_address() -> Option<Ipv4Addr> {
    let by_route = || {
        // Nothing is sent: the system only picks the adapter.
        let s = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
        s.connect((Ipv4Addr::new(192, 0, 2, 1), 9)).ok()?;
        match s.local_addr().ok()?.ip() {
            IpAddr::V4(a) if !a.is_loopback() && !a.is_unspecified() => Some(a),
            _ => None,
        }
    };
    by_route().or_else(|| adapters().first().map(|a| a.0))
}

impl Default for Finder {
    fn default() -> Self {
        Self::new()
    }
}

impl Finder {
    pub fn new() -> Finder {
        Self::on(PORT)
    }

    fn on(port: u16) -> Finder {
        Finder {
            sockets: Vec::new(),
            port,
            asked: None,
            number: std::process::id(),
            found: Vec::new(),
        }
    }

    /// Adapters come and go (wifi, a cable): look again at every question.
    fn open(&mut self) {
        self.sockets.clear();
        let mut add = |ip: Ipv4Addr, to: Vec<Ipv4Addr>| {
            if let Ok(s) = UdpSocket::bind((ip, 0)) {
                if s.set_broadcast(true).is_ok() && s.set_nonblocking(true).is_ok() {
                    let to = to.into_iter().map(|a| (a, self.port).into()).collect();
                    self.sockets.push((s, to));
                }
            }
        };
        // Our own beacons, network or not.
        add(Ipv4Addr::LOCALHOST, vec![Ipv4Addr::LOCALHOST]);
        for (ip, broadcast) in adapters() {
            let mut to = vec![Ipv4Addr::BROADCAST];
            to.extend(broadcast);
            add(ip, to);
        }
    }

    fn hear(&mut self, now: Instant) {
        let mut b = [0; 2048];
        let room = MOST_FOUND.saturating_sub(self.found.len());
        let mut added = 0;
        for (s, _) in &self.sockets {
            for _ in 0..100 {
                let (n, from) = match s.recv_from(&mut b) {
                    Ok(r) => r,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    // Windows: an earlier question was refused.
                    Err(_) => continue,
                };
                let Some((number, list)) = read_answer(&b[..n]) else {
                    continue;
                };
                if number != self.number {
                    continue;
                }
                let ping = self
                    .asked
                    .map_or(0, |a| now.duration_since(a).as_millis() as u32);
                for notice in list {
                    let new = Found {
                        address: (from.ip(), notice.port).into(),
                        notice,
                        ping,
                        seen: now,
                    };
                    let same = |f: &&mut Found| {
                        f.notice.run == new.notice.run && f.notice.port == new.notice.port
                    };
                    match self.found.iter_mut().find(same) {
                        // Our own beacon stays at the address that is surely
                        // ours, whoever else repeats its number.
                        Some(f)
                            if f.address.ip().is_loopback() && !new.address.ip().is_loopback() => {}
                        // Heard over several adapters: the first answer of
                        // a round is the quickest way there.
                        Some(f) if self.asked.is_some_and(|a| f.seen >= a) => {}
                        Some(f) => *f = new,
                        None if added < room => {
                            added += 1;
                            self.found.push(new);
                        }
                        None => {}
                    }
                }
            }
        }
    }

    /// Call every frame while the list is showing.
    pub fn tick(&mut self) {
        let now = Instant::now();
        self.hear(now);
        if self.asked.is_none_or(|a| now - a >= EVERY) {
            self.number = self.number.wrapping_add(1);
            self.open();
            let q = question(self.number);
            for (s, to) in &self.sockets {
                for a in to {
                    let _ = s.send_to(&q, a);
                }
            }
            self.asked = Some(now);
        }
        self.found.retain(|f| now - f.seen < FORGET);
        self.found.sort_by(|a, b| {
            let key = |f: &Found| (f.notice.zone_name.to_lowercase(), f.address);
            key(a).cmp(&key(b))
        });
    }

    pub fn found(&self) -> &[Found] {
        &self.found
    }

    /// Whether a first answer has had time to come.
    pub fn looked(&self) -> bool {
        self.asked.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notice(port: u16) -> Notice {
        Notice {
            port,
            protocol: 1,
            version: "0.0.1".into(),
            zone_name: "SVS".into(),
            host: "Dave".into(),
            players: 3,
            fingerprint: [7; 32],
            run: u64::MAX - 3,
        }
    }

    #[test]
    fn questions_and_answers_survive_and_junk_does_not() {
        assert_eq!(read_question(&question(77)), Some(77));
        let list = vec![notice(1), notice(2)];
        let a = answer(5, &list);
        assert_eq!(read_answer(&a), Some((5, list)));
        assert!(a.len() < 1200, "fits one packet");
        let full = answer(5, &vec![notice(1); 40]);
        assert!(read_answer(&full).unwrap().1.len() == MOST_BEACONS && full.len() < 1400);
        for n in 0..a.len() {
            if let Some((_, l)) = read_answer(&a[..n]) {
                assert!(l.len() < 2);
            }
        }
        let mut r = crate::memory::Rng(3);
        for _ in 0..5000 {
            let mut b = MAGIC.to_vec();
            b.push(1);
            b.extend((0..r.below(200)).map(|_| r.below(256) as u8));
            let _ = read_answer(&b);
            let _ = read_question(&b);
        }
    }

    #[test]
    fn a_beacon_is_found_updated_and_forgotten() {
        let beacons = Arc::new(Mutex::new(vec![notice(9)]));
        let r = Responder::start_on(beacons.clone(), 47649).unwrap();
        // Junk first.
        let junk = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for n in 0..50 {
            junk.send_to(&vec![n as u8; n], (Ipv4Addr::LOCALHOST, 47649))
                .unwrap();
        }
        let mut f = Finder::on(47649);
        let mut until = |ok: &dyn Fn(&[Found]) -> bool, seconds: u64| {
            let end = Instant::now() + Duration::from_secs(seconds);
            while !ok(f.found()) {
                assert!(Instant::now() < end, "{:?}", f.found());
                f.tick();
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        until(&|l| l.len() == 1 && l[0].notice.players == 3, 5);
        beacons.lock().unwrap()[0].players = 4;
        until(&|l| l.len() == 1 && l[0].notice.players == 4, 5);
        beacons.lock().unwrap().clear();
        until(&|l| l.is_empty(), 10);
        drop(r);
    }
}
