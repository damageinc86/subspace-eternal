//! Online Zones: the directories the player knows, and the zones that point
//! to them (`net::directory`). Everything here only looks; joining is
//! [`super::Lan`]'s.

use net::cert::Fingerprint;
use net::directory::{plain, Answer, Ask, Card, Listed, MAX_ADDRESS, MAX_NAME, PORT};
use net::link::{Link, LinkEvent};
use net::msg::{ToServer, PROTOCOL};
use net::quic::{connect, Target};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FILE: &str = "directories.txt";
pub const MOST_DIRECTORIES: usize = 20;
/// Zones shown at most, whatever a directory says.
const MOST_ZONES: usize = 2000;
/// The list is asked for again.
const EVERY: Duration = Duration::from_secs(10);
/// A directory that doesn't answer is tried again.
const AGAIN: Duration = Duration::from_secs(15);
/// How far away a zone is, is looked up again.
const PING_EVERY: Duration = Duration::from_secs(60);
const PING_PATIENCE: Duration = Duration::from_secs(5);
const PINGS_AT_ONCE: usize = 4;

/// A directory as it is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Known {
    address: String,
    /// Who answered there the first time.
    fingerprint: Option<Fingerprint>,
    name: String,
}

struct Directory {
    known: Known,
    link: Option<Box<dyn Link>>,
    /// Asked last, or tried to connect.
    asked: Option<Instant>,
    answered: bool,
    zones: Vec<Listed>,
    coming: Vec<Listed>,
    /// What is wrong with it, for the list.
    wrong: Option<String>,
    /// Another one answers than the one we know.
    other: Option<Fingerprint>,
}

impl Directory {
    fn new(known: Known) -> Directory {
        Directory {
            known,
            link: None,
            asked: None,
            answered: false,
            zones: Vec::new(),
            coming: Vec::new(),
            wrong: None,
            other: None,
        }
    }
}

struct Ping {
    zone: Fingerprint,
    /// Milliseconds; none: it didn't answer.
    ms: Option<u32>,
    at: Instant,
}

struct Probe {
    zone: Fingerprint,
    link: Box<dyn Link>,
    began: Instant,
    /// When it was asked.
    asked: Option<Instant>,
}

/// A zone to choose from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub target: Target,
    pub fingerprint: Fingerprint,
    pub card: Card,
    pub ping: Option<u32>,
}

/// A directory for the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub address: String,
    pub name: String,
    pub zones: usize,
    /// `Err`: what is wrong. `Ok(false)`: it hasn't answered yet.
    pub state: Result<bool, String>,
    /// Another one answers there now: the player may trust it.
    pub changed: bool,
}

pub struct Online {
    file: PathBuf,
    all: Vec<Directory>,
    pings: Vec<Ping>,
    probes: Vec<Probe>,
}

fn hex(f: &Fingerprint) -> String {
    f.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(t: &str) -> Option<Fingerprint> {
    let mut out = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(out)
}

fn read(text: &str) -> Vec<Known> {
    let mut all: Vec<Known> = Vec::new();
    for l in text.lines().filter(|l| !l.starts_with(';')) {
        let mut parts = l.splitn(3, '|').map(str::trim);
        let Ok(t) = Target::read(parts.next().unwrap_or(""), PORT) else {
            continue;
        };
        let address = t.text();
        if all.len() < MOST_DIRECTORIES && !all.iter().any(|k| k.address == address) {
            all.push(Known {
                address,
                fingerprint: parts.next().and_then(unhex),
                name: plain(parts.next().unwrap_or(""), MAX_NAME),
            });
        }
    }
    all
}

/// A zone at the directory's own address, or at its own.
fn target(z: &Listed, directory: &Target) -> Option<Target> {
    if !z.address.is_empty() {
        return Target::read(&z.address, z.port).ok();
    }
    Some(match directory {
        Target::At(a) => Target::At((a.ip(), z.port).into()),
        Target::Name(n, _) => Target::Name(n.clone(), z.port),
    })
}

impl Online {
    /// `dir`: where what belongs to online play is kept.
    pub fn new(dir: &Path) -> Online {
        let file = dir.join(FILE);
        let text = std::fs::read(&file).unwrap_or_default();
        let known = read(&String::from_utf8_lossy(&text)).into_iter();
        Online {
            file,
            all: known.map(Directory::new).collect(),
            pings: Vec::new(),
            probes: Vec::new(),
        }
    }

    fn save(&self) -> Result<(), String> {
        let mut t = String::from("; Directories of online zones: address | who it is | name\n");
        for d in &self.all {
            let k = &d.known;
            let f = k.fingerprint.as_ref().map_or(String::new(), hex);
            t += &format!("{} | {f} | {}\n", k.address, k.name);
        }
        zones::hosted::write_whole(&self.file, t.as_bytes())
    }

    fn keep(&self) {
        if let Err(e) = self.save() {
            crate::freeze_log::event(format_args!("ERROR online: {e}"));
        }
    }

    /// One more directory, as typed.
    pub fn add(&mut self, typed: &str) -> Result<(), String> {
        if typed.trim().len() > MAX_ADDRESS {
            return Err("That address is too long.".into());
        }
        let address = Target::read(typed, PORT)?.text();
        if self.all.iter().any(|d| d.known.address == address) {
            return Err("That directory is in your list already.".into());
        }
        if self.all.len() >= MOST_DIRECTORIES {
            return Err(format!("Up to {MOST_DIRECTORIES} directories."));
        }
        self.all.push(Directory::new(Known {
            address,
            fingerprint: None,
            name: String::new(),
        }));
        self.save()
    }

    pub fn remove(&mut self, i: usize) {
        if i < self.all.len() {
            self.all.remove(i);
            self.keep();
        }
    }

    /// The one that answers now is the right one.
    pub fn trust(&mut self, i: usize) {
        let Some(d) = self.all.get_mut(i) else { return };
        if let Some(f) = d.other.take() {
            d.known.fingerprint = Some(f);
            (d.wrong, d.asked, d.link) = (None, None, None);
            self.keep();
        }
    }

    /// The window is closed: nobody is asked any more.
    pub fn rest(&mut self) {
        for d in &mut self.all {
            if let Some(l) = &mut d.link {
                l.close("");
            }
            (d.link, d.asked) = (None, None);
            d.coming.clear();
        }
        self.probes.clear();
    }

    /// Every frame while the window is open.
    pub fn tick(&mut self) {
        let now = Instant::now();
        let mut changed = false;
        for d in &mut self.all {
            changed |= d.tick(now);
        }
        if changed {
            self.keep();
        }
        self.ping(now);
    }

    /// The zones of all directories, each once, most players first.
    pub fn zones(&self) -> Vec<Found> {
        let mut out: Vec<Found> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for d in &self.all {
            let Ok(at) = Target::read(&d.known.address, PORT) else {
                continue;
            };
            for z in &d.zones {
                if !seen.insert(z.fingerprint) {
                    continue;
                }
                let Some(target) = target(z, &at) else {
                    continue;
                };
                let ping = self.pings.iter().find(|p| p.zone == z.fingerprint);
                out.push(Found {
                    target,
                    fingerprint: z.fingerprint,
                    card: z.card.clone(),
                    ping: ping.and_then(|p| p.ms),
                });
            }
        }
        out.sort_by_key(|z| {
            (
                z.card.protocol != PROTOCOL,
                std::cmp::Reverse(z.card.players),
                z.card.name.to_lowercase(),
                z.fingerprint,
            )
        });
        out.truncate(MOST_ZONES);
        out
    }

    pub fn directories(&self) -> Vec<Shown> {
        let all = self.all.iter();
        all.map(|d| Shown {
            address: d.known.address.clone(),
            name: d.known.name.clone(),
            zones: d.zones.len(),
            state: match &d.wrong {
                Some(w) => Err(w.clone()),
                None => Ok(d.answered),
            },
            changed: d.other.is_some(),
        })
        .collect()
    }

    /// How far away the zones are: a few at a time.
    fn ping(&mut self, now: Instant) {
        let mut probes = std::mem::take(&mut self.probes);
        probes.retain_mut(|p| {
            if p.asked.is_none() && p.link.connection().is_some() {
                let m = ToServer::Look {
                    protocol: PROTOCOL,
                    version: env!("CARGO_PKG_VERSION").into(),
                };
                p.link.send(true, m.encode());
                p.asked = Some(now);
            }
            let ms = match (p.link.poll(), p.asked) {
                (Some(LinkEvent::Message(_)), Some(t)) => Some((now - t).as_millis() as u32),
                (Some(_), _) => None,
                (None, _) if now - p.began < PING_PATIENCE => return true,
                (None, _) => None,
            };
            p.link.close("");
            self.pings.retain(|x| x.zone != p.zone);
            self.pings.push(Ping {
                zone: p.zone,
                ms,
                at: now,
            });
            false
        });
        self.probes = probes;
        if self.probes.len() >= PINGS_AT_ONCE {
            return;
        }
        let due = |z: &Found| {
            z.card.protocol == PROTOCOL
                && !self.probes.iter().any(|p| p.zone == z.fingerprint)
                && !(self.pings.iter()).any(|p| p.zone == z.fingerprint && now - p.at < PING_EVERY)
        };
        let next: Vec<Found> = (self.zones().into_iter().filter(due))
            .take(PINGS_AT_ONCE - self.probes.len())
            .collect();
        for z in next {
            if let Ok(l) = connect(z.target, Some(z.fingerprint)) {
                self.probes.push(Probe {
                    zone: z.fingerprint,
                    link: Box::new(l),
                    began: now,
                    asked: None,
                });
            }
        }
    }
}

impl Directory {
    /// Whether something changed that is kept.
    fn tick(&mut self, now: Instant) -> bool {
        let since = self.asked.map(|t| now - t);
        let Some(l) = &mut self.link else {
            if self.other.is_none() && since.is_none_or(|s| s >= AGAIN) {
                self.asked = Some(now);
                self.coming.clear();
                let to = Target::read(&self.known.address, PORT);
                match to.and_then(|t| connect(t, None)) {
                    Ok(mut l) => {
                        l.send(true, Ask::List.encode());
                        self.link = Some(Box::new(l));
                    }
                    Err(e) => self.wrong = Some(e),
                }
            }
            return false;
        };
        for _ in 0..20 {
            let m = match l.poll() {
                None => break,
                Some(LinkEvent::Message(m)) => m,
                Some(LinkEvent::Closed(why)) => {
                    self.wrong = Some(if why.is_empty() || why.starts_with("No answer") {
                        "no answer".into()
                    } else {
                        plain(&why, 120)
                    });
                    self.link = None;
                    // (What it said last is old: those zones may be gone.)
                    self.zones.clear();
                    return false;
                }
            };
            // Who is it? The first one there is remembered.
            let who = l.server();
            if who.is_none() || self.known.fingerprint.is_some_and(|f| Some(f) != who) {
                l.close("");
                self.link = None;
                self.zones.clear();
                self.other = who;
                self.wrong = Some("another directory answers there than before".into());
                return false;
            }
            let Some(Answer::Zones {
                directory,
                first,
                last,
                zones,
            }) = Answer::decode(&m)
            else {
                continue;
            };
            if first {
                self.coming.clear();
            }
            if self.coming.len() < MOST_ZONES {
                self.coming.extend(zones);
            }
            if last {
                self.zones = std::mem::take(&mut self.coming);
                (self.answered, self.wrong) = (true, None);
            }
            if self.known.fingerprint != who || self.known.name != directory {
                (self.known.fingerprint, self.known.name) = (who, directory);
                return true;
            }
        }
        if since.is_none_or(|s| s >= EVERY) {
            l.send(true, Ask::List.encode());
            self.asked = Some(now);
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use net::cert::Identity;
    use net::link::Acceptor;
    use net::msg::ToClient;
    use net::quic::Server;
    use server::listing::{Listed as Wanted, Listing};

    fn folder(name: &str) -> PathBuf {
        zones::lan::testzone::folder(name)
    }

    #[test]
    fn what_is_kept_comes_back_and_junk_doesnt() {
        let all = read(&format!(
            "; x\ndir.example.com | {} | Dave's\n???\n192.0.2.1:99\ndir.example.com:7700 | |\n",
            hex(&[7; 32])
        ));
        assert_eq!(all.len(), 2, "{all:?}");
        assert_eq!(all[0].address, "dir.example.com:7700");
        assert_eq!(
            (all[0].fingerprint, &all[0].name[..]),
            (Some([7; 32]), "Dave's")
        );
        let d = folder("online-kept");
        let mut o = Online::new(&d);
        o.add(" 192.0.2.1 ").unwrap();
        assert!(o.add("192.0.2.1:7700").unwrap_err().contains("already"));
        assert!(o.add("1.2").is_err());
        assert_eq!(Online::new(&d).directories()[0].address, "192.0.2.1:7700");
        o.remove(0);
        assert!(Online::new(&d).all.is_empty());
    }

    #[test]
    fn a_zone_at_the_directorys_address() {
        let z = Listed {
            port: 7651,
            ..Default::default()
        };
        let at = |t: &str| Target::read(t, PORT).unwrap();
        assert_eq!(
            target(&z, &at("dir.example.com")),
            Some(at("dir.example.com:7651"))
        );
        assert_eq!(target(&z, &at("192.0.2.1:9")), Some(at("192.0.2.1:7651")));
        let z = Listed {
            address: "a.ply.gg:41000".into(),
            ..z
        };
        assert_eq!(target(&z, &at("192.0.2.1")), Some(at("a.ply.gg:41000")));
        let z = Listed {
            address: "no good".into(),
            ..z
        };
        assert_eq!(target(&z, &at("192.0.2.1")), None);
    }

    /// A real directory with a zone in it; then another directory in its
    /// place.
    #[test]
    fn zones_show_up_with_their_ping_and_a_changed_directory_is_told() {
        let d = folder("online-real");
        let set = directory::Settings {
            name: "Dave's".into(),
            port: 49250,
            ..Default::default()
        };
        let dir = directory::start(&d.join("a"), &set).unwrap();
        let id = Identity::make().unwrap();
        let mut outside = Server::start(&id, 49260).unwrap();
        let card = Card {
            name: "Night".into(),
            protocol: PROTOCOL,
            ..Default::default()
        };
        let wanted = Wanted {
            directories: vec!["127.0.0.1:49250".into()],
            ..Default::default()
        };
        let who = (outside.port(), id.fingerprint());
        let mut z = Listing::new(who, card, Box::new(|| 5), wanted);
        let mut o = Online::new(&d.join("game"));
        o.add("localhost:49250").unwrap();
        let began = Instant::now();
        let mut doors: Vec<Box<dyn Link>> = Vec::new();
        let mut run = |o: &mut Online, done: &dyn Fn(&Online) -> bool| loop {
            if done(o) {
                break;
            }
            assert!(
                began.elapsed() < Duration::from_secs(40),
                "{:?} {:?}",
                o.directories(),
                o.zones()
            );
            o.tick();
            z.tick((began.elapsed().as_millis() / 10) as u32);
            doors.extend(outside.accept());
            for l in &mut doors {
                if let Some(LinkEvent::Message(m)) = l.poll() {
                    match net::directory::read_question(&m) {
                        Some(t) => l.send(true, z.answer(&t).to_vec()),
                        None => l.send(true, ToClient::Files(vec![]).encode()),
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(3));
        };
        run(&mut o, &|o| o.zones().iter().any(|z| z.ping.is_some()));
        let zones = o.zones();
        assert_eq!((zones.len(), zones[0].card.players), (1, 5));
        assert_eq!(zones[0].target.text(), format!("localhost:{}", who.0));
        let s = &o.directories()[0];
        assert_eq!((&s.name[..], s.zones, &s.state), ("Dave's", 1, &Ok(true)));
        o.rest();
        assert_eq!(o.zones().len(), 1, "still to be seen at once next time");
        // Somebody else has the address now.
        drop(dir);
        let _dir = directory::start(&d.join("b"), &set).unwrap();
        let mut o = Online::new(&d.join("game"));
        run(&mut o, &|o| o.directories()[0].changed);
        assert!(o.zones().is_empty());
        o.trust(0);
        run(&mut o, &|o| o.directories()[0].state == Ok(true));
        let o = Online::new(&d.join("game"));
        assert_eq!(o.all[0].known.fingerprint, Some(_dir.fingerprint));
    }
}
