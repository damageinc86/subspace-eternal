//! A public zone in the directories its owner named: it connects to each,
//! says who it is, and stays connected as long as it runs.

use net::control::Wish;
use net::directory::{held, plain, Answer, Ask, Card, State, Token, MAX_ADDRESS, PORT};
use net::link::{Link, LinkEvent};
use net::quic::{connect_to, is_outside, Reach, Target};

/// Directories one zone is in at most.
pub const MOST_DIRECTORIES: usize = 8;
/// A sign of life this often, as the original.
const EVERY: u32 = 6000;
/// What changed is told after this long.
const SOON: u32 = 500;
/// Between two tries to reach one, at first and at most.
const AGAIN: u32 = 500;
const LONG: u32 = 6000;
/// One that doesn't answer for so long gives its place to another one of its network, as
/// among directories (owner, 2026-12-29).
const STAY: u32 = 100 * accounts::network::STAY;

/// Keeps what the owner changed.
pub type Changed = Box<dyn FnMut(&[String], &str) -> Result<(), String> + Send>;

pub struct Listed {
    /// As typed: an address or a name, with a port or without.
    pub directories: Vec<String>,
    /// Where players are to go; empty: where the zone is.
    pub address: String,
    pub changed: Changed,
}

impl Default for Listed {
    fn default() -> Self {
        Listed {
            directories: Vec::new(),
            address: String::new(),
            changed: Box::new(|_, _| Ok(())),
        }
    }
}

struct Announcer {
    name: String,
    link: Option<Box<dyn Link>>,
    token: Option<Token>,
    state: State,
    /// Told last, and when.
    told: Option<(Card, u32)>,
    /// When to try again, and how long to wait after that.
    again: Option<u32>,
    wait: u32,
    /// Not named by the owner: where the pilots are, or would go on. (Where
    /// it may lead.)
    extra: Option<Reach>,
    /// Since when it doesn't answer.
    gone: Option<u32>,
    /// It is one of the others, under another address.
    same: bool,
    since: Option<u32>,
}

impl Announcer {
    fn new(name: String) -> Announcer {
        Announcer {
            name,
            link: None,
            token: None,
            state: State::Connecting,
            told: None,
            again: None,
            wait: AGAIN,
            extra: None,
            gone: None,
            same: false,
            since: None,
        }
    }
}

pub struct Listing {
    port: u16,
    fingerprint: [u8; 32],
    card: Card,
    players: Box<dyn Fn() -> usize + Send>,
    address: String,
    changed: Changed,
    all: Vec<Announcer>,
    /// See [`Listing::also`].
    more: Vec<Announcer>,
    log: Vec<String>,
}

/// As it is kept: `Err` if it can't be an address.
pub fn directory_address(t: &str) -> Result<String, String> {
    whole(t, PORT)
}

/// With its port, as it is told to others.
fn whole(t: &str, port: u16) -> Result<String, String> {
    let t = Target::read(t, port)?.text();
    if t.len() > MAX_ADDRESS {
        return Err("That address is too long.".into());
    }
    Ok(t)
}

/// The address players are to use; empty is good too.
pub fn players_address(t: &str) -> Result<String, String> {
    if t.trim().is_empty() {
        return Ok(String::new());
    }
    whole(t, crate::FIRST_PORT)
}

impl Listing {
    pub fn new(
        (port, fingerprint): (u16, [u8; 32]),
        card: Card,
        players: Box<dyn Fn() -> usize + Send>,
        l: Listed,
    ) -> Listing {
        let mut new = Listing {
            port,
            fingerprint,
            card,
            players,
            address: l.address,
            changed: l.changed,
            all: Vec::new(),
            more: Vec::new(),
            log: Vec::new(),
        };
        // (What an older program kept and this one can't read is left out.)
        let good = l
            .directories
            .iter()
            .filter_map(|d| directory_address(d).ok());
        new.all = good.take(MOST_DIRECTORIES).map(Announcer::new).collect();
        new
    }

    /// One change, on top of how it is now.
    pub fn wish(&mut self, w: &Wish) -> Result<(), String> {
        let mut all: Vec<String> = self.all.iter().map(|a| a.name.clone()).collect();
        let mut address = self.address.clone();
        match w {
            Wish::Add(d) => all.push(d.clone()),
            Wish::Remove(d) => all.retain(|x| x != d),
            Wish::Address(a) => address.clone_from(a),
            // (The door sees to those.)
            Wish::Guests(_) | Wish::NewDatabase => return Ok(()),
        }
        self.change(&all, &address)
    }

    /// Other directories, or another address for players: from now on, and
    /// kept.
    fn change(&mut self, directories: &[String], address: &str) -> Result<(), String> {
        // (One that is kept and can't be read stays until it is set anew.)
        let address = match players_address(address) {
            Err(_) if address == self.address => self.address.clone(),
            a => a?,
        };
        let mut all: Vec<String> = Vec::new();
        for d in directories {
            let d = directory_address(d)?;
            if !all.contains(&d) {
                all.push(d);
            }
        }
        if all.len() > MOST_DIRECTORIES {
            return Err(format!(
                "A zone is in {MOST_DIRECTORIES} directories at most."
            ));
        }
        (self.changed)(&all, &address)?;
        let same = address == self.address;
        self.address = address;
        let mut old = std::mem::take(&mut self.all);
        self.all = (all.into_iter())
            .map(|d| {
                let known = old.iter().position(|a| a.name == d);
                match known {
                    Some(i) if same => old.swap_remove(i),
                    _ => Announcer::new(d),
                }
            })
            .collect();
        for a in &mut old {
            if let Some(l) = &mut a.link {
                l.close("");
            }
        }
        Ok(())
    }

    /// The zone is listed there too: if its directory is gone, players find it
    /// at the one that goes on with the pilots.
    pub fn also(&mut self, all: Vec<String>, reach: Reach) {
        let all: Vec<String> = (all.iter())
            .filter_map(|d| directory_address(d).ok())
            .filter(|d| !self.all.iter().any(|a| a.name == *d))
            .take(MOST_DIRECTORIES)
            .collect();
        self.more.retain_mut(|a| {
            let stays = all.contains(&a.name) && a.extra == Some(reach);
            if let (false, Some(l)) = (stays, &mut a.link) {
                l.close("");
            }
            stays
        });
        for d in all {
            if !self.more.iter().any(|a| a.name == d) {
                let mut a = Announcer::new(d);
                a.extra = Some(reach);
                self.more.push(a);
            }
        }
    }

    /// The same directory under two addresses gets the zone once.
    fn once(&mut self) {
        let who = |a: &Announcer| a.link.as_ref().and_then(|l| l.server());
        let mut known: Vec<_> = self.all.iter().filter_map(who).collect();
        for a in &mut self.more {
            let Some(w) = who(a) else { continue };
            a.same = known.contains(&w);
            if a.same {
                if let Some(mut l) = a.link.take() {
                    l.close("");
                }
                (a.token, a.told) = (None, None);
                // (Looked at again: the other may be gone then.)
                a.again = Some(a.since.unwrap_or(0).wrapping_add(LONG));
            }
            known.push(w);
        }
    }

    /// Somebody at our door asks for a token: what we say.
    pub fn answer(&self, t: &Token) -> [u8; 32] {
        let ours = self.all.iter().chain(&self.more);
        let ours = ours.into_iter().find(|a| a.token == Some(*t));
        let from = ours.and_then(|a| a.link.as_ref()?.server());
        from.map_or([0; 32], |f| held(t, &f))
    }

    /// The first: its pilots are the zone's.
    /// Those its owner chose.
    pub fn names(&self) -> Vec<String> {
        self.all.iter().map(|a| a.name.clone()).collect()
    }

    pub fn states(&self) -> Vec<(String, State)> {
        let all = self.all.iter();
        all.map(|a| (a.name.clone(), a.state.clone())).collect()
    }

    /// Those, and the other directories of the network it found by itself.
    pub fn everywhere(&self) -> Vec<(String, State)> {
        let more = self.more.iter().filter(|a| !a.same);
        let more = more.map(|a| (a.name.clone(), a.state.clone()));
        self.states().into_iter().chain(more).collect()
    }

    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.log)
    }

    pub fn leave(&mut self) {
        for a in self.all.iter_mut().chain(&mut self.more) {
            if let Some(l) = &mut a.link {
                l.close("");
            }
        }
        self.all.clear();
        self.more.clear();
    }

    pub fn tick(&mut self, now: u32) {
        self.card.players = (self.players)().min(9999) as u16;
        let named = self.all.len();
        self.all.append(&mut self.more);
        for i in 0..self.all.len() {
            let before = self.all[i].state.clone();
            self.one(i, now);
            let a = &self.all[i];
            if a.state != before && a.extra.is_some() {
                self.log.push(format!(
                    "another directory with the same pilots: {:?}",
                    a.state
                ));
            } else if a.state != before {
                // (Not where it is: that may be somebody's home.)
                self.log.push(format!("directory {}: {:?}", i + 1, a.state));
            }
        }
        self.more = self.all.split_off(named);
        self.once();
        self.replace(now);
    }

    /// One is gone for good: another one of its network, where the zone is listed already, has
    /// its place from now on.
    fn replace(&mut self, now: u32) {
        let gone = |a: &Announcer| a.gone.is_some_and(|t| now.wrapping_sub(t) >= STAY);
        let Some(i) = self.all.iter().position(gone) else {
            return;
        };
        // (Its word can't lead into a home: only what is outside is kept as if typed.)
        let good = |a: &&Announcer| {
            let outside =
                matches!(Target::read(&a.name, PORT), Ok(Target::At(t)) if is_outside(t.ip()));
            !a.same && a.state.is_listed() && (outside || a.extra == Some(Reach::Anywhere))
        };
        let Some(new) = self.more.iter().find(good).map(|a| a.name.clone()) else {
            return;
        };
        let mut all = self.names();
        all[i] = new;
        let address = self.address.clone();
        let said = match self.change(&all, &address) {
            Ok(()) => format!(
                "directory {}: gone for 7 days, another one has its place",
                i + 1
            ),
            Err(e) => format!("ERROR {e}"),
        };
        self.log.push(said);
        // (Not every tick, if it can't be kept.)
        if let Some(a) = self.all.get_mut(i).filter(|a| a.gone.is_some()) {
            a.gone = Some(now);
        }
    }

    fn one(&mut self, i: usize, now: u32) {
        if players_address(&self.address).is_err() {
            // Without it the real address would be listed.
            self.all[i].state = State::No(
                "\"Address players use\" can't be read. Set it again, or make it empty.".into(),
            );
            return;
        }
        let a = &mut self.all[i];
        let due = |t: Option<u32>| t.is_none_or(|t| now.wrapping_sub(t) as i32 >= 0);
        if a.link.is_none() {
            if !due(a.again) {
                return;
            }
            let made = Target::read(&a.name, PORT)
                .and_then(|t| connect_to(t, None, a.extra.unwrap_or(Reach::Anywhere)));
            match made {
                Ok(l) => {
                    (a.told, a.since) = (None, Some(now));
                    a.link = Some(Box::new(l));
                }
                Err(e) => {
                    a.state = State::No(e);
                    a.again = Some(now.wrapping_add(LONG));
                }
            }
            return;
        }
        let Some(l) = &mut a.link else { return };
        for _ in 0..20 {
            match l.poll() {
                None => break,
                Some(LinkEvent::Message(m)) => {
                    match Answer::decode(&m).inspect(|_| a.gone = None) {
                        Some(Answer::Token(t)) => (a.token, a.wait) = (Some(t), AGAIN),
                        Some(Answer::State(s)) => a.state = s,
                        _ => {}
                    }
                }
                Some(LinkEvent::Closed(why)) => {
                    let silent = why.is_empty() || why.starts_with("No answer");
                    if silent {
                        a.gone.get_or_insert(now);
                    }
                    a.state = State::No(if silent {
                        "No answer from that directory. Trying again.".into()
                    } else {
                        plain(&why, 300)
                    });
                    (a.link, a.token) = (None, None);
                    a.again = Some(now.wrapping_add(a.wait));
                    a.wait = (a.wait * 2).min(LONG);
                    return;
                }
            }
        }
        if a.told.is_none() {
            // (Of one the owner didn't name we first see whether it is one he
            // did.)
            let waits = a.extra.is_some() && due(a.since.map(|t| t.wrapping_add(SOON)));
            if a.extra.is_none() || waits && l.server().is_some() {
                let hello = Ask::Announce {
                    port: self.port,
                    fingerprint: self.fingerprint,
                    address: self.address.clone(),
                    card: self.card.clone(),
                };
                l.send(true, hello.encode());
                a.told = Some((self.card.clone(), now));
            }
            return;
        }
        let news = a.told.as_ref().is_none_or(|(card, at)| {
            let since = now.wrapping_sub(*at);
            since >= EVERY || since >= SOON && *card != self.card
        });
        if news {
            l.send(true, Ask::Card(self.card.clone()).encode());
            a.told = Some((self.card.clone(), now));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A kept address that can't be read must not mean "none": then the
    /// real one would be listed.
    #[test]
    fn an_unreadable_address_isnt_no_address() {
        let listed = Listed {
            directories: vec!["127.0.0.1:1025".into()],
            address: "a ply gg".into(),
            ..Default::default()
        };
        let mut l = Listing::new((7650, [1; 32]), Card::default(), Box::new(|| 0), listed);
        for now in 0..1000 {
            l.tick(now);
        }
        assert!(l.all[0].link.is_none());
        assert!(matches!(&l.states()[0].1, State::No(w) if w.contains("Set it again")));
        l.wish(&Wish::Address(String::new())).unwrap();
        l.tick(1001);
        assert!(l.all[0].link.is_some());
    }

    /// Away for a while it keeps its place; after a week another one has it.
    #[test]
    fn one_gone_for_a_week_is_replaced() {
        let kept = std::sync::Arc::<std::sync::Mutex<Vec<String>>>::default();
        let k = kept.clone();
        let listed = Listed {
            directories: vec!["192.0.2.1".into(), "192.0.2.2".into()],
            changed: Box::new(move |d, _| {
                *k.lock().unwrap() = d.to_vec();
                Ok(())
            }),
            ..Default::default()
        };
        let mut l = Listing::new((7650, [1; 32]), Card::default(), Box::new(|| 0), listed);
        l.also(
            vec!["8.8.8.8:7700".into(), "9.9.9.9:7700".into()],
            Reach::Outside,
        );
        l.all[0].gone = Some(500);
        l.replace(500 + STAY);
        assert_eq!(l.names()[0], "192.0.2.1:7700", "no other one has the zone");
        l.more[1].state = State::Listed;
        l.replace(499 + STAY);
        assert!(kept.lock().unwrap().is_empty());
        l.replace(500 + STAY);
        assert_eq!(l.names(), ["9.9.9.9:7700", "192.0.2.2:7700"]);
        assert_eq!(*kept.lock().unwrap(), l.names());
    }

    #[test]
    fn what_is_typed_is_checked_and_kept() {
        let kept = std::sync::Arc::<std::sync::Mutex<Vec<(Vec<String>, String)>>>::default();
        let k = kept.clone();
        let listed = Listed {
            directories: vec!["192.0.2.1".into(), "not an address".into()],
            address: "???".into(),
            changed: Box::new(move |d, a| {
                if a.starts_with("full") {
                    return Err("The disk is full.".into());
                }
                k.lock().unwrap().push((d.to_vec(), a.into()));
                Ok(())
            }),
        };
        let mut l = Listing::new((7650, [1; 32]), Card::default(), Box::new(|| 3), listed);
        assert_eq!(l.states(), [("192.0.2.1:7700".into(), State::Connecting)]);
        let d = |all: &[&str]| all.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        l.change(
            &d(&["dir.example.com", "dir.example.com:7700"]),
            " a.ply.gg:41000 ",
        )
        .unwrap();
        assert_eq!(
            kept.lock().unwrap()[0],
            (d(&["dir.example.com:7700"]), "a.ply.gg:41000".into())
        );
        assert!(l.change(&d(&["1.2.3"]), "").is_err());
        assert!(l.change(&[], "x y").is_err());
        assert!(l.change(&[], "full.example.com").is_err());
        let many: Vec<String> = (0..9).map(|i| format!("d{i}.example.com")).collect();
        assert!(l.change(&many, "").is_err());
        assert_eq!(l.states().len(), 1, "as it was");
        // Two wishes at once, one after the other.
        l.wish(&Wish::Address("b.ply.gg:1024".into())).unwrap();
        l.wish(&Wish::Add("192.0.2.9".into())).unwrap();
        l.wish(&Wish::Remove("dir.example.com:7700".into()))
            .unwrap();
        assert_eq!(
            kept.lock().unwrap().last().unwrap(),
            &(d(&["192.0.2.9:7700"]), "b.ply.gg:1024".into())
        );
        // With its port it would be too long to be read again.
        let long = "x".repeat(MAX_ADDRESS - 3);
        assert!(l.wish(&Wish::Address(long)).is_err());
        assert_eq!(l.answer(&[0; 32]), [0; 32]);
    }
}
