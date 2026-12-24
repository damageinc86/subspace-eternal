//! LAN play (owner, 2026-12-23): LAN beacons deployed from the hangar's
//! Deployment station, the Local VS. list of beacons on the network, and
//! being in one. Design: `docs/superpowers/specs/2026-12-23-lan-play-design.md`.
//!
//! [`Lan`] holds all of it for the main loop, which only shows windows and
//! passes on what was chosen.

pub mod dialog;
pub mod host;
mod orders;
pub mod profile;
pub mod session;
mod wire;

use crate::freeze_log::event;
use crate::hangar::panels::{Lists, Row};
use crate::library::Library;
use dialog::{Answer, Dialog, Then};
use net::cert::{short, Identity};
use net::discovery::{Finder, Notice, Responder};
use net::link::{Link, LinkEvent};
use net::msg::{ToClient, ToServer, Who, PROTOCOL};
use net::quic::Target;
use profile::Profile;
use server::Beacon;
use session::{Session, Welcome};
use sim::settings::ShipKind;
use std::hash::{BuildHasher, Hasher};
use std::net::{Ipv4Addr, SocketAddrV4};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Zones that need no download: (key, name).
pub const BUILT_IN: [(&str, &str); 2] = [("svs", "SVS"), ("trench", "Trench Wars")];

/// A number nobody else has (the system seeds these for us).
fn random() -> u64 {
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// How a beacon of built-in zone `zone` runs.
pub fn config(zone: &str, host_secret: u128) -> Result<server::Config, String> {
    let lib = Library::builtin();
    let c = crate::zonecrate::parse(lib.crates.get(zone).ok_or("There is no such zone.")?)?;
    Ok(server::Config {
        zone: zone.to_owned(),
        zone_name: BUILT_IN
            .iter()
            .find(|(k, _)| *k == zone)
            .map_or(c.name.clone(), |(_, n)| (*n).to_owned()),
        version: VERSION.to_owned(),
        host_secret,
    })
}

/// A beacon this game runs.
struct Deployed {
    beacon: Beacon,
    zone_name: String,
}

/// What a line of the Local VS. window does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// `bool`: our own beacon.
    Join(Target, net::cert::Fingerprint, bool),
    Address,
    Name,
    Nothing,
}

/// On the way in.
struct Joining {
    link: Box<dyn Link>,
    /// Let in: what comes after waits for [`Lan::enter`].
    let_in: bool,
}

pub struct Lan {
    dir: PathBuf,
    profile: Profile,
    identity: Option<Identity>,
    /// This run of the game, to tell its own beacons from a copied game's.
    run: u64,
    secret: u128,
    beacons: Vec<Deployed>,
    notices: Arc<Mutex<Vec<Notice>>>,
    responder: Option<Responder>,
    /// Why other computers can't find our beacons by themselves.
    hidden: bool,
    /// The address to tell friends, looked up now and then.
    address: Option<(Instant, Option<Ipv4Addr>)>,
    /// Beacons still saying goodbye.
    closing: Vec<std::thread::JoinHandle<()>>,
    /// Yes was the answer to quitting.
    quit_agreed: bool,
    /// The dialog has just opened: letters typed before aren't meant for it.
    fresh: bool,
    finder: Option<Finder>,
    joining: Option<Joining>,
    pub session: Option<Session>,
    pub dialog: Option<Dialog>,
    /// What Local VS.'s lines do, as last shown.
    picks: Vec<Pick>,
    own_crates: Vec<String>,
    started: Instant,
}

/// What the main loop must do after a choice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// Fly to a beacon: show the join screen.
    Fly,
    /// Show the list of deployed beacons.
    Beacons,
    Quit,
}

/// "192.168.1.20", "192.168.1.20:7650" or a computer's name.
fn read_address(text: &str) -> Result<Target, String> {
    let t = text.trim();
    let bad =
        || format!("\"{t}\" isn't an address. It looks like 192.168.1.20 or 192.168.1.20:7650.");
    if t.is_empty() {
        return Err(bad());
    }
    if let Ok(a) = t.parse::<SocketAddrV4>() {
        return Ok(Target::At(a.into()));
    }
    if let Ok(a) = t.parse::<Ipv4Addr>() {
        return Ok(Target::At((a, server::FIRST_PORT).into()));
    }
    let (name, port) = match t.rsplit_once(':') {
        Some((n, p)) => (n, p.parse().map_err(|_| bad())?),
        None => (t, server::FIRST_PORT),
    };
    // An address with something missing or mistyped isn't a name.
    if !name.contains(|c: char| c.is_ascii_alphabetic()) {
        return Err(bad());
    }
    Ok(Target::Name(name.to_owned(), port))
}

impl Lan {
    pub fn new(base: &Path) -> Lan {
        let dir = base.join("lan");
        Lan {
            profile: Profile::load(&dir),
            dir,
            identity: None,
            run: random(),
            secret: (u128::from(random()) << 64 | u128::from(random())).max(1),
            beacons: Vec::new(),
            notices: Arc::default(),
            responder: None,
            hidden: false,
            address: None,
            closing: Vec::new(),
            quit_agreed: false,
            fresh: true,
            finder: None,
            joining: None,
            session: None,
            dialog: None,
            picks: Vec::new(),
            own_crates: Vec::new(),
            started: Instant::now(),
        }
    }

    /// Developer options (screenshots, and two games on one computer):
    /// SSR_LAN_NAME=<name>, SSR_LAN_DEPLOY=<zone key>, SSR_LAN_JOIN=<address>,
    /// SSR_LAN_SPOT=x,y (start on that tile),
    /// SSR_LAN=name|address|firewall|quit|note (a dialog).
    pub fn dev_start(&mut self, ship: ShipKind) -> Option<Next> {
        let var = |k: &str| std::env::var(k).ok();
        if let Some(n) = var("SSR_LAN_NAME") {
            self.profile.name = server::name::clean(&n);
            self.profile.firewall_told = true;
        }
        if let Some(key) = var("SSR_LAN_DEPLOY") {
            self.go(Then::Deploy(key));
        }
        self.dialog = match var("SSR_LAN").as_deref() {
            Some("name") => Some(Dialog::name("Dave", Then::Nothing)),
            Some("address") => Some(Dialog::address()),
            Some("firewall") => Some(Dialog::firewall(Then::Nothing)),
            Some("quit") => Some(Dialog::Quit { inside: 2 }),
            Some("note") => Some(Dialog::note("Local VS.", server::SHUT_DOWN)),
            _ => self.dialog.take(),
        };
        let to = read_address(&var("SSR_LAN_JOIN")?).ok()?;
        // With SSR_LAN_DEPLOY it is our own beacon: we are its host.
        let own = !self.beacons.is_empty();
        self.go(Then::Join(to, None, own, ship))
    }

    /// This computer's clock, in hundredths of a second.
    pub fn now(&self) -> u32 {
        (self.started.elapsed().as_millis() / 10) as u32
    }

    /// The dialog's keys and clicks this frame, if one is open.
    pub fn update_dialog(&mut self, kb: &crate::controls::Keyboard) -> Option<Answer> {
        let d = self.dialog.as_mut()?;
        if std::mem::take(&mut self.fresh) {
            while macroquad::prelude::get_char_pressed().is_some() {}
            return None;
        }
        d.update(kb)
    }

    /// Every frame. `looking`: Local VS. is open.
    pub fn frame(&mut self, looking: bool) {
        if self.dialog.is_none() {
            self.fresh = true;
        }
        self.closing.retain(|t| !t.is_finished());
        for d in &self.beacons {
            for l in d.beacon.take_log() {
                event(format_args!("beacon {}: {l}", d.beacon.port()));
            }
        }
        let failed = self.beacons.iter().position(|d| !d.beacon.running());
        if let Some(i) = failed {
            let d = self.beacons.remove(i);
            event(format_args!("ERROR beacon {} stopped", d.beacon.port()));
            self.dialog = Some(Dialog::note(
                "LAN beacon stopped",
                &format!(
                    "The LAN beacon \"{}\" stopped because of a mistake in the game. The \
                     session log says more.",
                    d.zone_name
                ),
            ));
        }
        self.publish();
        match (looking, &mut self.finder) {
            (true, Some(f)) => {
                let before = f.found().len();
                f.tick();
                if f.found().len() != before {
                    for b in f.found() {
                        event(format_args!(
                            "lan: sees \"{}\" of {} at {} (version {}, {} players, {} ms, {})",
                            b.notice.zone_name,
                            b.notice.host,
                            b.address,
                            b.notice.version,
                            b.notice.players,
                            b.ping,
                            short(&b.notice.fingerprint)
                        ));
                    }
                }
            }
            (true, none) => {
                event("lan: looking for beacons");
                *none = Some(Finder::new());
            }
            (false, f) => *f = None,
        }
    }

    /// What we answer to those who look.
    fn publish(&mut self) {
        let host = if self.profile.name.is_empty() {
            "?"
        } else {
            &self.profile.name
        };
        let fingerprint = self
            .identity
            .as_ref()
            .map_or([0; 32], Identity::fingerprint);
        let list = self
            .beacons
            .iter()
            .map(|d| Notice {
                port: d.beacon.port(),
                protocol: PROTOCOL,
                version: VERSION.into(),
                zone_name: d.zone_name.clone(),
                host: host.into(),
                players: d.beacon.players() as u16,
                fingerprint,
                run: self.run,
            })
            .collect();
        if let Ok(mut n) = self.notices.lock() {
            *n = list;
        }
    }

    /// The windows' lines. `own`: the player's own crates (their names).
    pub fn lists(&mut self, own: Vec<String>) -> Lists {
        self.own_crates = own;
        let mut local = Vec::new();
        self.picks.clear();
        let found = self.finder.as_ref().map_or(&[][..], |f| f.found());
        for f in found {
            let n = &f.notice;
            // Our own: our number, answered by this very computer.
            let own = n.run == self.run && f.address.ip().is_loopback();
            let mine = if own { " (you)" } else { "" };
            let mut text = format!(
                "{:<23} host: {:<23} {:>3} player{}",
                server::name::clean(&n.zone_name),
                format!("{}{mine}", server::name::clean(&n.host)),
                n.players,
                if n.players == 1 { " " } else { "s" },
            );
            if n.protocol == PROTOCOL {
                text += &format!("  {} ms", f.ping);
                local.push(Row::on(text));
                self.picks
                    .push(Pick::Join(f.address.into(), n.fingerprint, own));
            } else {
                local.push(Row::off(format!(
                    "{text}  Different version: {}",
                    n.version
                )));
                self.picks.push(Pick::Nothing);
            }
        }
        if found.is_empty() {
            local.push(Row::off(
                "Looking for LAN beacons on your network...".into(),
            ));
            self.picks.push(Pick::Nothing);
        }
        local.push(Row::on("Enter an address...".into()));
        self.picks.push(Pick::Address);
        local.push(Row::on(if self.profile.name.is_empty() {
            "Choose your player name...".into()
        } else {
            format!("Your name: {}  (change)", self.profile.name)
        }));
        self.picks.push(Pick::Name);

        let deploy = BUILT_IN
            .iter()
            .map(|(_, n)| Row::on(format!("{n}  (built in)")))
            .chain(
                self.own_crates
                    .iter()
                    .map(|n| Row::off(format!("{n}  (own crates: in a later test build)"))),
            )
            .collect();

        let address = match self.address {
            Some((at, a)) if at.elapsed().as_secs() < 3 => a,
            _ => {
                let a = net::discovery::own_address();
                self.address = Some((Instant::now(), a));
                a
            }
        };
        let note: &[&str] = if self.beacons.is_empty() {
            &[]
        } else if self.hidden {
            &["Others can't find these by themselves: they must enter the address."]
        } else if self.responder.as_ref().is_some_and(|r| r.asked() == 0) {
            &[
                "No other computer has looked for beacons yet. If a friend has Local VS.",
                "open and sees nothing: open the Start menu, type \"Allow an app through",
                "Windows Firewall\", press Change settings, and tick both boxes beside",
                "subspace-eternal.",
            ]
        } else {
            &[]
        };
        let beacons = self
            .beacons
            .iter()
            .map(|d| Row {
                text: format!(
                    "{:<20} {:>3} player{}  {}",
                    d.zone_name,
                    d.beacon.players(),
                    if d.beacon.players() == 1 { " " } else { "s" },
                    address.map_or("no network".into(), |a| format!("{a}:{}", d.beacon.port())),
                ),
                on: true,
                button: Some(dialog::SHUTDOWN_BUTTON),
            })
            .collect();
        Lists {
            local,
            deploy,
            beacons,
            beacons_note: note.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// A line of the Deploy window was chosen.
    pub fn choose_deploy(&mut self, line: usize) -> Option<Next> {
        let (key, _) = BUILT_IN.get(line)?;
        self.ask_name_then(Then::Deploy((*key).to_owned()))
    }

    /// A line of Local VS. was chosen, flying `ship`.
    pub fn choose_local(&mut self, line: usize, ship: ShipKind) -> Option<Next> {
        match self.picks.get(line)?.clone() {
            Pick::Nothing => None,
            Pick::Name => {
                self.dialog = Some(Dialog::name(&self.profile.name, Then::Nothing));
                None
            }
            Pick::Address => {
                self.dialog = Some(Dialog::address());
                None
            }
            Pick::Join(to, print, own) => {
                self.ask_name_then(Then::Join(to, Some(print), own, ship))
            }
        }
    }

    /// Nobody plays without a name: ask for it first if there is none.
    fn ask_name_then(&mut self, then: Then) -> Option<Next> {
        if self.profile.name.is_empty() {
            self.dialog = Some(Dialog::name(&self.profile.suggested, then));
            return None;
        }
        self.go(then)
    }

    fn go(&mut self, then: Then) -> Option<Next> {
        match then {
            Then::Nothing => None,
            Then::Deploy(key) => {
                if !self.profile.firewall_told {
                    self.dialog = Some(Dialog::firewall(Then::Deploy(key)));
                    return None;
                }
                match self.deploy(&key) {
                    Ok(()) => Some(Next::Beacons),
                    Err(e) => {
                        event(format_args!("ERROR lan: no beacon: {e}"));
                        self.dialog = Some(Dialog::note(
                            "No LAN beacon",
                            &format!("The LAN beacon couldn't be deployed: {e}."),
                        ));
                        None
                    }
                }
            }
            Then::Join(to, print, own, ship) => match self.join(to, print, own, ship) {
                Ok(()) => Some(Next::Fly),
                Err(e) => {
                    self.dialog = Some(Dialog::note("Local VS.", &e));
                    None
                }
            },
        }
    }

    /// The dialog was answered.
    pub fn answered(&mut self, answer: Answer, ship: ShipKind) -> Option<Next> {
        let d = self.dialog.take()?;
        match (d, answer) {
            (_, Answer::No) => None,
            (Dialog::Name { text, then }, Answer::Yes) => {
                let name = server::name::clean(&text);
                if name.is_empty() {
                    self.dialog = Some(Dialog::name("", then));
                    return None;
                }
                self.profile.name = name;
                self.save_profile();
                self.go(then)
            }
            (Dialog::Address { text }, Answer::Yes) => match read_address(&text) {
                Ok(to) => self.ask_name_then(Then::Join(to, None, false, ship)),
                Err(e) => {
                    self.dialog = Some(Dialog::note("Local VS.", &e));
                    None
                }
            },
            (Dialog::Firewall { then, .. }, Answer::Yes) => {
                self.profile.firewall_told = true;
                self.save_profile();
                self.go(then)
            }
            (Dialog::Quit { .. }, Answer::Yes) => {
                self.quit_agreed = true;
                Some(Next::Quit)
            }
            (Dialog::Note { .. }, Answer::Yes) => None,
        }
    }

    fn save_profile(&self) {
        if let Err(e) = self.profile.save(&self.dir) {
            event(format_args!("ERROR lan: player.txt not saved: {e}"));
        }
    }

    fn deploy(&mut self, key: &str) -> Result<(), String> {
        let config = config(key, self.secret)?;
        let identity = match &self.identity {
            Some(i) => i.clone(),
            None => Identity::load_or_make(&self.dir)?,
        };
        let zone_name = config.zone_name.clone();
        let zone = key.to_owned();
        let beacon = Beacon::start(config, &identity, move || {
            // Built-in zones are always sound (a test makes them all).
            Box::new(host::Host::new(&zone).expect("a built-in zone"))
        })?;
        event(format_args!(
            "lan: beacon \"{zone_name}\" ({key}) deployed on port {}, address {}, server {}",
            beacon.port(),
            net::discovery::own_address().map_or("none".into(), |a| a.to_string()),
            short(&identity.fingerprint())
        ));
        self.identity = Some(identity);
        self.beacons.push(Deployed { beacon, zone_name });
        self.publish();
        if self.responder.is_none() {
            // Once started it stays: with no beacons it answers nothing.
            match Responder::start(self.notices.clone()) {
                Ok(r) => self.responder = Some(r),
                Err(e) => event(format_args!("ERROR lan: can't answer those who look: {e}")),
            }
            self.hidden = self.responder.is_none();
        }
        Ok(())
    }

    /// Yes to "Do you really want to shut down this LAN beacon?".
    pub fn shut_down(&mut self, i: usize) {
        if i >= self.beacons.len() {
            return;
        }
        let d = self.beacons.remove(i);
        event(format_args!(
            "lan: beacon \"{}\" on port {} shut down, {} players inside, {} questions heard",
            d.zone_name,
            d.beacon.port(),
            d.beacon.players(),
            self.responder.as_ref().map_or(0, Responder::asked)
        ));
        self.publish();
        // Goodbyes may take a second: not on the game's time.
        d.beacon.stop();
        self.closing.push(std::thread::spawn(move || drop(d)));
    }

    /// Quitting would end beacons: ask first. True if it may quit now.
    pub fn may_quit(&mut self) -> bool {
        if std::mem::take(&mut self.quit_agreed) || self.beacons.is_empty() {
            return true;
        }
        let inside = self.beacons.iter().map(|d| d.beacon.players()).sum();
        self.dialog = Some(Dialog::Quit { inside });
        false
    }

    /// Something others depend on runs here (closing the window should ask).
    pub fn busy(&self) -> bool {
        !self.beacons.is_empty() || self.session.is_some()
    }

    fn join(
        &mut self,
        to: Target,
        print: Option<net::cert::Fingerprint>,
        own: bool,
        ship: ShipKind,
    ) -> Result<(), String> {
        self.leave();
        event(format_args!(
            "lan: joining {to:?} as \"{}\"",
            self.profile.name
        ));
        let mut link = net::quic::connect(to, print)?;
        let hello = ToServer::Hello {
            protocol: PROTOCOL,
            version: VERSION.into(),
            who: Who::Guest(self.profile.name.clone()),
            ship: ship.index() as u8,
            // Only our own beacon learns our secret.
            host_secret: if own { self.secret } else { 0 },
        };
        link.send(true, hello.encode());
        self.joining = Some(Joining {
            link: Box::new(link),
            let_in: false,
        });
        Ok(())
    }

    /// On the join screen: let in, refused, or still waiting. Let in, the
    /// rest of what the server says waits until [`Lan::enter`].
    pub fn poll_joining(&mut self) -> Option<Result<Welcome, String>> {
        let j = self.joining.as_mut().filter(|j| !j.let_in)?;
        let r = loop {
            match j.link.poll()? {
                LinkEvent::Message(m) => match Welcome::read(&m) {
                    Some(w) => break Ok(w),
                    // About somebody already inside: positions travel by a
                    // quicker way and can overtake the welcome. The welcome
                    // is followed by who is there, so nothing is missed.
                    None if ToClient::decode(&m).is_some() => {}
                    None => {
                        event(format_args!(
                            "ERROR lan: unreadable answer, {} bytes: {:02x?}",
                            m.len(),
                            &m[..m.len().min(32)]
                        ));
                        break Err("The beacon answered something this game can't read.".to_owned());
                    }
                },
                LinkEvent::Closed(why) if why.is_empty() => break Err(session::LOST.to_owned()),
                LinkEvent::Closed(why) => break Err(why),
            }
        };
        match &r {
            Ok(w) => {
                j.let_in = true;
                event(format_args!("lan: let in: {w:?}"));
            }
            Err(e) => {
                event(format_args!("lan: not let in: {e}"));
                self.joining = None;
            }
        }
        Some(r)
    }

    /// The join screen is done: into the zone.
    pub fn enter(&mut self, w: Welcome, ship: ShipKind) -> Result<crate::game::Game, String> {
        let j = self.joining.take().ok_or(session::LOST)?;
        let mut game = crate::game::Game::lan(&w.zone, ship, w.flying.freq, &w.name)?;
        if let Some((x, y)) = std::env::var("SSR_LAN_SPOT")
            .ok()
            .and_then(|v| v.split_once(',').map(|(x, y)| (x.parse(), y.parse())))
        {
            let (me, x, y) = (game.me, x.unwrap_or(512), y.unwrap_or(512));
            game.world.warp_to_tile(me, x, y, false);
        }
        event(format_args!("lan: in zone {} as \"{}\"", w.zone, w.name));
        self.session = Some(Session::new(j.link, w, self.now()));
        Ok(game)
    }

    /// Leave the beacon we're in or joining.
    pub fn leave(&mut self) {
        if let Some(mut j) = self.joining.take() {
            j.link.close("left");
            event("lan: gave up joining");
        }
        if let Some(mut s) = self.session.take() {
            s.leave();
            event(format_args!("lan: left {}", s.welcome.zone_name));
        }
    }
}

/// Quitting: every beacon starts its goodbyes at once, then all are waited
/// for.
impl Drop for Lan {
    fn drop(&mut self) {
        for d in &self.beacons {
            d.beacon.stop();
        }
        self.beacons.clear();
        for t in self.closing.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lan(name: &str) -> Lan {
        let d = std::env::temp_dir().join(format!("sse-lan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Lan::new(&d)
    }

    #[test]
    fn addresses() {
        let a = |t| {
            read_address(t).map(|a| match a {
                Target::At(a) => a.to_string(),
                Target::Name(n, p) => format!("{n}:{p}"),
            })
        };
        assert_eq!(a(" 192.168.1.20 ").unwrap(), "192.168.1.20:7650");
        assert_eq!(a("10.0.0.2:7651").unwrap(), "10.0.0.2:7651");
        assert_eq!(a("DAVES-PC").unwrap(), "DAVES-PC:7650");
        assert_eq!(a("daves-pc:7651").unwrap(), "daves-pc:7651");
        assert!(a("192.168.1").is_err() && a("192.168.1.300").is_err());
        assert!(a("").is_err() && a("1.2.3.4:x").is_err() && a("1.2.3.4:99999").is_err());
    }

    #[test]
    fn built_in_zones_can_be_run() {
        for (key, name) in BUILT_IN {
            let c = config(key, 5).unwrap();
            assert_eq!((c.zone.as_str(), c.zone_name.as_str()), (key, name));
            assert!(host::Host::new(key).is_ok());
        }
        assert!(config("nowhere", 5).is_err());
    }

    /// Name, firewall help, beacon, found, joined, shut down, over the real
    /// network code.
    #[test]
    fn deploy_find_join_and_shut_down() {
        let mut l = lan("all");
        let ship = ShipKind::Javelin;
        assert_eq!(l.choose_deploy(99), None);
        assert_eq!(l.choose_deploy(0), None);
        assert!(
            matches!(l.dialog, Some(Dialog::Name { .. })),
            "a name first"
        );
        assert_eq!(l.answered(Answer::Yes, ship), None);
        let Some(Dialog::Name { text, .. }) = &mut l.dialog else {
            panic!("an empty name isn't one");
        };
        *text = "Dave".into();
        assert_eq!(l.answered(Answer::Yes, ship), None);
        assert!(matches!(l.dialog, Some(Dialog::Firewall { .. })));
        assert!(l.beacons.is_empty(), "not before the help was read");
        assert_eq!(l.answered(Answer::Yes, ship), Some(Next::Beacons));
        assert_eq!(l.beacons[0].zone_name, "SVS");
        assert!(!l.may_quit() && matches!(l.dialog, Some(Dialog::Quit { inside: 0 })));
        assert_eq!(l.answered(Answer::No, ship), None);
        assert!(!l.may_quit(), "No was no");
        assert_eq!(l.answered(Answer::Yes, ship), Some(Next::Quit));
        assert!(l.may_quit() && !l.may_quit(), "yes counts once");
        l.dialog = None;

        // Our own beacon shows, found over the network code.
        let end = Instant::now() + std::time::Duration::from_secs(10);
        let line = loop {
            assert!(Instant::now() < end, "not found");
            l.frame(true);
            let lists = l.lists(vec!["Mine".into()]);
            assert!(lists.deploy.len() == 3 && !lists.deploy[2].on);
            assert_eq!(lists.beacons.len(), 1);
            let i = l
                .picks
                .iter()
                .position(|p| matches!(p, Pick::Join(_, _, true)));
            if let Some(i) = i {
                assert!(lists.local[i].text.contains("Dave (you)"));
                break i;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert_eq!(l.choose_local(line, ship), Some(Next::Fly));
        let w = loop {
            assert!(Instant::now() < end, "not let in");
            if let Some(r) = l.poll_joining() {
                break r.unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert!(w.host && w.name == "Dave" && w.flying.ship == ship.index() as u8);
        let mut game = l.enter(w, ship).unwrap();
        assert_eq!(game.kind(), ship);

        // A second player: what the beacon tells him about the first while
        // he still watches the join screen waits for him.
        let mut b = lan("second");
        b.profile.name = "Dave".into();
        let to = format!("127.0.0.1:{}", l.beacons[0].beacon.port());
        b.dialog = Some(Dialog::Address { text: to });
        assert_eq!(b.answered(Answer::Yes, ship), Some(Next::Fly));
        let mut welcome = None;
        let looked = Instant::now();
        while welcome.is_none() || looked.elapsed() < std::time::Duration::from_millis(700) {
            assert!(Instant::now() < end, "not let in");
            match b.poll_joining() {
                Some(Ok(w)) => welcome = Some(w),
                Some(Err(e)) => panic!("{e}"),
                None => std::thread::sleep(std::time::Duration::from_millis(5)),
            }
        }
        let w = welcome.unwrap();
        assert!(!w.host && w.name == "Dave (2)");
        let mut second = b.enter(w, ship).unwrap();
        while second.world.players.len() < 2 {
            assert!(Instant::now() < end, "never saw the first");
            let now = b.now();
            let mut chat = crate::chat::Chat::default();
            let s = b.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut second, &mut chat, now), None);
        }
        assert_eq!(second.player_name(1), "Dave");

        l.shut_down(0);
        assert!(l.may_quit());
        let mut chat = crate::chat::Chat::default();
        let why = loop {
            assert!(Instant::now() < end, "not told");
            let now = l.now();
            if let Some(w) = l.session.as_mut().unwrap().poll(&mut game, &mut chat, now) {
                break w;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(why, server::SHUT_DOWN);
        l.leave();
        // The name is remembered.
        assert_eq!(Lan::new(l.dir.parent().unwrap()).profile.name, "Dave");
    }

    /// The owner's first two-computer test (2026-12-24): somebody flying in
    /// the beacon is told to the newcomer all the time, and those quick
    /// messages can overtake the one that lets him in.
    #[test]
    fn positions_that_overtake_the_welcome_do_no_harm() {
        use net::msg::{Flying, Position};
        let net = net::memory::Net::new(1, 0, 0, 0);
        let (mut beacon, mine) = net.pair();
        let mut l = lan("overtaken");
        l.joining = Some(Joining {
            link: Box::new(mine),
            let_in: false,
        });
        for id in [0, 5] {
            let at = Position::default();
            beacon.send(false, ToClient::Position { id, at }.encode());
        }
        assert_eq!(l.poll_joining(), None, "still waiting");
        beacon.send(false, ToClient::Left { id: 3 }.encode());
        let welcome = ToClient::Welcome {
            id: 1,
            name: "Dave".into(),
            zone: "svs".into(),
            zone_name: "SVS".into(),
            flying: Flying::default(),
            host: false,
        };
        beacon.send(true, welcome.encode());
        assert!(matches!(l.poll_joining(), Some(Ok(w)) if w.id == 1));

        // Real nonsense is still refused.
        let (mut beacon, mine) = net.pair();
        l.joining = Some(Joining {
            link: Box::new(mine),
            let_in: false,
        });
        beacon.send(true, vec![250, 1]);
        assert!(matches!(l.poll_joining(), Some(Err(e)) if e.contains("can't read")));
    }

    #[test]
    fn nobody_there_is_said_in_words() {
        let mut l = lan("nobody");
        l.profile.name = "Dave".into();
        l.dialog = Some(Dialog::Address {
            text: "127.0.0.1:47123".into(),
        });
        assert_eq!(l.answered(Answer::Yes, ShipKind::Warbird), Some(Next::Fly));
        let end = Instant::now() + std::time::Duration::from_secs(15);
        let e = loop {
            assert!(Instant::now() < end);
            if let Some(r) = l.poll_joining() {
                break r.unwrap_err();
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        assert!(e.contains("No answer"), "{e}");
    }

    /// Joining over and over while the host flies in his own beacon.
    #[test]
    fn joining_while_somebody_flies_always_works() {
        let mut host = lan("busyhost");
        host.profile.name = "Host".into();
        host.profile.firewall_told = true;
        assert_eq!(host.choose_deploy(0), Some(Next::Beacons));
        let to: std::net::SocketAddr = (Ipv4Addr::LOCALHOST, host.beacons[0].beacon.port()).into();
        let ship = ShipKind::Warbird;
        host.join(to.into(), None, false, ship).unwrap();
        let end = Instant::now() + std::time::Duration::from_secs(60);
        let pause = || std::thread::sleep(std::time::Duration::from_millis(3));
        let let_in = |l: &mut Lan| loop {
            assert!(Instant::now() < end);
            match l.poll_joining() {
                Some(r) => break r,
                None => pause(),
            }
        };
        let w = let_in(&mut host).unwrap();
        let mut game = host.enter(w, ship).unwrap();
        let mut chat = crate::chat::Chat::default();
        let mut failed = 0;
        for i in 0..100 {
            let mut b = lan(&format!("guest{i}"));
            b.profile.name = "Guest".into();
            b.join(to.into(), None, false, ship).unwrap();
            let r = loop {
                assert!(Instant::now() < end);
                // The host flies on meanwhile.
                let now = host.now();
                let s = host.session.as_mut().unwrap();
                assert_eq!(s.poll(&mut game, &mut chat, now), None);
                game.run_tick(sim::ship::Input::NONE);
                s.after_ticks(&mut game, now);
                if let Some(r) = b.poll_joining() {
                    break r;
                }
                pause();
            };
            failed += usize::from(r.is_err());
            b.leave();
        }
        assert_eq!(failed, 0, "of 100 refused");
    }
}
