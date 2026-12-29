//! Online Zones: the directories the player knows, and the zones that point
//! to them (`net::directory`). Everything here only looks; joining is
//! [`super::Lan`]'s.

use net::cert::Fingerprint;
use net::directory::{plain, Answer, Ask, Card, Health, Listed, MAX_ADDRESS, MAX_NAME, PORT};
use net::link::{Link, LinkEvent};
use net::msg::{ToServer, PROTOCOL};
use net::quic::{connect_to, is_outside, Reach, Target};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const FILE: &str = "directories.txt";
pub const MOST_DIRECTORIES: usize = 20;
/// Zones shown at most, whatever a directory says.
const MOST_ZONES: usize = 1000;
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
    /// Not in the player's list: the pilots' database is there, or would go
    /// on there. (Where it may lead.)
    extra: Option<Reach>,
    health: Option<Health>,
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
            extra: None,
            health: None,
        }
    }
}

/// One zone at one address: directories may name several for it.
type Place = (Fingerprint, Target);

struct Ping {
    /// Milliseconds; none: it didn't answer.
    ms: Option<u32>,
    at: Instant,
}

struct Probe {
    place: Place,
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
    /// Where going there may lead.
    pub reach: Reach,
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
    /// Of its network, as it said last.
    pub health: Option<Health>,
}

pub struct Online {
    file: PathBuf,
    all: Vec<Directory>,
    pings: HashMap<Place, Ping>,
    probes: Vec<Probe>,
    /// The zones as last put together; none: something changed.
    shown: Option<Vec<Found>>,
    /// Names of directories to keep, and since when.
    unsaved: Option<Instant>,
    /// When we looked last which zones are due for a ping.
    looked: Option<Instant>,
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
        let text = net::veil::read(&file, Default::default()).unwrap_or_default();
        let known = read(&String::from_utf8_lossy(&text)).into_iter();
        Online {
            file,
            all: known.map(Directory::new).collect(),
            pings: HashMap::new(),
            probes: Vec::new(),
            shown: None,
            unsaved: None,
            looked: None,
        }
    }

    fn save(&self) -> Result<(), String> {
        let mut t = String::from("; Directories of online zones: address | who it is | name\n");
        for d in self.all.iter().filter(|d| d.extra.is_none()) {
            let k = &d.known;
            let f = k.fingerprint.as_ref().map_or(String::new(), hex);
            t += &format!("{} | {f} | {}\n", k.address, k.name);
        }
        net::veil::write(&self.file, Default::default(), t.as_bytes())
    }

    fn keep(&mut self) {
        self.unsaved = None;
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
        self.all
            .retain(|d| d.extra.is_none() || d.known.address != address);
        if self.all.iter().any(|d| d.known.address == address) {
            return Err("That directory is in your list already.".into());
        }
        if self.own().count() >= MOST_DIRECTORIES {
            return Err(format!("Up to {MOST_DIRECTORIES} directories."));
        }
        self.all.push(Directory::new(Known {
            address,
            fingerprint: None,
            name: String::new(),
        }));
        self.save()
    }

    fn own(&self) -> impl Iterator<Item = &Directory> {
        self.all.iter().filter(|d| d.extra.is_none())
    }

    /// Where the pilots are kept or would go on: zones are looked for there
    /// too, so that they are found when the player's directory is gone.
    pub fn also(&mut self, places: &[String]) {
        let home =
            |d: &Directory| Target::read(&d.known.address, PORT).is_ok_and(|t| super::is_home(&t));
        let reach = if self.own().any(home) {
            Reach::Anywhere
        } else {
            Reach::Outside
        };
        let read = |p: &String| Target::read(p, PORT).ok().map(|t| t.text());
        let places: Vec<String> = places.iter().filter_map(read).collect();
        self.all.retain(|d| {
            d.extra.is_none() || d.extra == Some(reach) && places.contains(&d.known.address)
        });
        for address in places.into_iter().take(MOST_DIRECTORIES) {
            if !self.all.iter().any(|d| d.known.address == address) {
                let mut d = Directory::new(Known {
                    address,
                    fingerprint: None,
                    name: String::new(),
                });
                d.extra = Some(reach);
                self.all.push(d);
            }
        }
        self.shown = None;
    }

    /// Where they are, for whoever asks them something else.
    pub fn addresses(&self) -> Vec<String> {
        self.own().map(|d| d.known.address.clone()).collect()
    }

    pub fn remove(&mut self, address: &str) {
        self.all
            .retain(|d| d.extra.is_some() || d.known.address != address);
        self.shown = None;
        self.keep();
    }

    /// The one that answers now is the right one.
    pub fn trust(&mut self, address: &str) {
        let d = self.all.iter_mut().find(|d| d.known.address == address);
        let Some(d) = d else { return };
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
            // (The one we know may be back next time.)
            if d.other.take().is_some() {
                d.wrong = None;
            }
        }
        self.probes.clear();
        if self.unsaved.is_some() {
            self.keep();
        }
    }

    /// Every frame while the window is open.
    pub fn tick(&mut self) {
        let now = Instant::now();
        for d in &mut self.all {
            let news = d.tick(now);
            if news.zones {
                self.shown = None;
            }
            if news.kept {
                self.unsaved.get_or_insert(now);
            }
        }
        // (A directory that changes its name all the time can't keep the
        // disk busy.)
        if self.unsaved.is_some_and(|t| now - t >= EVERY) {
            self.keep();
        }
        self.ping(now);
    }

    /// The zones of all directories, each once, most players first.
    pub fn zones(&mut self) -> Vec<Found> {
        if let Some(z) = &self.shown {
            return z.clone();
        }
        let z = self.put_together();
        self.shown = Some(z.clone());
        z
    }

    /// Every zone at every address it is said to have.
    fn places(&self) -> Vec<Found> {
        let mut out = Vec::new();
        for d in &self.all {
            let Ok(at) = Target::read(&d.known.address, PORT) else {
                continue;
            };
            // A directory out there has no say about this home's network.
            let reach = if d.extra.is_none_or(|r| r == Reach::Anywhere) && super::is_home(&at) {
                Reach::Anywhere
            } else {
                Reach::Outside
            };
            for z in &d.zones {
                let Some(target) = target(z, &at) else {
                    continue;
                };
                let inside = matches!(&target, Target::At(a) if !is_outside(a.ip()));
                if reach == Reach::Outside && inside && !z.address.is_empty() {
                    continue;
                }
                let place = (z.fingerprint, target);
                let ping = self.pings.get(&place).and_then(|p| p.ms);
                out.push(Found {
                    target: place.1,
                    fingerprint: z.fingerprint,
                    card: z.card.clone(),
                    ping,
                    // (Its own address the player typed himself.)
                    reach: if z.address.is_empty() {
                        Reach::Anywhere
                    } else {
                        reach
                    },
                });
            }
        }
        out.truncate(4 * MOST_ZONES);
        out
    }

    fn put_together(&self) -> Vec<Found> {
        // Of several places of a zone, the first that answers.
        let mut at: HashMap<Fingerprint, usize> = HashMap::new();
        let mut out: Vec<Found> = Vec::new();
        for z in self.places() {
            match at.get(&z.fingerprint) {
                Some(i) if out[*i].ping.is_none() && z.ping.is_some() => out[*i] = z,
                Some(_) => {}
                None => {
                    at.insert(z.fingerprint, out.len());
                    out.push(z);
                }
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
        let all = self.own();
        all.map(|d| Shown {
            address: d.known.address.clone(),
            name: d.known.name.clone(),
            zones: d.zones.len(),
            state: match &d.wrong {
                Some(w) => Err(w.clone()),
                None => Ok(d.answered),
            },
            changed: d.other.is_some(),
            health: d.health.filter(|_| d.wrong.is_none()),
        })
        .collect()
    }

    /// How far away the zones are: a few at a time.
    fn ping(&mut self, now: Instant) {
        let mut probes = std::mem::take(&mut self.probes);
        let mut news = false;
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
            self.pings.insert(p.place.clone(), Ping { ms, at: now });
            news = true;
            false
        });
        self.probes = probes;
        if news {
            self.shown = None;
        }
        if self.probes.len() >= PINGS_AT_ONCE {
            return;
        }
        // Looked for now and then only: it can be a long list.
        if !news
            && self
                .looked
                .is_some_and(|t| now - t < Duration::from_millis(500))
        {
            return;
        }
        self.looked = Some(now);
        self.pings.retain(|_, p| now - p.at < 5 * PING_EVERY);
        let places = self.places();
        let due = places.into_iter().filter(|z| {
            let place = (z.fingerprint, z.target.clone());
            z.card.protocol == PROTOCOL
                && !self.probes.iter().any(|p| p.place == place)
                && (self.pings.get(&place)).is_none_or(|p| now - p.at >= PING_EVERY)
        });
        let next: Vec<Found> = due.take(PINGS_AT_ONCE - self.probes.len()).collect();
        for z in next {
            let place = (z.fingerprint, z.target.clone());
            match connect_to(z.target, Some(z.fingerprint), z.reach) {
                Ok(l) => self.probes.push(Probe {
                    place,
                    link: Box::new(l),
                    began: now,
                    asked: None,
                }),
                Err(_) => {
                    self.pings.insert(place, Ping { ms: None, at: now });
                }
            }
        }
    }
}

/// What came of a look at a directory.
#[derive(Default)]
struct News {
    /// Its zones changed.
    zones: bool,
    /// Something that is kept did.
    kept: bool,
}

impl Directory {
    fn tick(&mut self, now: Instant) -> News {
        let mut news = News::default();
        let since = self.asked.map(|t| now - t);
        let Some(l) = &mut self.link else {
            if self.other.is_none() && since.is_none_or(|s| s >= AGAIN) {
                self.asked = Some(now);
                self.coming.clear();
                let to = Target::read(&self.known.address, PORT);
                match to.and_then(|t| connect_to(t, None, self.extra.unwrap_or(Reach::Anywhere))) {
                    Ok(mut l) => {
                        l.send(true, Ask::List.encode());
                        self.link = Some(Box::new(l));
                    }
                    Err(e) => self.wrong = Some(e),
                }
            }
            return news;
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
                    news.zones = true;
                    return news;
                }
            };
            // Who is it? The first one there is remembered.
            let who = l.server();
            if who.is_none() || self.known.fingerprint.is_some_and(|f| Some(f) != who) {
                l.close("");
                self.link = None;
                self.zones.clear();
                news.zones = true;
                self.other = who;
                self.wrong = Some("another directory answers there than before".into());
                return news;
            }
            let Some(Answer::Zones {
                directory,
                first,
                last,
                health,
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
                let zones = std::mem::take(&mut self.coming);
                news.zones |= zones != self.zones;
                self.zones = zones;
                (self.answered, self.wrong) = (true, None);
                self.health = health;
            }
            if self.known.fingerprint != who || self.known.name != directory {
                (self.known.fingerprint, self.known.name) = (who, directory);
                news.kept = self.extra.is_none();
            }
        }
        if since.is_none_or(|s| s >= EVERY) {
            l.send(true, Ask::List.encode());
            self.asked = Some(now);
        }
        news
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
        o.remove("192.0.2.1:7700");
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

    /// What one directory says wrongly doesn't hide what another says
    /// rightly, and none leads into the player's home.
    #[test]
    fn a_bad_directory_does_little_harm() {
        let mut o = Online::new(&folder("online-bad"));
        o.add("192.0.2.1").unwrap();
        o.add("192.0.2.2").unwrap();
        let z = |f: u8, address: &str| Listed {
            address: address.into(),
            port: 7650,
            fingerprint: [f; 32],
            card: Card {
                protocol: PROTOCOL,
                ..Default::default()
            },
        };
        o.all[0].zones = vec![
            z(1, "no good"),
            z(2, "198.51.100.66:7650"),
            z(3, "192.168.1.1:7650"),
            z(4, "router.lan:7650"),
        ];
        o.all[1].zones = vec![z(1, "203.0.113.1:7650"), z(2, "203.0.113.2:7650")];
        let at = |o: &mut Online, f: u8| {
            let all = o.zones().into_iter();
            let mut all = all.filter(|z| z.fingerprint == [f; 32]);
            all.next().map(|z| (z.target.text(), z.reach))
        };
        let out = |t: &str| Some((t.to_owned(), Reach::Outside));
        assert_eq!(at(&mut o, 1), out("203.0.113.1:7650"));
        assert_eq!(at(&mut o, 2), out("198.51.100.66:7650"));
        assert_eq!(at(&mut o, 3), None);
        assert_eq!(
            at(&mut o, 4),
            out("router.lan:7650"),
            "looked up, then refused"
        );
        // The one that answers is taken.
        let real = Target::read("203.0.113.2:7650", 1).unwrap();
        let ping = Ping {
            ms: Some(20),
            at: Instant::now(),
        };
        o.pings.insert(([2; 32], real), ping);
        o.shown = None;
        assert_eq!(at(&mut o, 2), out("203.0.113.2:7650"));
        // At home it may.
        let mut o = Online::new(&folder("online-home"));
        o.add("192.168.1.5").unwrap();
        o.all[0].zones = vec![z(3, "192.168.1.30:7650")];
        assert_eq!(at(&mut o, 3).unwrap().1, Reach::Anywhere);
    }

    /// A real directory with a zone in it; then another directory in its
    /// place.
    #[test]
    fn zones_show_up_with_their_ping_and_a_changed_directory_is_told() {
        let d = folder("online-real");
        let set = directory::Settings {
            name: "Dave's".into(),
            port: 29250,
            ..Default::default()
        };
        let dir = directory::start(&d.join("a"), &set).unwrap();
        let id = Identity::make().unwrap();
        let mut outside = Server::start(&id, 29260).unwrap();
        let card = Card {
            name: "Night".into(),
            protocol: PROTOCOL,
            ..Default::default()
        };
        let wanted = Wanted {
            directories: vec!["127.0.0.1:29250".into()],
            ..Default::default()
        };
        let who = (outside.port(), id.fingerprint());
        let mut z = Listing::new(who, card, Box::new(|| 5), wanted);
        let mut o = Online::new(&d.join("game"));
        o.add("localhost:29250").unwrap();
        let began = Instant::now();
        let mut doors: Vec<Box<dyn Link>> = Vec::new();
        let mut run = |o: &mut Online, done: &dyn Fn(&mut Online) -> bool| loop {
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
        o.trust("localhost:29250");
        run(&mut o, &|o| o.directories()[0].state == Ok(true));
        let o = Online::new(&d.join("game"));
        assert_eq!(o.all[0].known.fingerprint, Some(_dir.fingerprint));
    }
}
