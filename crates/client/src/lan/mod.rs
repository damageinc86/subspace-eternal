//! LAN play (owner, 2026-12-23): LAN beacons deployed from the hangar's
//! Deployment station, the Local VS. list of beacons on the network, and
//! being in one. Design: `docs/superpowers/specs/2026-12-23-lan-play-design.md`.
//!
//! [`Lan`] holds all of it for the main loop, which only shows windows and
//! passes on what was chosen.

pub mod bots_window;
mod copies;
pub mod dialog;
mod download;
pub mod export;
mod notes;
mod online;
pub mod pilots;
mod place;
pub mod profile;
pub mod session;
mod ticket;
pub mod witness;

#[cfg(test)]
use zones::lan::testzone;
pub use zones::lan::{files, host, orders, wire, zone, BUILT_IN};

use crate::freeze_log::event;
use crate::hangar::panels::{Lists, Row};
use dialog::{Answer, Dialog, Then, Way};
use download::Download;
use net::cert::{short, Identity};
use net::discovery::{Finder, Notice, Responder};
use net::link::{Link, LinkEvent};
use net::msg::{FileInfo, ToClient, ToServer, Who, PROTOCOL};
use net::player::Key;
use net::quic::{Reach, Target};
use place::From;
use profile::Profile;
use server::{About, Beacon, Book};
use session::{Session, Welcome};
use sim::settings::ShipKind;
use std::cell::RefCell;
use std::collections::HashSet;
use std::hash::{BuildHasher, Hasher};
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Instant;
use zone::Zone;

/// The folder of the score books, and their files' ending.
/// A line of the records window that stands for copies.
const GROUP: &str = "copies";
const SCORES: &str = "scores";

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A number nobody else has (the system seeds these for us).
fn random() -> u64 {
    std::collections::hash_map::RandomState::new()
        .build_hasher()
        .finish()
}

/// A beacon this game runs.
struct Deployed {
    beacon: Beacon,
    zone_name: String,
    zone: Arc<Zone>,
    /// Its scores; `None`: they can't be kept.
    book: Option<Arc<Book>>,
}

/// What a line of the Local VS. or the Online Zones window does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    /// One more directory; what its buttons do with that one.
    AddDirectory,
    Directory(usize),
    Pilot,
    Join(Target, net::cert::Fingerprint, Way),
    Address,
    Name,
    Nothing,
}

/// Makes a downloaded zone ready: the zone, and lines for the chat.
type PlacingThread = JoinHandle<Result<(Zone, Vec<String>), String>>;

/// How far we are on the way in.
enum Stage {
    /// To our own beacon, whose zone we have: until the connection stands.
    Connecting,
    /// Asked what zone it is: its name, host and how many files, and the
    /// files listed so far.
    Looking(Option<(String, String, u16)>, Vec<FileInfo>),
    /// Which of the files are on this computer already?
    Checking(From, Vec<FileInfo>, JoinHandle<Vec<Option<Vec<u8>>>>),
    /// May they come? (Public zones, before anything is downloaded.)
    Asking(From, Download),
    Getting(From, Download),
    /// Files go into the folders, and the zone is made ready.
    Placing(PlacingThread),
    /// The zone is ready; our pilot's ticket for its door is fetched. (Not
    /// before: it is good for minutes only.)
    Ticket(ticket::Fetching),
    /// Said hello.
    Waiting,
    /// Let in: what comes after waits for [`Lan::enter`].
    LetIn,
}

/// On the way in.
struct Joining {
    link: Box<dyn Link>,
    stage: Stage,
    ship: ShipKind,
    /// Our own beacon.
    own: bool,
    /// Found on this home's network, so it may know our LAN key.
    home: bool,
    /// The answer to whether its files may come.
    agreed: Option<bool>,
    /// The same once more, after a question.
    again: Then,
    /// The zone lets players without a pilot in.
    guests: bool,
    /// The zone wants tickets of pilots, of the database with this key.
    tickets: Option<net::player::Id>,
    /// Why we have none.
    without: Option<String>,
}

/// So long the beacon has for our last page when we leave.
const GOODBYE: std::time::Duration = std::time::Duration::from_millis(400);

/// What belongs to online play is kept apart in this folder.
const ONLINE: &str = "online";
const GUEST: &str = "guest.key";

const UNREADABLE: &str = "The zone answered something this game can't read.";

/// A downloaded zone goes into the folders below `base`, and is made ready.
/// Also lines for the chat.
fn put_in_place(base: &Path, from: &From, d: Download) -> Result<(Zone, Vec<String>), String> {
    let files = d.files()?;
    // Nothing is placed that this game can't play.
    let zone = Zone::own(files.clone()).map_err(|e| format!("This zone can't be played: {e}"))?;
    let mut said = Vec::new();
    match place::place(base, from, &files) {
        Ok(p) => {
            for l in &p.lines {
                event(format_args!("lan: file {l}"));
            }
            if p.written > 0 {
                said.push(format!(
                    "{} of {}'s files for this zone are now in your folders. The zone waits in \
                     Storage Depot.",
                    p.written, from.host
                ));
            }
            for (yours, his) in p.beside.iter().take(8) {
                said.push(format!(
                    "You have your own {}: {}'s is {}.",
                    yours.replace('/', "\\"),
                    from.host,
                    his.replace('/', "\\")
                ));
            }
        }
        Err(e) => {
            event(format_args!("ERROR lan: files not placed: {e}"));
            said.push(format!(
                "{}'s files couldn't be put in your folders: {e}. You can still play.",
                from.host
            ));
        }
    }
    Ok((zone, said))
}

/// The first time, what earlier versions kept beside the game moves in.
fn move_in(old: &Path, dir: &Path) {
    let files = ["player.txt", "server.cert", "server.key"];
    if old == dir || files.iter().any(|f| dir.join(f).exists()) {
        return;
    }
    let _ = std::fs::create_dir_all(dir);
    for f in files {
        let _ = std::fs::copy(old.join(f), dir.join(f));
    }
}

/// How often we look whether somebody wants one of our pilots.
const PILOT_NEWS: std::time::Duration = std::time::Duration::from_secs(3600);

/// A line of the "Reset zone scores" window.
struct Kept {
    path: PathBuf,
    zone: String,
}

pub struct Lan {
    base: PathBuf,
    /// [`zones::hosted::data_dir`].
    dir: PathBuf,
    /// Who we are to the hosts' score books.
    key: Option<Key>,
    /// The pilot we are in the zone we're in, or on the way to.
    account: Option<accounts::pilot::Account>,
    /// Books of zones he wants to play in without one.
    without: HashSet<net::player::Id>,
    /// Where he goes from the window about his pilots, once he is logged in.
    after: Then,
    /// We play without the pilot this computer has, and with another key
    /// than his: or the zone would know us all the same.
    guest: bool,
    /// Names of the pilots on this computer, for the list.
    pilots: Vec<String>,
    /// The pilot he flies, and whether he is logged in, or stays so.
    who: Option<(String, net::player::Id, bool, bool)>,
    /// How it is with the PFRS, as last looked; and when.
    standing: Option<pilots::Standing>,
    standing_at: Option<Instant>,
    looking: Option<JoinHandle<pilots::Standing>>,
    /// The first start asked for a name.
    asked: bool,
    /// Why he isn't logged in any more: his window says it, once he opens it.
    copied: Option<String>,
    /// Looks for requests about them.
    news: Option<JoinHandle<pilots::News>>,
    news_at: Option<Instant>,
    news_wait: std::time::Duration,
    /// The pilot we are in the zone we're in.
    flown: Option<(net::player::Id, net::player::Id)>,
    /// The book of pilots the zone we're in uses.
    zone_book: Option<net::player::Id>,
    /// Books open in this game, also those of beacons still closing.
    books: Vec<(PathBuf, std::sync::Weak<Book>)>,
    /// The books there are, as last looked up and shown.
    kept: Vec<Kept>,
    kept_rows: Vec<Row>,
    kept_at: Option<Instant>,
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
    closing: Vec<JoinHandle<()>>,
    /// Yes was the answer to quitting.
    quit_agreed: bool,
    /// The zone being exported.
    export: Option<export::Export>,
    /// The dialog has just opened: letters typed before aren't meant for it.
    fresh: bool,
    finder: Option<Finder>,
    joining: Option<Joining>,
    /// The zone we're in, or on the way to.
    zone: Option<Arc<Zone>>,
    zone_name: String,
    /// Whose beacon that is.
    host_of: String,
    /// It is no home LAN game: another key, and records of their own (LAN
    /// history never goes online; owner, 2026-12-24).
    online: bool,
    /// For the chat, once inside.
    said: Vec<String>,
    /// Files still being put in place for a zone we no longer wait for.
    placing: Vec<PlacingThread>,
    /// Files were put in the folders: the library must be read again.
    new_files: bool,
    pub session: Option<Session>,
    /// The whole record of the arena we're in, being checked.
    checking: Option<JoinHandle<witness::Checked>>,
    pub dialog: Option<Dialog>,
    /// What Local VS.'s lines do, as last shown.
    picks: Vec<Pick>,
    /// The same of Online Zones.
    online_picks: Vec<Pick>,
    directories: online::Online,
    /// The zones as the menu bar's list has them.
    in_menu: Vec<online::Found>,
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
    /// Export beacon: which own bot sets go along?
    ExportSets,
    Quit,
}

/// Records read for the window.
pub struct Loaded {
    pub view: Option<server::records::View>,
    pub copies: Option<Copied>,
}

/// Chains of our copies.
pub type Copied = Arc<Vec<server::chain::Chain>>;

/// The copies behind such a line: the zone's name, and the records.
fn copied(dir: &Path, path: &Path) -> Option<(String, Vec<server::chain::Chain>)> {
    if path.extension().is_none_or(|e| e != GROUP) {
        return None;
    }
    let id = path.file_stem()?.to_string_lossy().into_owned();
    let g = copies::groups(dir);
    let g = g.into_iter().find(|g| g.about.group == id)?;
    let title = format!("{} (your copy from {})", g.about.zone, g.about.host);
    Some((title, copies::chains(&g.files)))
}

/// Whether an address is of a home's own network (or this computer): a
/// server there may know who we are in LAN games.
fn is_home(to: &Target) -> bool {
    match to {
        Target::At(a) => net::quic::is_home(a.ip()),
        // A computer's name in the house has no dots.
        Target::Name(n, _) => !n.contains('.') || n.to_ascii_lowercase().ends_with(".local"),
    }
}

fn pilot_names(dir: &Path) -> Vec<String> {
    let all = accounts::pilot::Account::all(&dir.join(ONLINE));
    all.into_iter().map(|a| a.name).collect()
}

/// The pilot he flies: name, group, logged in, stays so.
fn who_flies(dir: &Path) -> Option<(String, net::player::Id, bool, bool)> {
    let a = pilots::flies(&dir.join(ONLINE))?;
    Some((a.name.clone(), a.book, a.is_logged_in(), a.stays()))
}

/// How often it is looked whether the PFRS answers, in the hangar.
const LOOK_AGAIN: std::time::Duration = std::time::Duration::from_secs(20);

/// What the plate at the top of the hangar says (owner, 2027-01-01).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plate {
    pub name: String,
    pub word: String,
    /// All is well.
    pub good: bool,
}

/// What the player's directories are called in lists. Addresses are for typing in, not for
/// reading all the time (owner, 2027-01-01): one shows only while nothing else tells the
/// directory apart, and when it is taken off the list.
fn directory_titles(all: &[online::Shown]) -> Vec<String> {
    let title = |d: &online::Shown| {
        let same = all.iter().filter(|o| o.name == d.name).count() > 1;
        match &d.name[..] {
            "" => d.address.clone(),
            n if same => format!("{n} ({})", d.address),
            n => n.to_owned(),
        }
    };
    all.iter().map(title).collect()
}

/// What was typed, for a zone.
fn read_address(text: &str) -> Result<Target, String> {
    Target::read(text, server::FIRST_PORT)
}

impl Lan {
    pub fn new(base: &Path) -> Lan {
        let dir = zones::hosted::data_dir().unwrap_or_else(|| base.join("lan"));
        move_in(&base.join("lan"), &dir);
        Lan::with_dir(base, dir)
    }

    fn with_dir(base: &Path, dir: PathBuf) -> Lan {
        Lan {
            directories: {
                let mut o = online::Online::new(&dir.join(ONLINE));
                o.also(&pilots::places(&dir.join(ONLINE)));
                o
            },
            in_menu: Vec::new(),
            pilots: pilot_names(&dir),
            who: who_flies(&dir),
            standing: None,
            standing_at: None,
            looking: None,
            asked: false,
            copied: None,
            account: None,
            without: HashSet::new(),
            after: Then::Nothing,
            guest: false,
            news: None,
            news_at: None,
            news_wait: PILOT_NEWS,
            flown: None,
            zone_book: None,
            key: None,
            books: Vec::new(),
            kept: Vec::new(),
            kept_rows: Vec::new(),
            kept_at: None,
            base: base.to_owned(),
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
            export: None,
            quit_agreed: false,
            fresh: true,
            finder: None,
            joining: None,
            zone: None,
            host_of: String::new(),
            online: false,
            zone_name: String::new(),
            said: Vec::new(),
            placing: Vec::new(),
            new_files: false,
            session: None,
            checking: None,
            dialog: None,
            picks: Vec::new(),
            online_picks: Vec::new(),
            own_crates: Vec::new(),
            started: Instant::now(),
        }
    }

    /// Developer options (screenshots, and two games on one computer):
    /// SSR_LAN_NAME=<name>, SSR_LAN_DEPLOY=<zone key>, SSR_LAN_JOIN=<address>,
    /// SSR_LAN_SPOT=x,y (start on that tile),
    /// SSR_LAN=name|address|firewall|quit|note|pilot (a dialog; also pilot-make,
    /// pilot-forgot, pilot-code, pilot-codes).
    pub fn dev_start(&mut self, ship: ShipKind) -> Option<Next> {
        let var = |k: &str| std::env::var(k).ok();
        if let Some(n) = var("SSR_LAN_NAME") {
            let n = server::name::clean(&n);
            (self.profile.name, self.profile.lan) = (n.clone(), n);
            self.profile.firewall_told = true;
        }
        if let Some(key) = var("SSR_LAN_DEPLOY") {
            self.go(Then::Deploy(key));
        }
        let none = ([0; 32], [0; 32]);
        let page = match var("SSR_LAN").as_deref() {
            Some("pilot") => Some(pilots::View::All),
            Some("pilot-make") => Some(pilots::View::Make(none.0)),
            Some("pilot-forgot") => Some(pilots::View::Forgot(none.0)),
            Some("pilot-enter") => Some(pilots::View::Enter(none.0)),
            Some("pilot-plain") => Some(pilots::View::Plain),
            Some("pilot-out") => Some(pilots::View::Out(none)),
            Some("pilot-code") => Some(pilots::View::Code(none.0)),
            Some("pilot-codes") => Some(pilots::View::Linked(none, true)),
            _ => None,
        };
        if let Some(v) = page {
            self.open_pilots(v);
        }
        self.dialog = match var("SSR_LAN").as_deref() {
            Some("name") => Some(Dialog::name("Dave", Then::Nothing)),
            Some("lan-name") => Some(Dialog::LanName {
                text: "Dave".into(),
            }),
            Some("address") => Some(Dialog::address()),
            Some("firewall") => Some(Dialog::firewall(Then::Nothing)),
            Some("quit") => Some(Dialog::Quit { inside: 2 }),
            Some("note") => Some(self.zone_says(server::SHUT_DOWN)),
            _ => self.dialog.take(),
        };
        let to = read_address(&var("SSR_LAN_JOIN")?).ok()?;
        // With SSR_LAN_DEPLOY it is our own beacon: we are its host.
        let own = !self.beacons.is_empty();
        let way = if own { Way::Own } else { Way::Typed };
        self.go(Then::Join(to, None, way, ship))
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
        let placing = self.placing.len();
        self.placing.retain(|t| !t.is_finished());
        self.new_files |= self.placing.len() < placing;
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
        // (Not over what the host is typing or reading.)
        if self.dialog.is_none() {
            let books = self.beacons.iter().filter_map(|d| d.book.as_ref());
            let news: Vec<String> = books.flat_map(|b| b.take_told()).collect();
            if !news.is_empty() {
                self.dialog = Some(Dialog::note("Records", &news.join(" ")));
            }
        }
        self.publish();
        self.watch_pilots();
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
        let host = if self.profile.lan.is_empty() {
            "?"
        } else {
            &self.profile.lan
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
                self.picks.push(Pick::Join(
                    f.address.into(),
                    n.fingerprint,
                    if own { Way::Own } else { Way::Lan },
                ));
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
        // (An address is for zones elsewhere: in Online Zones. Owner,
        // 2026-12-31.)
        local.push(Row::on(if self.profile.lan.is_empty() {
            "Choose your LAN name...".into()
        } else {
            format!("Your LAN name: {}  (change)", self.profile.lan)
        }));
        self.picks.push(Pick::Name);

        let online = self.online_rows();
        let deploy: Vec<Row> = (self.own_crates.iter())
            .map(|n| Row::on(n.clone()))
            .chain((BUILT_IN.iter()).map(|(_, n)| Row::on(format!("{n}  (built in)"))))
            .collect();

        let address = match self.address {
            Some((at, a)) if at.elapsed().as_secs() < 3 => a,
            _ => {
                let a = net::discovery::own_address();
                self.address = Some((Instant::now(), a));
                a
            }
        };
        self.look_up_scores();
        let note: &[&str] = if self.beacons.is_empty() {
            &[]
        } else if self.hidden {
            &[
                "Others can't find these by themselves. They click Zones, \"Add Zone...\"",
                "beside Online Zones, \"Enter a zone's address...\", and type the address",
                "you see here.",
            ]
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
                buttons: match d.book {
                    Some(_) => vec![dialog::SHUTDOWN_BUTTON, dialog::RESET_BUTTON],
                    None => vec![dialog::SHUTDOWN_BUTTON],
                },
            })
            // After the beacons: copies of their records players have.
            .chain(self.offers().into_iter().map(|(d, o)| {
                let n = o.offer.matches;
                let text = format!(
                    "{}: {} has {n} lost match{}",
                    d.zone_name,
                    o.from,
                    if n == 1 { "" } else { "es" }
                );
                Row {
                    text: if o.wanted {
                        text + ", being copied"
                    } else {
                        text
                    },
                    on: !o.wanted,
                    buttons: if o.wanted {
                        vec![]
                    } else {
                        vec![dialog::PUT_BACK_BUTTON]
                    },
                }
            }))
            .collect();
        Lists {
            local,
            online,
            export: deploy.clone(),
            export_sets: self.export_rows(),
            deploy,
            beacons,
            scores: self.kept_rows.clone(),
            beacons_note: note.iter().map(|s| (*s).to_owned()).collect(),
        }
    }

    /// The lines of Online Zones: the zones, then the directories.
    fn online_rows(&mut self) -> Vec<Row> {
        let mut rows = Vec::new();
        let picks = &mut self.online_picks;
        picks.clear();
        let zones = self.directories.zones();
        let directories = self.directories.directories();
        for z in &zones {
            let c = &z.card;
            let count = format!("{}/{}", c.players, c.most);
            let mut about: String = c.description.chars().take(36).collect();
            if c.protocol != PROTOCOL {
                about = format!("Different version: {}", c.version);
            }
            let ping = match z.ping {
                Some(ms) => format!("{ms} ms"),
                None => String::new(),
            };
            let text = format!("{:<32} {count:>7} {ping:>7}  {about}", c.name);
            if c.protocol == PROTOCOL {
                rows.push(Row::on(text.trim_end().into()));
                picks.push(Pick::Join(
                    z.target.clone(),
                    z.fingerprint,
                    Way::Online(z.reach),
                ));
            } else {
                rows.push(Row::off(text));
                picks.push(Pick::Nothing);
            }
        }
        if zones.is_empty() {
            rows.push(Row::off(if directories.is_empty() {
                "No directory yet. A directory lists zones: ask for the address of one.".into()
            } else if directories.iter().any(|d| d.state == Ok(false)) {
                "Looking for zones...".into()
            } else {
                "No zone is online there now.".into()
            }));
            picks.push(Pick::Nothing);
        }
        let titles = directory_titles(&directories);
        let first = directories.iter().find_map(|d| d.health).map(|h| h.network);
        for (i, d) in directories.into_iter().enumerate() {
            let network = d.health.map(|h| {
                let kind = if h.test { "Test network" } else { "Network" };
                let other = match first == Some(h.network) {
                    true => "",
                    false => ". ANOTHER ONE than above: other pilots, other squads",
                };
                let name = accounts::network::short(&h.network);
                format!("    {kind} {name}: {}{other}", h.text())
            });
            let state = match d.state {
                Ok(true) if d.zones == 1 => "1 zone".into(),
                Ok(true) => format!("{} zones", d.zones),
                Ok(false) => "asking...".into(),
                Err(e) => e,
            };
            let mut row = Row::on(format!("Directory {}: {state}", titles[i]));
            row.buttons = vec!["[Remove]"];
            if d.changed {
                row.buttons.push("[Use the new one]");
            }
            rows.push(row);
            picks.push(Pick::Directory(i));
            if let Some(t) = network {
                rows.push(Row::off(t));
                picks.push(Pick::Nothing);
            }
        }
        rows.push(Row::on(if self.pilots.is_empty() {
            "Your pilot...  (your own name and record in online zones)".into()
        } else {
            format!("Your pilot: {}...", self.pilots.join(", "))
        }));
        picks.push(Pick::Pilot);
        rows.push(Row::on("Add a directory...".into()));
        picks.push(Pick::AddDirectory);
        rows.push(Row::on("Enter a zone's address...".into()));
        picks.push(Pick::Address);
        rows
    }

    /// The same zones for the menu bar's Zones list.
    pub fn list_online(&mut self) -> Vec<crate::ui::OnlineEntry> {
        self.in_menu = self.directories.zones();
        (self.in_menu.iter())
            .map(|z| crate::ui::OnlineEntry {
                id: z.fingerprint,
                name: z.card.name.clone(),
                ping: z.ping.map_or(String::new(), |p| p.to_string()),
                players: z.card.players.to_string(),
                on: z.card.protocol == PROTOCOL,
            })
            .collect()
    }

    /// Zone `i` of that list was chosen, flying `ship`.
    pub fn enter_online(&mut self, i: usize, ship: ShipKind) -> Option<Next> {
        let z = self.in_menu.get(i)?;
        let to = Pick::Join(z.target.clone(), z.fingerprint, Way::Online(z.reach));
        self.choose(to, ship)
    }

    /// Every frame. `open`: Online Zones is.
    pub fn look_online(&mut self, open: bool) {
        if open {
            self.directories.tick();
        } else {
            self.directories.rest();
        }
    }

    /// A line of Online Zones was chosen, flying `ship`.
    pub fn choose_online(&mut self, line: usize, ship: ShipKind) -> Option<Next> {
        // (Second buttons count on after the lines.)
        let n = self.online_picks.len().max(1);
        let p = self.online_picks.get(line % n)?.clone();
        if let Pick::Directory(i) = p {
            let d = self.directories.directories().into_iter().nth(i)?;
            self.dialog = Some(Dialog::AboutDirectory {
                address: d.address,
                trust: line >= n,
            });
            return None;
        }
        self.choose(p, ship)
    }

    /// The books there are, looked up now and then.
    fn look_up_scores(&mut self) {
        if (self.kept_at).is_some_and(|at| at.elapsed().as_secs() < 3) {
            return;
        }
        self.kept_at = Some(Instant::now());
        let mut all: Vec<(Kept, usize)> = std::fs::read_dir(self.dir.join(SCORES))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == SCORES))
            .filter_map(|path| {
                let a = server::book::about(&path)?;
                Some((Kept { path, zone: a.zone }, a.players))
            })
            .collect();
        all.sort_by_key(|k| (k.0.zone.to_lowercase(), k.0.path.clone()));
        self.kept_rows = (all.iter())
            .map(|(k, players)| Row {
                text: format!(
                    "{:<24} {players:>3} player{} with a score",
                    k.zone,
                    if *players == 1 { " " } else { "s" }
                ),
                on: true,
                buttons: vec![dialog::RESET_BUTTON],
            })
            .collect();
        self.kept = all.into_iter().map(|k| k.0).collect();
    }

    /// The zones of which there are records, for the hangar's window: file
    /// and what its line says.
    pub fn record_books(&self) -> Vec<(PathBuf, String)> {
        let mut all: Vec<(PathBuf, String, usize)> = std::fs::read_dir(self.dir.join(SCORES))
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == SCORES))
            .filter_map(|p| {
                let a = server::book::about(&p)?;
                Some((p, a.zone, a.pilots))
            })
            .filter(|b| b.2 > 0)
            .collect();
        all.sort_by_key(|b| (b.1.to_lowercase(), b.0.clone()));
        // Then our own copies of friends' records (owner, 2026-12-25). Of
        // our own beacons only if the book itself is gone.
        let mut others = copies::groups(&self.dir);
        others.retain(|g| !g.about.own || !all.iter().any(|b| b.1 == g.about.zone));
        others.sort_by_key(|g| (g.about.zone.to_lowercase(), g.about.host.clone()));
        let others = others.into_iter().map(|g| {
            let a = g.about;
            let path = self.dir.join("copies").join(a.group).with_extension(GROUP);
            let s = if g.files.len() == 1 { "" } else { "s" };
            let n = g.files.len();
            (
                path,
                format!("{:<30} {n:>4} arena{s}  your copy from {}", a.zone, a.host),
            )
        });
        (all.into_iter())
            .map(|(p, zone, n)| {
                let s = if n == 1 { "" } else { "s" };
                (p, format!("{zone:<30} {n:>4} pilot{s}  hosted here"))
            })
            .chain(others)
            .collect()
    }

    /// The book in `path`, if it is open in this game: newer than its file.
    fn open_already(&self, path: &Path) -> Option<Arc<Book>> {
        let b = self.books.iter().find(|b| b.0 == path)?;
        b.1.upgrade()
    }

    /// The records in that book, or those copies. Long ones take a while: a
    /// thread of its own reads them. Copies stay read, for what is clicked next.
    pub fn read_records(&self, path: &Path) -> JoinHandle<Loaded> {
        let open = self.open_already(path);
        let (dir, path) = (self.dir.clone(), path.to_owned());
        std::thread::spawn(move || {
            if let Some((zone, all)) = copied(&dir, &path) {
                let view = Some(server::book::view_chains(&zone, &all));
                return Loaded {
                    view,
                    copies: Some(Arc::new(all)),
                };
            }
            let view = match open {
                Some(b) => Some(b.view()),
                None => server::book::view(&path),
            };
            Loaded { view, copies: None }
        })
    }

    /// Check every arena's record in that book, each signature too: on a
    /// thread of its own.
    pub fn check_book(&self, path: &Path, copied: Option<Copied>) -> JoinHandle<witness::Checked> {
        if let Some(b) = self.open_already(path) {
            let _ = b.save();
        }
        let path = path.to_owned();
        std::thread::spawn(move || {
            let mut out = witness::Checked {
                good: true,
                ..Default::default()
            };
            let all = match copied {
                // (Numbered as they are shown.)
                Some(all) => {
                    for (i, c) in all.iter().enumerate() {
                        let mut one = witness::Checked {
                            good: true,
                            ..Default::default()
                        };
                        witness::judge_chain(&c.arena.1, c, &mut one);
                        out.good &= one.good;
                        out.lines.extend(one.lines);
                        out.flaws.extend(one.flaws);
                        let from = server::book::NEXT.saturating_mul(i as u32);
                        let marks = one.marks.into_iter();
                        out.marks
                            .extend(marks.map(|(n, m)| (n.saturating_add(from), m)));
                    }
                    return out;
                }
                None => server::book::check(&path),
            };
            for (name, chain) in all {
                match chain {
                    Some(c) => witness::judge_chain(&name, &c, &mut out),
                    None => {
                        out.good = false;
                        out.lines.push(format!("{name}: its record is missing."));
                    }
                }
            }
            out
        })
    }

    /// Every frame: our game checks the whole record of the arena we're in,
    /// once soon after we came and whenever the player asks. What came of
    /// it, when it is done.
    pub fn check_record(&mut self) -> Option<witness::Checked> {
        let now = self.now();
        if let Some(s) = &mut self.session {
            s.check_soon(now);
            if let Some((data, memory)) = s.whole.take() {
                let check = move || witness::check(&data, &memory);
                self.checking = Some(std::thread::spawn(check));
            }
        }
        if !self.checking.as_ref()?.is_finished() {
            return None;
        }
        let mut c = self.checking.take()?.join().ok()?;
        event(format_args!(
            "{}lan: whole record checked: {}",
            if c.good { "" } else { "ERROR " },
            c.lines.join(" ")
        ));
        if let Some(w) = self.session.as_mut().and_then(|s| s.witness.as_mut()) {
            w.found(&mut c);
        }
        Some(c)
    }

    /// On a thread of its own too.
    pub fn read_match(
        &self,
        path: &Path,
        n: u32,
        copied: Option<Copied>,
    ) -> JoinHandle<Option<server::records::Match>> {
        let open = self.open_already(path);
        let path = path.to_owned();
        std::thread::spawn(move || {
            if let Some(all) = copied {
                return server::book::match_of_chains(&all, n);
            }
            let found = open.and_then(|b| b.a_match(n));
            found.or_else(|| server::book::a_match(&path, n))
        })
    }

    /// The book of the zone with this number: the one open already, if any.
    fn book(&mut self, number: &str, zone: &str) -> Result<Arc<Book>, String> {
        // A crate may come from anywhere: only a plain name becomes a file's.
        let name = zones::hosted::file_of(number);
        let path = self.dir.join(SCORES).join(format!("{name}.{SCORES}"));
        self.open_book(path, zone)
    }

    fn wait_for_goodbyes(&mut self) {
        for t in std::mem::take(&mut self.closing) {
            let _ = t.join();
        }
    }

    fn open_book(&mut self, path: PathBuf, zone: &str) -> Result<Arc<Book>, String> {
        self.books.retain(|b| b.1.strong_count() > 0);
        let open = self.books.iter().find(|b| b.0 == path);
        if let Some(b) = open.and_then(|b| b.1.upgrade()) {
            let used = |d: &Deployed| d.book.as_ref().is_some_and(|o| Arc::ptr_eq(o, &b));
            if !b.waits() || self.beacons.iter().any(used) {
                return Ok(b);
            }
            // A copy is to be put back, which only opening it does: the
            // beacon that had it open is still saying goodbye.
            drop(b);
            self.wait_for_goodbyes();
        }
        let opened = Book::open(&path, zone).or_else(|e| {
            // An old beacon may be putting it down this very moment.
            if self.closing.is_empty() {
                return Err(e);
            }
            self.wait_for_goodbyes();
            Book::open(&path, zone)
        });
        let (book, note) = opened?;
        for f in &book.flaws {
            event(format_args!("ERROR lan: records of \"{zone}\": {f}"));
        }
        for f in &book.shrunk {
            event(format_args!("lan: records of \"{zone}\": {f}"));
        }
        if let Some(n) = note {
            event(format_args!("ERROR lan: {n}"));
            self.dialog = Some(Dialog::note("Scores", &n));
        }
        let book = Arc::new(book);
        self.books.push((path, Arc::downgrade(&book)));
        Ok(book)
    }

    /// Yes to "Do you really want to reset all scores of this zone?":
    /// line `i` of the deployed beacons, or of the zones with scores.
    pub fn reset_scores(&mut self, beacon: bool, i: usize) {
        let (book, zone) = if beacon {
            let Some(d) = self.beacons.get(i) else { return };
            let Some(b) = d.book.clone() else { return };
            (Ok(b), d.zone_name.clone())
        } else {
            let Some(k) = self.kept.get(i) else { return };
            let (path, zone) = (k.path.clone(), k.zone.clone());
            (self.open_book(path, &zone), zone)
        };
        let done = book.and_then(|b| {
            b.reset();
            b.save()
        });
        self.kept_at = None;
        match done {
            Ok(()) => event(format_args!("lan: scores of \"{zone}\" reset")),
            Err(e) => {
                event(format_args!(
                    "ERROR lan: scores of \"{zone}\" not reset: {e}"
                ));
                self.dialog = Some(Dialog::note(
                    "Scores",
                    &format!("The scores couldn't be reset: {e}."),
                ));
            }
        }
    }

    /// The copies players have of our beacons' records, the best of each
    /// arena.
    fn offers(&self) -> Vec<(&Deployed, server::book::Offered)> {
        let with = |d| std::iter::repeat(d);
        let of = |d: &Deployed| d.book.as_ref().map_or(Vec::new(), |b| b.offers());
        let all = self.beacons.iter().flat_map(|d| with(d).zip(of(d)));
        all.collect()
    }

    /// [Put back records] on this line of the deployed beacons: ask first.
    pub fn ask_put_back(&mut self, line: usize) {
        let Some(i) = line.checked_sub(self.beacons.len()) else {
            return;
        };
        let Some((d, o)) = self.offers().into_iter().nth(i) else {
            return;
        };
        let text = format!(
            "{from}'s computer has a copy of the records of \"{zone}\" from when {host} hosted \
             it, last played {day}. It has {n} finished match{es} yours doesn't have. Yes copies it \
             here; it takes the place of your records of that arena the next time you deploy the \
             zone. Yours are kept beside it, but no longer shown. Say Yes only if you trust {from}. \
             Put it back?",
            from = o.from,
            zone = d.zone_name,
            host = server::name::clean(&o.offer.host),
            day = crate::records_window::date(o.offer.time),
            n = o.offer.matches,
            es = if o.offer.matches == 1 { "" } else { "es" },
        );
        self.dialog = Some(Dialog::PutBack {
            port: d.beacon.port(),
            place: o.place,
            from: o.from,
            text,
        });
    }

    /// A line of the Deploy window was chosen.
    pub fn choose_deploy(&mut self, line: usize) -> Option<Next> {
        let own = self.own_crates.get(line).cloned();
        let built_in = || BUILT_IN.get(line - self.own_crates.len());
        let key = own.or_else(|| Some(built_in()?.0.to_owned()))?;
        self.ask_name_then(Then::Deploy(key))
    }

    /// A line of Local VS. was chosen, flying `ship`.
    pub fn choose_local(&mut self, line: usize, ship: ShipKind) -> Option<Next> {
        let p = self.picks.get(line)?.clone();
        self.choose(p, ship)
    }

    fn choose(&mut self, p: Pick, ship: ShipKind) -> Option<Next> {
        match p {
            Pick::Nothing => None,
            Pick::Pilot => {
                self.open_pilots(pilots::View::All);
                None
            }
            Pick::AddDirectory => {
                self.dialog = Some(Dialog::directory());
                None
            }
            // (Its buttons: [`Lan::choose_online`].)
            Pick::Directory(_) => None,
            Pick::Name => {
                self.dialog = Some(match &self.profile.lan[..] {
                    "" => Dialog::name(&self.profile.suggested, Then::Nothing),
                    n => Dialog::LanName { text: n.to_owned() },
                });
                None
            }
            Pick::Address => {
                self.dialog = Some(Dialog::address());
                None
            }
            Pick::Join(to, print, way) => {
                self.ask_name_then(Then::Join(to, Some(print), way, ship))
            }
        }
    }

    /// Which pilot we play as online, and where.
    pub fn flown(&self) -> Option<crate::chats::Flown> {
        let s = self.session.as_ref().filter(|s| s.welcome.pilot)?;
        let who = self.flown.filter(|_| self.online)?;
        Some(crate::chats::Flown {
            folder: self.dir.join(ONLINE),
            directories: self.directories.addresses(),
            who,
            zone: s.zone_id(),
        })
    }

    /// Where records of all zones are asked for.
    pub fn world(&self) -> crate::world_records::Directories {
        crate::world_records::Directories {
            folder: self.dir.join(ONLINE),
            addresses: self.directories.addresses(),
        }
    }

    /// Names of our own pilots.
    pub fn own_pilots(&self) -> Vec<String> {
        let all = accounts::pilot::Account::all(&self.dir.join(ONLINE));
        all.into_iter().map(|a| a.name).collect()
    }

    /// Why we have no chats, if [`Lan::flown`] is nobody.
    pub fn no_chats(&self) -> crate::chats::window::Missing {
        use crate::chats::window::Missing;
        match &self.session {
            Some(s) if self.online && s.welcome.name.starts_with('^') => Missing::Pilot,
            Some(_) if self.online => Missing::Database,
            _ => Missing::Online,
        }
    }

    /// The zones online now, as [`Lan::enter_online`] counts them.
    pub fn online_names(&mut self) -> Vec<String> {
        self.list_online().into_iter().map(|z| z.name).collect()
    }

    /// A zone wants to know who he is: the same window, and then into the zone.
    fn open_pilots_then(&mut self, view: pilots::View, name: Option<&str>, then: Then) {
        self.open_pilots(view);
        self.after = then;
        if let Some(Dialog::Pilot(w)) = &self.dialog {
            w.0.borrow_mut().for_a_zone(name);
        }
    }

    /// The window about our pilots.
    pub fn open_pilots(&mut self, view: pilots::View) {
        self.after = Then::Nothing;
        let dirs = self.directories.addresses();
        let mut w = pilots::Window::new(&self.dir.join(ONLINE), dirs, &self.profile.name, view);
        if let Some(s) = self.session.as_ref().filter(|_| self.online) {
            let id = self.flown.filter(|_| s.welcome.pilot);
            let book = id.map(|w| w.0).or(self.zone_book);
            w.playing = book.map(|b| (b, id.map(|w| w.1), s.welcome.name.clone()));
        }
        self.dialog = Some(Dialog::Pilot(dialog::PilotWindow(Rc::new(RefCell::new(w)))));
    }

    /// Now, not in an hour.
    pub fn look_for_news(&mut self) {
        self.news_at = None;
    }

    /// What he is called online without a pilot, or while nobody can say that he is
    /// him.
    fn guest_name(&self) -> String {
        match &self.who {
            Some(w) => w.0.clone(),
            None => self.profile.name.clone(),
        }
    }

    /// The pilots on this computer may be others now.
    fn look_who(&mut self) {
        self.pilots = pilot_names(&self.dir);
        self.who = who_flies(&self.dir);
    }

    /// Every frame. `hangar`: he stands in it, with no window open. The first start
    /// asks for a name. Nothing asks for a password by itself: that is all behind the plate
    /// (owner, 2027-01-01).
    pub fn see_to_names(&mut self, hangar: bool) {
        if self.looking.as_ref().is_some_and(JoinHandle::is_finished) {
            if let Some(Ok(s)) = self.looking.take().map(JoinHandle::join) {
                if self.standing.as_ref().map(|o| o.answers) != Some(s.answers) {
                    event(format_args!("online: the PFRS answers: {}", s.answers));
                }
                self.copied = s.copied.clone().or(self.copied.take());
                self.standing = Some(s);
                self.look_who();
            }
        }
        if !hangar {
            return;
        }
        let due = (self.standing_at).is_none_or(|t| t.elapsed() >= LOOK_AGAIN);
        if due && self.looking.is_none() {
            self.standing_at = Some(Instant::now());
            let (dir, all) = (self.dir.join(ONLINE), self.directories.addresses());
            self.looking = Some(std::thread::spawn(move || pilots::standing(&dir, &all)));
        }
        if self.dialog.is_some() {
            return;
        }
        if self.profile.name.is_empty() && !std::mem::replace(&mut self.asked, true) {
            self.dialog = Some(Dialog::name(&self.profile.suggested, Then::Nothing));
        }
    }

    /// What the plate in the hangar says.
    pub fn plate(&self) -> Plate {
        let plate = |name: &str, word: String, good| Plate {
            name: name.to_owned(),
            word,
            good,
        };
        let there = self.standing.as_ref().map(|s| s.answers);
        match (&self.who, there) {
            (None, _) if self.profile.name.is_empty() => {
                plate("?", "click to choose a name".into(), false)
            }
            (None, _) => plate(
                &self.profile.name,
                "name on this computer only".into(),
                false,
            ),
            (Some((n, _, true, _)), Some(true)) => plate(n, "confirmed in the PFRS".into(), true),
            (Some((n, _, false, false)), _) => {
                plate(n, format!("not logged in: you are ^{n}"), false)
            }
            (Some((n, ..)), None) => plate(n, "asking the PFRS...".into(), false),
            (Some((n, _, _, _)), Some(false)) => {
                plate(n, format!("PFRS away: you may be ^{n}"), false)
            }
            (Some((n, _, false, true)), Some(true)) => plate(n, "logging in...".into(), false),
        }
    }

    /// The plate was clicked.
    pub fn plate_clicked(&mut self) {
        if self.dialog.is_some() {
            return;
        }
        if self.profile.name.is_empty() {
            self.dialog = Some(Dialog::name(&self.profile.suggested, Then::Nothing));
            return;
        }
        // (Who has a pilot and isn't logged in came for that, if it can be done now.)
        let there = self.standing.as_ref().is_some_and(|s| s.answers);
        let view = match &self.who {
            Some((_, book, false, false)) if there => pilots::View::Enter(*book),
            _ => pilots::View::All,
        };
        self.open_pilots(view);
        if let Some(Dialog::Pilot(w)) = &self.dialog {
            let mut w = w.0.borrow_mut();
            if let Some(who) = &self.who {
                w.log_in_as(&who.0);
            }
            if let Some(why) = self.copied.take() {
                w.warn(why);
            }
        }
    }

    /// Every frame: did somebody change the password of one of our pilots?
    fn watch_pilots(&mut self) {
        let due = self.news_at.is_none_or(|t| t.elapsed() >= self.news_wait);
        if due && self.news.is_none() && !self.pilots.is_empty() {
            self.news_at = Some(Instant::now());
            let (dir, all) = (self.dir.join(ONLINE), self.directories.addresses());
            self.news = Some(std::thread::spawn(move || pilots::news(&dir, &all)));
        }
        let busy = self.session.is_some() || self.joining.is_some() || self.dialog.is_some();
        if busy || !self.news.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let news = self.news.take().map(JoinHandle::join);
        let Some(news) = news.and_then(Result::ok) else {
            return;
        };
        self.directories.also(&news.places);
        if let Some((book, name, when)) = news.reset {
            event("online: the password of a pilot of ours was changed by email");
            self.dialog = Some(Dialog::Asked {
                text: format!("{} Was that you?", server::pilots::warning(&name, when)),
                view: pilots::View::Forgot(book),
            });
        }
    }

    /// Nobody plays without a name: ask for it first if there is none.
    fn ask_name_then(&mut self, then: Then) -> Option<Next> {
        if self.profile.name.is_empty() || self.profile.lan.is_empty() {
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
                            &format!(
                                "The LAN beacon couldn't be deployed: {}.",
                                e.trim_end_matches('.')
                            ),
                        ));
                        None
                    }
                }
            }
            Then::Join(to, print, way, ship) => match self.join(to, print, way, ship) {
                Ok(()) => Some(Next::Fly),
                Err(e) => {
                    self.dialog = Some(self.zone_says(&e));
                    None
                }
            },
        }
    }

    /// What a zone, or the way to it, has to say, under the zone's name
    /// (owner, 2026-12-28).
    pub fn zone_says(&self, text: &str) -> Dialog {
        let title = match &self.zone_name[..] {
            "" => "Local VS.",
            name => name,
        };
        Dialog::note(title, text)
    }

    /// The dialog was answered.
    pub fn answered(&mut self, answer: Answer, ship: ShipKind) -> Option<Next> {
        let d = self.dialog.take()?;
        match (d, answer) {
            (Dialog::Pilot(w), _) => {
                if let Some(name) = w.0.borrow_mut().new_name.take() {
                    self.profile.name = name;
                    self.save_profile();
                }
                self.look_who();
                let then = std::mem::replace(&mut self.after, Then::Nothing);
                if w.0.borrow().enters {
                    event("online: logged in, and on into the zone");
                    return self.go(then);
                }
                None
            }
            (
                Dialog::LoggedOut {
                    book, name, then, ..
                },
                Answer::Yes,
            ) => {
                self.open_pilots_then(pilots::View::Enter(book), Some(&name), then);
                None
            }
            (
                Dialog::LoggedOut {
                    guests: true,
                    book,
                    then,
                    ..
                },
                Answer::No,
            ) => {
                self.without.insert(book);
                // (The zone may use another group's pilots.)
                self.without.extend(self.zone_book);
                self.go(then)
            }
            (Dialog::Asked { view, .. }, Answer::Yes) => {
                self.open_pilots(view);
                None
            }
            (Dialog::NoPilot { book, then, .. }, Answer::Yes) => {
                let has = accounts::pilot::Account::all(&self.dir.join(ONLINE));
                let view = if !has.is_empty() {
                    pilots::View::All
                } else {
                    pilots::View::Make(book)
                };
                self.open_pilots_then(view, None, then);
                None
            }
            (
                Dialog::NoPilot {
                    guests: true,
                    book,
                    then,
                    ..
                },
                Answer::No,
            ) => {
                self.without.insert(book);
                self.go(then)
            }
            (Dialog::Download { .. }, a) => {
                if let Some(j) = &mut self.joining {
                    j.agreed = Some(a == Answer::Yes);
                }
                None
            }
            (_, Answer::No) => None,
            (Dialog::Name { text, then }, Answer::Yes) => {
                let name = server::name::clean(&text);
                if name.is_empty() {
                    self.dialog = Some(Dialog::name("", then));
                    return None;
                }
                self.profile.begin(&name);
                self.save_profile();
                self.go(then)
            }
            (Dialog::LanName { text }, Answer::Yes) => {
                let name = server::name::clean(&text);
                if !name.is_empty() {
                    self.profile.lan = name;
                    self.save_profile();
                }
                None
            }
            (Dialog::Address { text }, Answer::Yes) => match read_address(&text) {
                Ok(to) => self.ask_name_then(Then::Join(to, None, Way::Typed, ship)),
                Err(e) => {
                    self.dialog = Some(Dialog::note("Local VS.", &e));
                    None
                }
            },
            (Dialog::AboutDirectory { address, trust }, Answer::Yes) => {
                if trust {
                    self.directories.trust(&address);
                } else {
                    self.directories.remove(&address);
                }
                None
            }
            (Dialog::Directory { text }, Answer::Yes) => {
                match self.directories.add(&text) {
                    Ok(()) => event("online: a directory was added"),
                    Err(e) => self.dialog = Some(Dialog::note("Online Zones", &e)),
                }
                None
            }
            (Dialog::Firewall { then, .. }, Answer::Yes) => {
                self.profile.firewall_told = true;
                self.save_profile();
                self.go(then)
            }
            (Dialog::Quit { .. }, Answer::Yes) => {
                self.quit_agreed = true;
                Some(Next::Quit)
            }
            (
                Dialog::PutBack {
                    port, place, from, ..
                },
                Answer::Yes,
            ) => {
                let d = self.beacons.iter().find(|d| d.beacon.port() == port);
                if let Some(b) = d.and_then(|d| d.book.as_ref()) {
                    event("lan: the host wants a player's copy of the records");
                    b.want_back(place, &from);
                }
                None
            }
            (Dialog::OverwriteBeacon, Answer::Yes) => {
                self.export_now(true);
                None
            }
            (Dialog::Exported { path }, Answer::Yes) => {
                export::show_folder(&path);
                None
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
        let zone = if BUILT_IN.iter().any(|(k, _)| *k == key) {
            Zone::built_in(key)?
        } else {
            if let Err(e) = files::number(&self.base, key) {
                // It plays all the same; its scores go by its file's name.
                event(format_args!("ERROR lan: no number for {key}: {e}"));
            }
            self.new_files = true;
            let (files, notes) = files::collect(&self.base, key)?;
            for n in notes {
                event(format_args!("lan: {n}"));
            }
            for f in &files {
                event(format_args!(
                    "lan: shares {} ({} bytes, {})",
                    f.path,
                    f.data.len(),
                    short(&f.sha)
                ));
            }
            Zone::own(files)?
        };
        let zone = Arc::new(zone);
        let identity = match &self.identity {
            Some(i) => i.clone(),
            None => Identity::load_or_make(&self.dir)?,
        };
        let zone_name = zone.name().to_owned();
        let about = About {
            zone: zone.key.clone(),
            zone_name: zone_name.clone(),
            host: self.profile.lan.clone(),
            arenas: zone.arenas(),
            copies: zone.copies(),
            files: zone.files.clone(),
            version: VERSION.into(),
            public: false,
        };
        let arenas = (0..about.arenas.len())
            .map(|i| -> server::Maker {
                let zone = zone.clone();
                Box::new(move || Ok(Box::new(host::Host::new(zone.host(i)?, &zone.version()))))
            })
            .collect();
        let book = match self.book(&zone.number(), &zone_name) {
            Ok(b) => Some(b),
            Err(e) => {
                event(format_args!("ERROR lan: scores aren't kept: {e}"));
                self.dialog = Some(Dialog::note(
                    "Scores",
                    &format!("The beacon runs, but its scores won't be kept: {e}."),
                ));
                None
            }
        };
        let kept = (book.clone()).map(|b| {
            let places = b.places(&zone.numbered_arenas());
            (b, places)
        });
        let beacon = Beacon::start(about, self.secret, &identity, arenas, kept)?;
        self.kept_at = None;
        event(format_args!(
            "lan: beacon \"{zone_name}\" ({key}) deployed on port {}, address {}, server {}",
            beacon.port(),
            net::discovery::own_address().map_or("none".into(), |a| a.to_string()),
            short(&identity.fingerprint())
        ));
        self.identity = Some(identity);
        self.beacons.push(Deployed {
            beacon,
            zone_name,
            zone,
            book,
        });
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
        way: Way,
        ship: ShipKind,
    ) -> Result<(), String> {
        self.leave();
        let again = Then::Join(to.clone(), print, way, ship);
        event(format_args!(
            "lan: joining {to:?} as \"{}\"",
            self.profile.name
        ));
        let port = match &to {
            Target::At(a) => a.port(),
            Target::Name(_, p) => *p,
        };
        // (What a directory names is never home, whatever it says of itself.)
        let (own, home, reach) = match way {
            Way::Own => (true, true, Reach::Anywhere),
            Way::Lan => (false, true, Reach::Anywhere),
            Way::Typed => (false, is_home(&to), Reach::Anywhere),
            Way::Online(reach) => (false, false, reach),
        };
        let mut link: Box<dyn Link> = Box::new(net::quic::connect_to(to, print, reach)?);
        // We have our own beacon's zone.
        let mine = self.beacons.iter().find(|d| d.beacon.port() == port);
        self.zone = mine.filter(|_| own).map(|d| d.zone.clone());
        let own = self.zone.is_some();
        // (Until it says itself how it is called.)
        self.zone_name = match (&self.zone, way) {
            (Some(z), _) => z.name().to_owned(),
            (None, Way::Online(_)) => "Online Zones".into(),
            _ => String::new(),
        };
        let stage = if own {
            Stage::Connecting
        } else {
            let look = ToServer::Look {
                protocol: PROTOCOL,
                version: VERSION.into(),
            };
            link.send(true, look.encode());
            Stage::Looking(None, Vec::new())
        };
        self.said.clear();
        if own {
            self.set_online(false);
        }
        self.joining = Some(Joining {
            link,
            stage,
            ship,
            own,
            home,
            agreed: None,
            guests: true,
            again,
            tickets: None,
            without: None,
        });
        Ok(())
    }

    /// Where who we are is kept, and what we remember, for the kind of zone
    /// we're in.
    fn folder(&self) -> PathBuf {
        if self.online {
            self.dir.join(ONLINE)
        } else {
            self.dir.clone()
        }
    }

    fn set_online(&mut self, online: bool) {
        self.account = None;
        if std::mem::take(&mut self.guest) {
            self.key = None;
        }
        if self.online != online {
            self.online = online;
            self.key = None;
        }
        if self.key.is_none() {
            match Key::load_or_make(&self.folder()) {
                Ok(k) => self.key = Some(k),
                Err(e) => {
                    event(format_args!("ERROR lan: playing without a record: {e}"));
                    self.said.push(format!("Your scores can't be kept: {e}."));
                }
            }
        }
    }

    /// We go in without the pilot this computer has: with another key than his, if his
    /// number was this computer's once.
    fn without_pilot(&mut self) {
        self.account = None;
        let own = self.key.as_ref().map(Key::id);
        let his = accounts::pilot::Account::all(&self.dir.join(ONLINE));
        if own.is_some_and(|id| his.iter().any(|a| a.id == id)) {
            self.guest = true;
            self.key = Key::at(&self.folder().join(GUEST)).ok();
        }
    }

    /// `connection`: this connection's number, which our key proves us on.
    /// `pass`: with a ticket in it, for a zone that wants one.
    fn hello(
        &self,
        connection: Option<[u8; 32]>,
        arena: u16,
        (ship, own): (ShipKind, bool),
        pass: Option<accounts::pilot::Pass>,
    ) -> ToServer {
        // (A pilot's key and pass go to public zones only.)
        let pilot = self.account.as_ref().filter(|_| self.online && !own);
        let key = pilot.map(|a| &a.key).or(self.key.as_ref());
        let me = key.zip(connection);
        ToServer::Hello {
            protocol: PROTOCOL,
            version: VERSION.into(),
            arena,
            who: match pilot {
                Some(a) => Who::Pass(pass.unwrap_or_else(|| a.pass()).encode()),
                None if self.online => Who::Guest(self.guest_name()),
                None => Who::Guest(self.profile.lan.clone()),
            },
            ship: ship.index() as u8,
            // Only our own beacon learns our secret.
            host_secret: if own { self.secret } else { 0 },
            key: me.as_ref().map_or(net::player::NOBODY, |(k, _)| k.id()),
            proof: me.map_or([0; 64], |(k, c)| k.prove(&c)),
        }
    }

    /// `why`: what is wrong with the PFRS. (The owner wants both said: 2027-01-01.)
    fn as_guest_now(&self, why: &str) -> String {
        format!(
            "The PFRS couldn't confirm who you are ({}), so you play as ^{} for now.",
            why.trim_end_matches('.'),
            self.guest_name()
        )
    }

    /// Everything is ready: in, or first a ticket for our pilot.
    fn at_the_door(&mut self, j: &mut Joining) -> Stage {
        let who = self.account.as_ref().map(|a| (a.book, a.id));
        let who = who.filter(|_| self.online && !j.own);
        match who.zip(j.link.server()).zip(j.tickets) {
            Some((who, db)) => {
                let all = self.directories.addresses();
                Stage::Ticket(ticket::fetch(&self.folder(), all, who, db))
            }
            None => {
                // (Only logged in he can show that he is the pilot.)
                if self.account.as_ref().is_some_and(|a| !a.is_in()) {
                    self.without_pilot();
                }
                self.say_hello(j, None)
            }
        }
    }

    fn say_hello(&mut self, j: &mut Joining, pass: Option<accounts::pilot::Pass>) -> Stage {
        let hello = self.hello(j.link.connection(), 0, (j.ship, j.own), pass);
        j.link.send(true, hello.encode());
        Stage::Waiting
    }

    /// `?go`: from the arena we're in to another of the zone. False if we
    /// aren't in a beacon.
    pub fn go_to_arena(&mut self, arena: usize, ship: ShipKind) -> bool {
        let Some(mut s) = self.session.take() else {
            return false;
        };
        event(format_args!("lan: to arena {arena}"));
        // (An owner of a public zone is no host: our secret stays here.)
        let own = s.welcome.host && !self.online;
        s.finish(GOODBYE);
        let mut link = s.into_link();
        let hello = self.hello(link.connection(), arena as u16, (ship, own), None);
        link.send(true, hello.encode());
        self.joining = Some(Joining {
            link,
            stage: Stage::Waiting,
            ship,
            own,
            home: !self.online,
            agreed: None,
            guests: true,
            again: Then::Nothing,
            tickets: None,
            without: None,
        });
        true
    }

    /// What we may do with the bots here, and which there are.
    pub fn bots_here(&self, game: &crate::game::Game) -> (net::msg::BotRights, Vec<String>) {
        match &self.session {
            Some(s) if game.lan => (s.rights.clone(), s.bot_names(game)),
            _ => Default::default(),
        }
    }

    /// Whether the zone we're in is a public one.
    pub fn is_online(&self) -> bool {
        self.online
    }

    /// The join screen's line while a zone downloads.
    pub fn progress(&self) -> Option<String> {
        match &self.joining.as_ref()?.stage {
            Stage::Getting(_, d) => {
                let (got, all) = d.progress();
                Some(format!("Downloading zone: {}%", got * 100 / all.max(1)))
            }
            Stage::Asking(..) => Some("Waiting for your answer".into()),
            Stage::Placing(_) => Some("Downloading zone: 100%".into()),
            Stage::Ticket(_) => Some("Getting your ticket".into()),
            _ => None,
        }
    }

    /// How far the download is, from 0 to 1.
    pub fn downloaded(&self) -> Option<f32> {
        match &self.joining.as_ref()?.stage {
            Stage::Getting(_, d) => {
                let (got, all) = d.progress();
                Some(got as f32 / all.max(1) as f32)
            }
            Stage::Placing(_) => Some(1.0),
            _ => None,
        }
    }

    /// The zone we're in: its map and pictures aren't our library's.
    pub fn zone(&self) -> Option<&Zone> {
        self.zone.as_deref()
    }

    /// What to say in the chat once inside.
    pub fn take_said(&mut self) -> Vec<String> {
        std::mem::take(&mut self.said)
    }

    /// Whether files were put in the folders since the last call.
    pub fn take_new_files(&mut self) -> bool {
        std::mem::take(&mut self.new_files)
    }

    /// On the join screen: let in, refused, or still waiting. Let in, the
    /// rest of what the server says waits until [`Lan::enter`].
    pub fn poll_joining(&mut self) -> Option<Result<Welcome, String>> {
        let mut j = self.joining.take()?;
        match self.go_on(&mut j) {
            Ok(None) => {
                self.joining = Some(j);
                None
            }
            Ok(Some(w)) => {
                j.stage = Stage::LetIn;
                self.joining = Some(j);
                event(format_args!("lan: let in: {w:?}"));
                Some(Ok(w))
            }
            Err(e) => {
                j.link.close("");
                event(format_args!("lan: not let in: {e}"));
                Some(Err(e))
            }
        }
    }

    /// One step further on the way in.
    fn go_on(&mut self, j: &mut Joining) -> Result<Option<Welcome>, String> {
        if matches!(j.stage, Stage::LetIn) {
            return Ok(None);
        }
        // Work done elsewhere goes on whether or not something arrives.
        j.stage = match std::mem::replace(&mut j.stage, Stage::LetIn) {
            Stage::Connecting if j.link.connection().is_some() => self.say_hello(j, None),
            Stage::Checking(from, list, t) if t.is_finished() => {
                let have = t.join().map_err(|_| "Your files can't be read.")?;
                let d = Download::new(list, have);
                let bytes = d.progress().1;
                event(format_args!("lan: {bytes} bytes to download"));
                if self.online && !d.finished() {
                    self.dialog = Some(Dialog::Download {
                        zone: self.zone_name.clone(),
                        files: d.missing(),
                        bytes,
                    });
                    Stage::Asking(from, d)
                } else {
                    Stage::Getting(from, d)
                }
            }
            Stage::Asking(from, d) => match j.agreed {
                Some(true) => Stage::Getting(from, d),
                // (He knows why: nothing to tell.)
                Some(false) => return Err(String::new()),
                None => Stage::Asking(from, d),
            },
            Stage::Placing(t) if t.is_finished() => {
                let (zone, said) = t.join().map_err(|_| "This zone can't be played.")??;
                self.zone = Some(Arc::new(zone));
                self.said.extend(said);
                self.new_files = true;
                self.at_the_door(j)
            }
            Stage::Ticket(t) => match t.done() {
                None => Stage::Ticket(t),
                Some((r, took)) => {
                    let ms = took.as_millis();
                    let pass = match r {
                        Ok(p) => {
                            event(format_args!("lan: a ticket after {ms} ms"));
                            // (What is new about him came with it.)
                            let who = self.account.as_ref().map(|a| (a.book, a.id));
                            let new = who.and_then(|w| pilots::open(&self.folder(), w).ok());
                            self.account = new.or(self.account.take());
                            Some(p)
                        }
                        Err(why) => {
                            event(format_args!("lan: no ticket after {ms} ms: {why}"));
                            self.look_who();
                            let out = why == accounts::pilot::LOGGED_OUT
                                || why == accounts::pilot::COPIED;
                            let who = self.who.clone().filter(|_| out);
                            if let Some((name, book, ..)) = who {
                                self.account = None;
                                self.dialog = Some(Dialog::LoggedOut {
                                    why: if why == accounts::pilot::COPIED {
                                        why
                                    } else {
                                        String::new()
                                    },
                                    name,
                                    guests: j.guests,
                                    book,
                                    then: j.again.clone(),
                                });
                                // (He knows why.)
                                return Err(String::new());
                            }
                            // (Never stuck: owner, 2027-01-01.)
                            self.said.push(self.as_guest_now(&why));
                            self.without_pilot();
                            j.without = Some(why);
                            None
                        }
                    };
                    self.say_hello(j, pass)
                }
            },
            Stage::Getting(from, mut d) => {
                for a in d.asks() {
                    j.link.send(true, a.encode());
                }
                if d.finished() {
                    let base = self.base.clone();
                    Stage::Placing(std::thread::spawn(move || put_in_place(&base, &from, d)))
                } else {
                    Stage::Getting(from, d)
                }
            }
            s => s,
        };
        while let Some(e) = j.link.poll() {
            let m = match e {
                LinkEvent::Message(m) => m,
                LinkEvent::Closed(why) if why.is_empty() => return Err(session::LOST.into()),
                LinkEvent::Closed(why) => {
                    // (The zone can't know what went wrong here.)
                    return Err(match j.without.take() {
                        Some(w) if why.contains("only for pilots") => format!("{w} {why}"),
                        _ => why,
                    });
                }
            };
            let Some(said) = ToClient::decode(&m) else {
                event(format_args!(
                    "ERROR lan: unreadable answer, {} bytes: {:02x?}",
                    m.len(),
                    &m[..m.len().min(32)]
                ));
                return Err(UNREADABLE.into());
            };
            if let Some(w) = self.hear(j, &m, said)? {
                return Ok(Some(w));
            }
        }
        Ok(None)
    }

    fn hear(
        &mut self,
        j: &mut Joining,
        m: &[u8],
        said: ToClient,
    ) -> Result<Option<Welcome>, String> {
        match (&mut j.stage, said) {
            (Stage::Waiting, ToClient::Welcome { .. }) => return Ok(Welcome::read(m)),
            (
                Stage::Looking(about @ None, _),
                ToClient::Zone {
                    zone,
                    zone_name,
                    host,
                    arenas,
                    files,
                    public,
                    pilots,
                    guests,
                    tickets,
                },
            ) => {
                (j.tickets, j.guests) = (tickets, guests);
                self.set_online(public || !j.home);
                self.zone_book = pilots;
                if let Some(book) = pilots.filter(|_| self.online) {
                    let dir = self.dir.join(ONLINE);
                    self.look_who();
                    self.account = pilots::account(&dir);
                    let without = pilots::without(&dir);
                    let asked = without || self.without.contains(&book);
                    // (Nobody can log in now: no use asking.)
                    let away = self.standing.as_ref().is_some_and(|s| !s.answers);
                    let asked = guests && (asked || away && self.who.is_some());
                    if self.account.is_none() && !asked {
                        let (zone, then) = (server::name::clean(&zone_name), j.again.clone());
                        self.dialog = Some(match &self.who {
                            Some((name, book, ..)) => Dialog::LoggedOut {
                                why: String::new(),
                                name: name.clone(),
                                guests,
                                book: *book,
                                then,
                            },
                            None => Dialog::NoPilot {
                                zone,
                                guests,
                                name: self.guest_name(),
                                book,
                                then,
                            },
                        });
                        // (He knows why.)
                        return Err(String::new());
                    }
                    if self.account.is_none() {
                        if away && self.who.is_some() {
                            self.said.push(self.as_guest_now("The PFRS doesn't answer"));
                        }
                        self.without_pilot();
                    }
                }
                self.zone_name = server::name::clean(&zone_name);
                event(format_args!(
                    "lan: zone \"{}\" ({}) of {}: {} arenas, {files} files",
                    zone_name.escape_debug(),
                    zone.escape_debug(),
                    host.escape_debug(),
                    arenas.len()
                ));
                self.host_of = server::name::clean(&host);
                if files == 0 {
                    self.zone = Some(Arc::new(Zone::built_in(&zone)?));
                    j.stage = self.at_the_door(j);
                } else {
                    *about = Some((zone, host, files));
                }
            }
            (Stage::Looking(Some((zone, host, n)), list), ToClient::Files(more)) => {
                list.extend(more);
                if list.len() < *n as usize {
                    return Ok(None);
                }
                files::check_list(list.iter().map(|f| (&f.path[..], f.size as usize)))
                    .map_err(|e| format!("This zone can't be downloaded: {e}."))?;
                let from = From {
                    host: server::name::clean(host),
                    id: j.link.server().map_or("0".into(), |f| short(&f)),
                    zone: zone.clone(),
                };
                let list = std::mem::take(list);
                let (base, f) = (self.base.clone(), from.clone());
                let names: Vec<_> = list.iter().map(|f| (f.path.clone(), f.sha)).collect();
                let t = std::thread::spawn(move || place::have(&base, &f, &names));
                j.stage = Stage::Checking(from, list, t);
            }
            (Stage::Getting(_, d), ToClient::Piece { file, at, data }) => {
                d.piece(file, at, &data)?;
                for a in d.asks() {
                    j.link.send(true, a.encode());
                }
            }
            // About somebody already inside: positions travel by a quicker
            // way and can overtake the welcome; or from the arena we come
            // from. The welcome is followed by who is there, so nothing is
            // missed.
            _ => {}
        }
        Ok(None)
    }

    /// The join screen is done: into the zone.
    pub fn enter(&mut self, w: Welcome, ship: ShipKind) -> Result<crate::game::Game, String> {
        let j = self.joining.take().ok_or(session::LOST)?;
        let zone = self.zone.as_ref().ok_or(session::LOST)?;
        let mut game = zone.member(w.arena as usize, ship, w.flying.freq, &w.name)?;
        if let Some((x, y)) = std::env::var("SSR_LAN_SPOT")
            .ok()
            .and_then(|v| v.split_once(',').map(|(x, y)| (x.parse(), y.parse())))
        {
            let (me, x, y) = (game.me, x.unwrap_or(512), y.unwrap_or(512));
            game.world.warp_to_tile(me, x, y, false);
        }
        event(format_args!(
            "lan: in zone {} arena {} as \"{}\"",
            w.zone.escape_debug(),
            w.arena,
            w.name
        ));
        let server = j.link.server().unwrap_or_default();
        let place = zone.numbered_arenas().into_iter().nth(w.arena.into());
        let (number, name) = place.unwrap_or_default();
        let arena = if number.is_empty() { name } else { number };
        let place = witness::place(&server, &zone.number(), &arena);
        let folder = self.folder();
        let seen = witness::path(&folder, &place);
        let group = witness::place(&server, &zone.number(), "");
        let about = copies::About {
            zone: zone.name().to_owned(),
            host: self.host_of.clone(),
            group: group.iter().map(|b| format!("{b:02x}")).collect(),
            own: w.host && !self.online,
        };
        // Copies of the record and notes about it are for LAN games only,
        // never online (owner, 2026-12-24).
        let lan = !self.online;
        let copies = || copies::Copies::new(&folder, &zone.number(), &arena, &place, about);
        let keeps = witness::Keeps {
            place,
            notes: if lan {
                notes::Notes::load(&folder)
            } else {
                Default::default()
            },
            copies: lan.then(copies),
            host: self.host_of.clone(),
        };
        let mut session = Session::new(j.link, w, self.now());
        // (Without a key we play without a record: nothing to watch.)
        if self.key.is_some() {
            let pilot = self.account.take().filter(|_| session.welcome.pilot);
            let key = match pilot {
                Some(a) => {
                    let me = a.id;
                    self.flown = Some((a.book, a.id));
                    self.account = pilots::open(&folder, (a.book, a.id)).ok();
                    Ok((a.key, me))
                }
                None if self.guest => Key::at(&folder.join(GUEST)).map(|k| {
                    let me = k.id();
                    (k, me)
                }),
                None => Key::load_or_make(&folder).map(|k| {
                    let me = k.id();
                    (k, me)
                }),
            };
            match key {
                Ok((k, me)) => session.watch(k, me, seen, keeps, self.now()),
                Err(e) => event(format_args!("ERROR lan: {e}")),
            }
        }
        self.session = Some(session);
        Ok(game)
    }

    /// Leave the beacon we're in or joining.
    pub fn leave(&mut self) {
        if let Some(mut j) = self.joining.take() {
            if matches!(self.dialog, Some(Dialog::Download { .. })) {
                self.dialog = None;
            }
            j.link.close("left");
            if let Stage::Placing(t) = j.stage {
                self.placing.push(t);
            }
            event("lan: gave up joining");
        }
        if let Some(mut s) = self.session.take() {
            s.finish(GOODBYE);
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
        // Files go into the folders all or not at all.
        self.leave();
        copies::wait();
        for t in self.placing.drain(..) {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    /// One at a time: only one game on a computer answers those who look.
    static ALONE: Mutex<()> = Mutex::new(());

    fn alone() -> std::sync::MutexGuard<'static, ()> {
        ALONE.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn lan(name: &str) -> Lan {
        let d = std::env::temp_dir().join(format!("sse-lan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Lan::with_dir(&d, d.join("lan"))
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
        assert_eq!(a("2001:db8::1").unwrap(), "[2001:db8::1]:7650");
        assert_eq!(a("[2001:db8::1]").unwrap(), "[2001:db8::1]:7650");
        assert_eq!(a("[2001:db8::1]:7651").unwrap(), "[2001:db8::1]:7651");
        assert_eq!(a("zone.example.com").unwrap(), "zone.example.com:7650");
        assert!(a("2001:db8:::1").is_err() && a("[::1]:x").is_err());
        assert!(a("192.168.1").is_err() && a("192.168.1.300").is_err());
        assert!(a("").is_err() && a("1.2.3.4:x").is_err() && a("1.2.3.4:99999").is_err());
    }

    #[test]
    fn built_in_zones_can_be_run() {
        for (key, name) in BUILT_IN {
            let z = Zone::built_in(key).unwrap();
            assert_eq!((z.key.as_str(), z.name()), (key, name));
            // (Team versus: three matches at once.)
            let arenas = if key == "versus" { 3 } else { 1 };
            assert!(z.host(0).is_ok() && z.arenas().len() == arenas, "{key}");
        }
        assert!(Zone::built_in("nowhere").is_err());
    }

    /// Name, firewall help, beacon, found, joined, shut down, over the real
    /// network code.
    #[test]
    fn deploy_find_join_and_shut_down() {
        let _alone = alone();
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
            assert!(lists.deploy.len() == 1 + BUILT_IN.len() && lists.deploy.iter().all(|r| r.on));
            assert!(lists.deploy[0].text == "Mine", "own crates first");
            assert_eq!(lists.beacons.len(), 1);
            let i = l
                .picks
                .iter()
                .position(|p| matches!(p, Pick::Join(_, _, Way::Own)));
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

        // (The first keeps listening all the while: on a slow computer he
        // would be lost before the beacon shuts down.)
        let listen = |l: &mut Lan, game: &mut crate::game::Game| {
            let now = l.now();
            let mut chat = crate::chat::Chat::default();
            let s = l.session.as_mut().unwrap();
            assert_eq!(s.poll(game, &mut chat, now), None);
        };

        // A second player: what the beacon tells him about the first while
        // he still watches the join screen waits for him.
        let mut b = lan("second");
        b.profile.begin("Dave");
        let to = format!("127.0.0.1:{}", l.beacons[0].beacon.port());
        b.dialog = Some(Dialog::Address { text: to });
        assert_eq!(b.answered(Answer::Yes, ship), Some(Next::Fly));
        let mut welcome = None;
        let looked = Instant::now();
        while welcome.is_none() || looked.elapsed() < std::time::Duration::from_millis(700) {
            assert!(Instant::now() < end, "not let in");
            listen(&mut l, &mut game);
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
            listen(&mut l, &mut game);
            let now = b.now();
            let mut chat = crate::chat::Chat::default();
            let s = b.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut second, &mut chat, now), None);
        }
        assert_eq!(second.player_name(1), "Dave");
        listen(&mut l, &mut game);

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
        assert_eq!(l.zone_says(&why), Dialog::note("SVS", &why));
        l.leave();
        // The name is remembered.
        // (Not `Lan::new`: that reads this computer's own player.)
        let again = Lan::with_dir(l.dir.parent().unwrap(), l.dir.clone());
        assert_eq!(again.profile.name, "Dave");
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
            stage: Stage::Waiting,
            ship: ShipKind::Warbird,
            own: false,
            home: true,
            agreed: None,
            guests: true,
            again: Then::Nothing,
            tickets: None,
            without: None,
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
            arena: 0,
            flying: Flying::default(),
            pilot: false,
            host: false,
        };
        beacon.send(true, welcome.encode());
        assert!(matches!(l.poll_joining(), Some(Ok(w)) if w.id == 1));

        // Real nonsense is still refused.
        let (mut beacon, mine) = net.pair();
        l.joining = Some(Joining {
            link: Box::new(mine),
            stage: Stage::Waiting,
            ship: ShipKind::Warbird,
            own: false,
            home: true,
            agreed: None,
            guests: true,
            again: Then::Nothing,
            tickets: None,
            without: None,
        });
        beacon.send(true, vec![250, 1]);
        assert!(matches!(l.poll_joining(), Some(Err(e)) if e.contains("can't read")));
    }

    #[test]
    fn nobody_there_is_said_in_words() {
        let mut l = lan("nobody");
        l.profile.begin("Dave");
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
        let _alone = alone();
        let mut host = lan("busyhost");
        host.profile.begin("Host");
        host.profile.firewall_told = true;
        assert_eq!(host.choose_deploy(0), Some(Next::Beacons));
        let to: std::net::SocketAddr = (Ipv4Addr::LOCALHOST, host.beacons[0].beacon.port()).into();
        let ship = ShipKind::Warbird;
        host.join(to.into(), None, Way::Typed, ship).unwrap();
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
            b.profile.begin("Guest");
            b.join(to.into(), None, Way::Typed, ship).unwrap();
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

    fn wait<T>(mut f: impl FnMut() -> Option<T>) -> T {
        let end = Instant::now() + std::time::Duration::from_secs(60);
        loop {
            if let Some(t) = f() {
                return t;
            }
            assert!(Instant::now() < end, "takes too long");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    /// The host's own zone, over the real network code: downloaded, put in
    /// the folders, played, and on to its other arenas.
    #[test]
    fn a_zone_of_ones_own() {
        let _alone = alone();
        let mut h = lan("ownhost");
        testzone::build(&h.base);
        h.profile.begin("Dave");
        h.profile.firewall_told = true;
        let ship = ShipKind::Spider;
        h.lists(vec!["warzone night".into()]);
        assert_eq!(h.choose_deploy(0), Some(Next::Beacons));
        let port = h.beacons[0].beacon.port();
        assert_eq!(h.beacons[0].zone_name, "Warzone Night");
        assert!(h.take_new_files(), "it got its numbers");

        let mut g = lan("ownguest");
        g.profile.begin("Ann");
        testzone::put(&g.base, "conf/pub/pub.conf", b"; Ann's own");
        g.dialog = Some(Dialog::Address {
            text: format!("127.0.0.1:{port}"),
        });
        assert_eq!(g.answered(Answer::Yes, ship), Some(Next::Fly));
        let mut shown = Vec::new();
        let w = wait(|| {
            shown.extend(g.progress());
            g.poll_joining().map(Result::unwrap)
        });
        assert!(shown.iter().any(|s| s.starts_with("Downloading zone: ")));
        assert!(g.take_new_files() && !g.take_new_files());
        let said = g.take_said();
        assert!(said[0].contains("of Dave's files"), "{said:?}");
        assert_eq!(
            said[1],
            r"You have your own conf\pub: Dave's is conf\pub (Dave)."
        );
        assert!(g.base.join("arenas/My Duel/My Duel.arena").is_file());
        let mut game = g.enter(w, ship).unwrap();
        assert_eq!(game.arena_names(), ["myduel", "nightturf", "svs"]);
        assert!(game.mode.duel_shown().is_some() && game.extended.graphics.len() == 1);

        // The host's own player needs no download and says so with his
        // secret.
        let to = Target::At(([127, 0, 0, 1], port).into());
        assert_eq!(h.go(Then::Join(to, None, Way::Own, ship)), Some(Next::Fly));
        let w = wait(|| h.poll_joining().map(Result::unwrap));
        assert!(w.host && w.name == "Dave" && !h.take_new_files());
        let mut his = h.enter(w, ship).unwrap();

        // `?go nightturf`, then svs; the name stays.
        let mut chat = crate::chat::Chat::default();
        let mut turn = |l: &mut Lan, game: &mut crate::game::Game| {
            let now = l.now();
            let s = l.session.as_mut().unwrap();
            assert_eq!(s.poll(game, &mut chat, now), None);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(game, now);
        };
        for arena in [1, 2] {
            assert!(g.go_to_arena(arena, ship));
            let w = wait(|| g.poll_joining().map(Result::unwrap));
            assert_eq!((w.arena as usize, &w.name[..]), (arena, "Ann"));
            assert_eq!(g.progress(), None);
            game = g.enter(w, ship).unwrap();
            assert_eq!(game.zone_arenas.as_ref().unwrap().current, arena);
            // The host, alone in the first arena now, sees where she is.
            wait(|| {
                turn(&mut h, &mut his);
                turn(&mut g, &mut game);
                let there = |c: &[u16]| c.len() == 3 && c[0] == 1 && c[arena] >= 1;
                let all = [&his, &game].iter().all(|g| there(&g.arena_counts));
                all.then_some(())
            });
        }

        // Coming back: nothing to download.
        g.leave();
        let to = Target::At(([127, 0, 0, 1], port).into());
        assert_eq!(
            g.go(Then::Join(to, None, Way::Typed, ship)),
            Some(Next::Fly)
        );
        wait(|| g.poll_joining().map(Result::unwrap));
        assert_eq!(g.take_said(), [""; 0]);
        for l in [h, g] {
            let base = l.base.clone();
            drop(l);
            let _ = std::fs::remove_dir_all(base);
        }
    }

    /// Team versus with two matches at once: four people type ?next in one
    /// arena, two of them are brought to its copy. One's connection breaks;
    /// he comes back into the first arena and is led to his seat.
    #[test]
    fn two_versus_matches_from_one_queue() {
        let _alone = alone();
        let mut h = lan("duelhost");
        testzone::build_duels(&h.base);
        h.profile.begin("Dave");
        h.profile.firewall_told = true;
        let ship = ShipKind::Warbird;
        h.lists(vec!["duels".into()]);
        assert_eq!(h.choose_deploy(0), Some(Next::Beacons));
        let port = h.beacons[0].beacon.port();
        let to = || Target::At(([127, 0, 0, 1], port).into());
        let mut chat = crate::chat::Chat::default();
        let mut all: Vec<(Lan, crate::game::Game)> = Vec::new();
        for name in ["Ann", "Bob", "Cid", "Dee"] {
            let mut g = lan(&format!("duel{name}"));
            g.profile.begin(name);
            assert_eq!(
                g.go(Then::Join(to(), None, Way::Typed, ship)),
                Some(Next::Fly)
            );
            let w = wait(|| g.poll_joining().map(Result::unwrap));
            let game = g.enter(w, ship).unwrap();
            assert_eq!(game.arena_names(), ["duels", "duels2"]);
            all.push((g, game));
        }
        let mut turn = |l: &mut Lan, game: &mut crate::game::Game| {
            let now = l.now();
            let s = l.session.as_mut().unwrap();
            assert_eq!(s.poll(game, &mut chat, now), None);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(game, now);
            if let Some(a) = l.session.as_mut().unwrap().go.take() {
                assert!(l.go_to_arena(a, ship));
                let w = wait(|| l.poll_joining().map(Result::unwrap));
                assert_eq!(w.arena as usize, a);
                *game = l.enter(w, ship).unwrap();
            }
        };
        let at = |g: &crate::game::Game| g.zone_arenas.as_ref().unwrap().current;
        let on = |g: &crate::game::Game| g.mode.versus().is_some_and(|v| v.on());
        for (l, g) in &mut all {
            turn(l, g);
            assert!(g.mode_command("?next"));
            turn(l, g);
        }
        wait(|| {
            for (l, g) in &mut all {
                turn(l, g);
            }
            // (Who is on his way sees the first match before.)
            let two = all.iter().filter(|(_, g)| at(g) == 1).count() == 2;
            (two && all.iter().all(|(_, g)| on(g))).then_some(())
        });
        let there: Vec<usize> = all.iter().map(|(_, g)| at(g)).collect();
        assert_eq!(there.iter().filter(|a| **a == 1).count(), 2, "{there:?}");
        // One of the second match is gone without a word, and comes back
        // into the first arena.
        let i = there.iter().position(|a| *a == 1).unwrap();
        let (mut l, mut g) = all.remove(i);
        let team = |g: &crate::game::Game| g.world.players[g.me as usize].frequency;
        let his = team(&g);
        l.leave();
        assert_eq!(
            l.go(Then::Join(to(), None, Way::Typed, ship)),
            Some(Next::Fly)
        );
        let w = wait(|| l.poll_joining().map(Result::unwrap));
        g = l.enter(w, ship).unwrap();
        assert_eq!(at(&g), 0);
        for _ in 0..20 {
            turn(&mut l, &mut g);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(g.mode_command("?return"));
        wait(|| {
            for (l, g) in &mut all {
                turn(l, g);
            }
            turn(&mut l, &mut g);
            let me = &g.world.players[g.me as usize];
            (at(&g) == 1 && on(&g) && !me.spectating && me.frequency == his).then_some(())
        });
        all.push((l, g));
        for l in all.into_iter().map(|a| a.0).chain([h]) {
            let base = l.base.clone();
            drop(l);
            let _ = std::fs::remove_dir_all(base);
        }
    }

    /// A host who sends something else than he announced: nothing is put
    /// anywhere.
    #[test]
    fn a_bad_download_leaves_nothing() {
        use net::link::Acceptor;
        let good = |path: &str, data: &[u8]| FileInfo {
            path: path.into(),
            size: data.len() as u32,
            sha: net::cert::sha256(data),
        };
        let text = b"name = X\nmap = svs\nships = svs\nmode = none\n";
        let the_crate = || good("crates/x.crate", text);
        let evil = [
            // Announced one thing, sent another.
            (
                vec![the_crate()],
                b"name = Y\nmap = svs\nships = svs\nmode = none\n".to_vec(),
            ),
            // Somewhere it doesn't belong.
            (vec![the_crate(), good("../x.conf", text)], text.to_vec()),
            // Not what its name says.
            (
                vec![the_crate(), good("library/modes/x.mode", text)],
                text.to_vec(),
            ),
            // A zone that can't be played.
            (
                vec![good("crates/x.crate", b"name = X\n")],
                b"name = X\n".to_vec(),
            ),
        ];
        for (i, (list, data)) in evil.into_iter().enumerate() {
            let net = net::memory::Net::new(1, 0, 0, 0);
            let mut l = lan(&format!("bad{i}"));
            l.joining = Some(Joining {
                link: Box::new(net.connect()),
                stage: Stage::Looking(None, Vec::new()),
                ship: ShipKind::Warbird,
                own: false,
                home: true,
                agreed: None,
                guests: true,
                again: Then::Nothing,
                tickets: None,
                without: None,
            });
            let mut host = net.acceptor().accept().unwrap();
            let zone = ToClient::Zone {
                pilots: None,
                guests: true,
                tickets: None,
                zone: "x".into(),
                zone_name: "X".into(),
                host: "Eve".into(),
                arenas: vec!["x".into()],
                files: list.len() as u16,
                public: false,
            };
            host.send(true, zone.encode());
            host.send(true, ToClient::Files(list).encode());
            let e = wait(|| {
                while let Some(LinkEvent::Message(m)) = host.poll() {
                    if let Some(ToServer::Ask { file, at }) = ToServer::decode(&m) {
                        let data = data.clone();
                        host.send(true, ToClient::Piece { file, at, data }.encode());
                    }
                }
                l.poll_joining()
            });
            let e = e.unwrap_err();
            println!("{e}");
            // (Our own key aside.)
            let mut left = testzone::tree(&l.base);
            left.remove("lan/player.key");
            assert_eq!(left.len(), 0, "{e}");
            assert!(!l.take_new_files());
        }
    }

    /// Scores come back: the host's too, after a restart, a new version of
    /// the game in a new folder and an edited zone, until he resets them.
    #[test]
    fn scores_come_back() {
        use crate::arena_builder::pack;
        use crate::game::Game;
        use sim::player::Score;
        let _alone = alone();
        let ship = ShipKind::Warbird;
        let first = lan("scorehost");
        testzone::build(&first.base);
        let (mut base, dir) = (first.base.clone(), first.dir.clone());
        drop(first);
        let guest = lan("scoreguest");
        let guest_base = guest.base.clone();
        let guest_dir = guest.dir.clone();
        drop(guest);

        let start = |base: &Path| {
            let mut h = Lan::with_dir(base, dir.clone());
            h.profile.begin("Dave");
            h.profile.firewall_told = true;
            h.lists(vec!["warzone night".into()]);
            assert_eq!(h.choose_deploy(0), Some(Next::Beacons));
            assert!(h.dialog.is_none(), "{:?}", h.dialog);
            h
        };
        let join = |h: &Lan, l: &mut Lan, own: bool| {
            let port = h.beacons[0].beacon.port();
            let to = Target::At(([127, 0, 0, 1], port).into());
            l.join(to, None, if own { Way::Own } else { Way::Typed }, ship)
                .unwrap();
        };
        let enter = |l: &mut Lan| {
            let w = wait(|| l.poll_joining().map(Result::unwrap));
            l.enter(w, ship).unwrap()
        };
        let mut chat = crate::chat::Chat::default();
        let mut turn = |l: &mut Lan, game: &mut Game| {
            let now = l.now();
            let s = l.session.as_mut().unwrap();
            assert_eq!(s.poll(game, &mut chat, now), None);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(game, now);
        };
        let mine = |g: &Game| g.player().score();
        let ann = || {
            let mut g = Lan::with_dir(&guest_base, guest_dir.clone());
            g.profile.begin("Ann");
            g
        };

        // Ann is killed once by Dave.
        let mut h = start(&base);
        let port = h.beacons[0].beacon.port();
        let to = Target::At(([127, 0, 0, 1], port).into());
        h.join(to, None, Way::Own, ship).unwrap();
        let mut his = enter(&mut h);
        let mut g = ann();
        join(&h, &mut g, false);
        let mut hers = enter(&mut g);
        assert_eq!(mine(&hers), Score::default());
        wait(|| {
            turn(&mut h, &mut his);
            turn(&mut g, &mut hers);
            let up = |g: &Game| g.world.players.iter().filter(|p| p.in_game).count() == 2;
            (up(&his) && up(&hers)).then_some(())
        });
        let me = hers.me;
        hers.world.outside(|w| w.kill(me as usize, 1 - me));
        wait(|| {
            turn(&mut h, &mut his);
            turn(&mut g, &mut hers);
            (mine(&his).wins == 1 && mine(&hers).losses == 1).then_some(())
        });
        let (dave_had, ann_had) = (mine(&his), mine(&hers));
        assert!(dave_had.points > 0 || dave_had.wins == 1);

        // She leaves and comes back.
        g.leave();
        drop(g);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let mut g = ann();
        join(&h, &mut g, false);
        let mut hers = enter(&mut g);
        let end = Instant::now() + std::time::Duration::from_secs(10);
        while mine(&hers) != ann_had {
            assert!(Instant::now() < end, "Ann's score: {:?}", mine(&hers));
            turn(&mut g, &mut hers);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        // Another arena has its own scores.
        assert!(g.go_to_arena(2, ship));
        let mut elsewhere = enter(&mut g);
        for _ in 0..50 {
            turn(&mut g, &mut elsewhere);
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(mine(&elsewhere), Score::default());
        g.leave();
        h.leave();
        drop((g, h));

        // A new version in a new folder, the zone edited: other settings,
        // the first arena built anew under its name.
        let new = base.with_extension("new");
        let _ = std::fs::remove_dir_all(&new);
        for (path, bytes) in testzone::tree(&base) {
            testzone::put(&new, &path, &bytes);
        }
        let old_base = std::mem::replace(&mut base, new);
        let at = base.join("arenas/My Duel/My Duel.arena");
        let mut p = pack::read(&at).unwrap();
        assert_eq!(p.number.len(), 32, "numbered when it was deployed");
        p.number = crate::zonecrate::new_number();
        p.settings = testzone::conf("another");
        crate::arena_builder::manage::save(&base, &at, &p).unwrap();
        let mut h = start(&base);
        for own in [true, false] {
            let want = if own { dave_had } else { ann_had };
            let mut other = ann();
            let l = if own { &mut h } else { &mut other };
            let to = Target::At(
                (
                    [127, 0, 0, 1],
                    l.beacons.first().map_or(0, |d| d.beacon.port()),
                )
                    .into(),
            );
            if own {
                l.join(to, None, Way::Own, ship).unwrap();
            } else {
                join(&h, &mut other, false);
            }
            let l = if own { &mut h } else { &mut other };
            let mut game = enter(l);
            let end = Instant::now() + std::time::Duration::from_secs(10);
            while mine(&game) != want {
                assert!(Instant::now() < end, "{own}: {:?}", mine(&game));
                turn(l, &mut game);
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            if own {
                l.leave();
            } else {
                // The reset, while she plays.
                h.reset_scores(true, 0);
                let end = Instant::now() + std::time::Duration::from_secs(10);
                while mine(&game) != Score::default() {
                    assert!(Instant::now() < end, "not reset");
                    turn(&mut other, &mut game);
                    std::thread::sleep(std::time::Duration::from_millis(2));
                }
                other.leave();
            }
        }
        // The list in Storage Depot shows the zone; nobody has a score now.
        h.kept_at = None;
        let rows = h.lists(Vec::new()).scores;
        assert_eq!(rows.len(), 1);
        assert!(
            rows[0].text.starts_with("Warzone Night"),
            "{}",
            rows[0].text
        );
        h.shut_down(0);
        // Deployed again at once: the same book, though the old beacon may
        // still be saying goodbye.
        h.lists(vec!["warzone night".into()]);
        assert_eq!(h.choose_deploy(0), Some(Next::Beacons));
        assert!(h.beacons[0].book.is_some());
        drop(h);
        for d in [old_base, base, guest_base] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn earlier_versions_files_move_in() {
        let l = lan("movein");
        let (old, new) = (l.base.join("lan"), l.base.join("user"));
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("player.txt"), "name = Dave").unwrap();
        std::fs::write(old.join("server.key"), "k").unwrap();
        move_in(&old, &new);
        let read = |f: &str| std::fs::read_to_string(new.join(f)).ok();
        assert_eq!(read("player.txt").as_deref(), Some("name = Dave"));
        std::fs::write(old.join("player.txt"), "name = Old").unwrap();
        move_in(&old, &new);
        assert_eq!(read("player.txt").as_deref(), Some("name = Dave"), "once");
        let _ = std::fs::remove_dir_all(&l.base);
    }

    #[test]
    fn what_is_home_and_what_is_the_internet() {
        let home = |t: &str| is_home(&read_address(t).unwrap());
        for t in [
            "192.168.1.20",
            "10.1.2.3:7651",
            "172.16.0.1",
            "169.254.3.4",
            "127.0.0.1",
            "[::1]",
            "fe80::1",
            "fd00::5",
            "DAVES-PC",
            "daves-pc.local",
            "::ffff:192.168.1.20",
        ] {
            assert!(home(t), "{t}");
        }
        for t in [
            "8.8.8.8",
            "172.32.0.1",
            "100.64.0.1",
            "2001:db8::1",
            "zone.example.com",
            "::ffff:8.8.8.8",
        ] {
            assert!(!home(t), "{t}");
        }
    }

    /// LAN history never goes online (owner, 2026-12-24): a public zone sees
    /// another key, also when it says it is a LAN beacon, or when it stands
    /// in the same house.
    #[test]
    fn the_lan_key_never_leaves_the_lan() {
        let mut l = lan("keys");
        l.profile.begin("Dave");
        let key_shown = |l: &mut Lan, home: bool, public: bool| {
            let net = net::memory::Net::new(1, 0, 0, 0);
            let (mut server, mine) = net.pair();
            l.set_online(!home);
            l.joining = Some(Joining {
                link: Box::new(mine),
                stage: Stage::Looking(None, Vec::new()),
                ship: ShipKind::Warbird,
                own: false,
                home,
                agreed: None,
                guests: true,
                again: Then::Nothing,
                tickets: None,
                without: None,
            });
            let zone = ToClient::Zone {
                pilots: None,
                guests: true,
                tickets: None,
                zone: "svs".into(),
                zone_name: "SVS".into(),
                host: "Eve".into(),
                arenas: vec!["svs".into()],
                files: 0,
                public,
            };
            server.send(true, zone.encode());
            assert!(l.poll_joining().is_none());
            let Some(LinkEvent::Message(m)) = server.poll() else {
                panic!()
            };
            match ToServer::decode(&m) {
                Some(ToServer::Hello {
                    key, host_secret, ..
                }) => {
                    assert_eq!(host_secret, 0);
                    key
                }
                m => panic!("{m:?}"),
            }
        };
        let lan_key = Key::load_or_make(&l.dir).unwrap().id();
        assert_eq!(key_shown(&mut l, true, false), lan_key);
        let online = Key::load_or_make(&l.dir.join("online")).unwrap().id();
        assert_ne!(online, lan_key);
        for (home, public) in [(true, true), (false, true), (false, false)] {
            assert_eq!(key_shown(&mut l, home, public), online);
            assert_eq!(l.folder(), l.dir.join("online"));
        }
        assert_eq!(key_shown(&mut l, true, false), lan_key, "home again");
    }

    /// However a zone from a directory is chosen, it doesn't pass for a
    /// home's beacon.
    #[test]
    fn listed_zones_are_never_home() {
        let mut l = lan("listed");
        l.profile.begin("Dave");
        let ship = ShipKind::Warbird;
        let to = Target::read("127.0.0.1:47990", 1).unwrap();
        let zone = online::Found {
            target: to.clone(),
            fingerprint: [7; 32],
            card: Default::default(),
            ping: None,
            reach: Reach::Anywhere,
        };
        let home = |l: &mut Lan| l.joining.take().unwrap().home;
        l.in_menu = vec![zone.clone()];
        assert_eq!(l.enter_online(0, ship), Some(Next::Fly));
        assert!(!home(&mut l));
        l.online_picks = vec![Pick::Join(to.clone(), [7; 32], Way::Online(zone.reach))];
        assert_eq!(l.choose_online(0, ship), Some(Next::Fly));
        assert!(!home(&mut l));
        // As it was for the others.
        for (way, is) in [(Way::Lan, true), (Way::Own, true), (Way::Typed, true)] {
            l.join(to.clone(), Some([7; 32]), way, ship).unwrap();
            assert_eq!(home(&mut l), is, "{way:?}");
        }
        let far = Target::read("192.0.2.1", 1).unwrap();
        l.join(far, None, Way::Typed, ship).unwrap();
        assert!(!home(&mut l));
    }

    /// A zone on the internet, over the real network code: it asks before
    /// anything is downloaded, and nothing of it gets among the LAN records.
    #[test]
    fn a_public_zone_asks_before_the_first_download() {
        let _alone = alone();
        let h = lan("publichost");
        testzone::build(&h.base);
        let (files, _) = files::collect(&h.base, "warzone night").unwrap();
        let zone = Arc::new(Zone::own(files).unwrap());
        let about = About {
            zone: zone.key.clone(),
            zone_name: zone.name().into(),
            arenas: zone.arenas(),
            copies: zone.copies(),
            files: zone.files.clone(),
            version: VERSION.into(),
            ..Default::default()
        };
        let arenas = (0..about.arenas.len())
            .map(|i| -> server::Maker {
                let zone = zone.clone();
                Box::new(move || Ok(Box::new(host::Host::new(zone.host(i)?, "1"))))
            })
            .collect();
        let public = server::Public {
            bans: Default::default(),
            roll: None,
            grounds: None,
            port: 47350,
            most: 9,
            owner: [1; 32],
            owners: Default::default(),
            description: String::new(),
            news: String::new(),
            listed: Default::default(),
        };
        let id = Identity::make().unwrap();
        let book = Book::open(&h.dir.join("z.scores"), "Z").unwrap().0;
        let places = book.places(&zone.numbered_arenas());
        let book = Some((Arc::new(book), places));
        let b = Beacon::start_public(about, &id, arenas, book, public).unwrap();
        let to: SocketAddr = (Ipv4Addr::LOCALHOST, b.port()).into();

        let mut g = lan("publicguest");
        g.profile.begin("Ann");
        let ship = ShipKind::Warbird;
        let asked = |g: &mut Lan| {
            g.join(to.into(), None, Way::Typed, ship).unwrap();
            wait(|| {
                assert!(g.poll_joining().is_none());
                g.dialog.clone()
            })
        };
        let d = asked(&mut g);
        assert!(
            matches!(&d, Dialog::Download { zone, files, bytes }
                if zone == "Warzone Night" && *files > 10 && *bytes > 100_000),
            "{d:?}"
        );
        assert_eq!(g.answered(Answer::No, ship), None);
        assert_eq!(wait(|| g.poll_joining()).unwrap_err(), "", "he knows why");
        assert!(!g.base.join("crates").exists());
        asked(&mut g);
        g.answered(Answer::Yes, ship);
        let w = wait(|| g.poll_joining()).unwrap();
        assert!(g.base.join("crates/Warzone Night.crate").is_file());
        let mut game = g.enter(w, ship).unwrap();
        let mut chat = crate::chat::Chat::default();
        let watching = g.session.as_ref().unwrap().witness.as_ref().unwrap();
        assert!(!watching.keeps_copies(), "LAN only");
        for _ in 0..300 {
            let now = g.now();
            let s = g.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut game, &mut chat, now), None);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(&mut game, now);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        g.leave();
        copies::wait();
        let there: Vec<String> = testzone::tree(&g.dir).into_keys().collect();
        assert!(there.iter().any(|p| p == "online/player.key"), "{there:?}");
        assert!(
            there.iter().any(|p| p.starts_with("online/seen/")),
            "{there:?}"
        );
        assert!(there.iter().all(|p| p.starts_with("online/")), "{there:?}");
        let kept = |t: &str| there.iter().any(|p| p.contains(t));
        assert!(!kept("copies") && !kept("notes"), "LAN only: {there:?}");
        // The second time there is nothing to ask.
        g.join(to.into(), None, Way::Typed, ship).unwrap();
        assert!(wait(|| g.poll_joining()).is_ok());
        assert_eq!(g.dialog, None);
    }

    /// Types into the window about pilots, field by field, and does it.
    fn fill(w: &mut pilots::Window, all: &[(pilots::Field, &str)]) {
        fill_only(w, all);
        w.press(pilots::Hit::Do);
        settle(w);
    }

    fn fill_only(w: &mut pilots::Window, all: &[(pilots::Field, &str)]) {
        use look::panel::{Input, Pages};
        for (f, t) in all {
            w.press(pilots::Hit::Type(*f));
            Pages::update(
                w,
                Input {
                    back: 200,
                    letters: t.chars().collect(),
                    ..Default::default()
                },
            );
        }
    }

    fn settle(w: &mut pilots::Window) {
        use look::panel::{Input, Pages};
        wait(|| {
            Pages::update(w, Input::default());
            (!w.is_busy()).then_some(())
        });
    }

    fn text_of(w: &pilots::Window) -> String {
        use look::panel::Pages;
        let line = |l: &look::panel::Line<pilots::Hit>| {
            let p = l.left.iter().chain(&l.right);
            p.map(|p| p.text.clone()).collect::<String>()
        };
        let q = w.question().map_or(String::new(), |q| q.text);
        w.lines().iter().map(line).collect::<Vec<_>>().join("\n") + &q
    }

    /// A public zone in the directory at `at`, with svs in two arenas.
    fn night(h: &Lan, at: &str, port: u16) -> (Beacon, Arc<server::pilots::Roll>) {
        let zone = Arc::new(Zone::built_in("svs").unwrap());
        let about = About {
            zone: zone.key.clone(),
            zone_name: "Night".into(),
            arenas: vec!["one".into(), "two".into()],
            copies: zone.copies(),
            version: VERSION.into(),
            ..Default::default()
        };
        let arenas = (0..2)
            .map(|_| -> server::Maker {
                let zone = zone.clone();
                Box::new(move || Ok(Box::new(host::Host::new(zone.host(0)?, "1"))))
            })
            .collect();
        let roll = Arc::new(server::pilots::Roll::open(&h.base.join("roll"), true).0);
        let public = server::Public {
            bans: Default::default(),
            roll: Some((roll.clone(), Box::new(|_| Ok(())))),
            grounds: None,
            port,
            most: 9,
            owner: [1; 32],
            owners: Default::default(),
            description: String::new(),
            news: String::new(),
            listed: server::listing::Listed {
                directories: vec![at.to_owned()],
                ..Default::default()
            },
        };
        let id = Identity::make().unwrap();
        let b = Beacon::start_public(about, &id, arenas, None, public).unwrap();
        (b, roll)
    }

    /// The database is a program of its own; the directory points to it.
    #[test]
    fn a_pilot_enters_with_a_ticket() {
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("tickethost");
        let set = directory::Settings {
            port: 47510,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let to_it = directory::Settings {
            port: 47520,
            pilots: directory::Pilots::At(format!("127.0.0.1:{}", db.port())),
            ..Default::default()
        };
        let d = directory::start(&h.base.join("dir"), &to_it).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        let (b, roll) = night(&h, &at, 47530);
        let to: SocketAddr = (Ipv4Addr::LOCALHOST, b.port()).into();
        wait(|| roll.about().pilots);
        wait(|| (roll.now().state == "in use").then_some(()));
        assert!(roll.about().tickets.is_some());
        let player = |name: &str| {
            let mut g = lan(name);
            g.directories.add(&at).unwrap();
            let folder = g.dir.join(ONLINE);
            let mut t = pilots::any(&folder, std::slice::from_ref(&at)).unwrap();
            let who = (name, "seven red tigers", "");
            accounts::pilot::make(&folder, &mut t, who, "", None).unwrap();
            g
        };
        let (mut ann, mut bob) = (player("Ann"), player("Bob"));
        let ship = ShipKind::Warbird;
        // At a typed address: whose zone it is the connection says.
        ann.join(to.into(), None, Way::Typed, ship).unwrap();
        let w = wait(|| ann.poll_joining()).unwrap();
        assert_eq!((&w.name[..], w.pilot, w.arena), ("Ann", true, 0));
        ann.enter(w, ship).unwrap();
        // The database is gone. She goes on to another arena.
        drop(db);
        wait(|| (roll.now().state != "in use").then_some(()));
        assert!(ann.go_to_arena(1, ship));
        let w = wait(|| ann.poll_joining()).unwrap();
        assert_eq!((&w.name[..], w.arena), ("Ann", 1));
        ann.enter(w, ship).unwrap();
        ann.leave();
        // She comes back: nobody can say that it is her now. Nor of Bob. They play, with
        // ^, at once, and are told why; also where the owner lets nobody in without.
        let began = Instant::now();
        roll.set_guests(false);
        wait(|| roll.about().guests.then_some(()));
        for (g, name) in [(&mut ann, "^Ann"), (&mut bob, "^Bob")] {
            let w = wait(|| {
                g.join(to.into(), None, Way::Typed, ship).unwrap();
                wait(|| g.poll_joining()).ok()
            });
            assert_eq!((&w.name[..], w.pilot), (name, false));
            let said = g.take_said().concat();
            assert!(said.contains("PFRS couldn't confirm"), "{said}");
            g.leave();
        }
        assert!(began.elapsed().as_secs() < 30, "{:?}", began.elapsed());
        // It is back.
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let w = wait(|| {
            bob.join(to.into(), None, Way::Typed, ship).unwrap();
            wait(|| bob.poll_joining()).ok()
        });
        assert_eq!(&w.name[..], "Bob");
        drop((db, d));
    }

    #[test]
    fn a_directory_goes_by_its_name() {
        let d = |name: &str, address: &str| online::Shown {
            address: address.into(),
            name: name.into(),
            zones: 1,
            state: Ok(true),
            changed: false,
            health: None,
        };
        let titles = |all: &[online::Shown]| directory_titles(all).join(", ");
        let (a, b) = ("192.0.2.1:7700", "192.0.2.2:7700");
        assert_eq!(titles(&[d("Mine", a), d("Ours", b)]), "Mine, Ours");
        // He typed it just now, and it doesn't answer.
        assert_eq!(titles(&[d("", a)]), a);
        let both = format!("Mine ({a}), Mine ({b})");
        assert_eq!(titles(&[d("Mine", a), d("Mine", b)]), both);
    }

    /// The first start asks for a name, for everything; then LAN and online go their own
    /// ways (owner, 2027-01-01).
    #[test]
    fn two_names() {
        let mut l = lan("names");
        l.profile = Profile::default();
        assert_eq!(l.plate().word, "click to choose a name");
        l.see_to_names(false);
        assert!(l.dialog.is_none(), "not before he sees the hangar");
        l.see_to_names(true);
        assert!(matches!(l.dialog, Some(Dialog::Name { .. })));
        // He doesn't want to, now: nobody nags.
        l.answered(Answer::No, ShipKind::Warbird);
        l.see_to_names(true);
        assert!(l.dialog.is_none());
        l.plate_clicked();
        let Some(Dialog::Name { text, .. }) = &mut l.dialog else {
            panic!()
        };
        *text = "Dave".into();
        l.answered(Answer::Yes, ShipKind::Warbird);
        assert_eq!((&l.profile.name[..], &l.profile.lan[..]), ("Dave", "Dave"));
        let p = l.plate();
        assert_eq!(
            (&p.name[..], &p.word[..], p.good),
            ("Dave", "name on this computer only", false)
        );
        l.dialog = Some(Dialog::LanName {
            text: "Couch".into(),
        });
        l.answered(Answer::Yes, ShipKind::Warbird);
        l.open_pilots(pilots::View::Plain);
        let Some(Dialog::Pilot(w)) = l.dialog.clone() else {
            panic!()
        };
        fill(&mut w.0.borrow_mut(), &[(pilots::Field::Name, "Ace")]);
        l.answered(Answer::No, ShipKind::Warbird);
        assert_eq!((&l.profile.name[..], &l.profile.lan[..]), ("Ace", "Couch"));
        let again = Profile::load(&l.dir);
        assert_eq!((&again.name[..], &again.lan[..]), ("Ace", "Couch"));
        // Each is shown where it belongs.
        for (online, name) in [(false, "Couch"), (true, "Ace")] {
            l.set_online(online);
            let ToServer::Hello { who, .. } = l.hello(None, 0, (ShipKind::Warbird, false), None)
            else {
                panic!()
            };
            assert_eq!(who, Who::Guest(name.into()));
        }
    }

    /// A zone asks for the password: a small window, and then straight into the zone (owner,
    /// 2027-01-01).
    #[test]
    fn from_the_password_into_the_zone() {
        use look::panel::Pages;
        use pilots::{Field, Hit};
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("straighthost");
        let set = directory::Settings {
            port: 47660,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let to_it = directory::Settings {
            port: 47670,
            pilots: directory::Pilots::At(format!("127.0.0.1:{}", db.port())),
            ..Default::default()
        };
        let d = directory::start(&h.base.join("dir"), &to_it).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        let (b, roll) = night(&h, &at, 47680);
        let to: SocketAddr = (Ipv4Addr::LOCALHOST, b.port()).into();
        wait(|| roll.about().pilots);
        wait(|| (roll.now().state == "in use").then_some(()));
        let ship = ShipKind::Warbird;
        let mut g = lan("straight");
        g.profile.begin("Zed");
        g.directories.add(&at).unwrap();
        let folder = g.dir.join(ONLINE);
        let mut t = pilots::any(&folder, std::slice::from_ref(&at)).unwrap();
        let who = ("Ann", "seven red tigers", "");
        let mut a = accounts::pilot::make(&folder, &mut t, who, "", None).unwrap();
        a.log_out(&mut t, false).unwrap();
        g.look_who();
        let ask = |g: &mut Lan| {
            g.join(to.into(), None, Way::Typed, ship).unwrap();
            assert_eq!(wait(|| g.poll_joining()).unwrap_err(), "");
            assert!(matches!(g.dialog, Some(Dialog::LoggedOut { .. })));
            g.answered(Answer::Yes, ship);
            let Some(Dialog::Pilot(w)) = g.dialog.clone() else {
                panic!()
            };
            settle(&mut w.0.borrow_mut());
            w
        };
        // He thinks better of it: the way back leads back, not into all about pilots.
        let w = ask(&mut g);
        let t = text_of(&w.0.borrow());
        assert!(t.contains("Ann") && !t.contains("Zed"), "{t}");
        assert!(t.contains("[Log in]") && t.contains("Stay logged in"));
        let tabs = w.0.borrow().tabs();
        assert_eq!(tabs, [("Back", Hit::Close, false)]);
        w.0.borrow_mut().press(Hit::Close);
        assert_eq!(g.answered(Answer::No, ship), None);
        // A wrong password: it stays open, ready for the next try.
        let w = ask(&mut g);
        {
            let mut w = w.0.borrow_mut();
            fill(&mut w, &[(Field::Password, "seven red tigerz")]);
            assert!(w.is_warning() && !w.done());
            w.press(Hit::Ok);
            assert_eq!(w.typing(), Some(Hit::Type(Field::Password)));
            fill(&mut w, &[(Field::Password, "seven red tigers")]);
            assert!(w.done(), "{}", text_of(&w));
        }
        assert_eq!(g.answered(Answer::No, ship), Some(Next::Fly));
        let w = wait(|| g.poll_joining()).unwrap();
        assert_eq!((&w.name[..], w.pilot), ("Ann", true));
        // From the plate it is only the window: it leads nowhere.
        g.leave();
        g.open_pilots(pilots::View::All);
        assert_eq!(g.answered(Answer::No, ship), None);
    }

    /// Every page of the window about pilots is small, in the middle, and holds all of its
    /// lines without cutting one.
    #[test]
    fn the_window_about_pilots_is_small() {
        use look::panel::{frame_of, Pages};
        use look::text::BitmapFont;
        use pilots::{Hit, View};
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("smallhost");
        let set = directory::Settings {
            port: 47690,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let at = format!("127.0.0.1:{}", db.port());
        let dir = h.dir.join(ONLINE);
        let mut t = pilots::any(&dir, std::slice::from_ref(&at)).unwrap();
        // (As long as a name can be.)
        let who = ("Wwwwwwwwwwwwwwwwwwwwwww", "seven red tigers", "");
        let a = accounts::pilot::make(&dir, &mut t, who, "", None).unwrap();
        let (w1, b) = ((a.book, a.id), a.book);
        let mut w = pilots::Window::new(&dir, vec![at], who.0, View::All);
        settle(&mut w);
        wait(|| {
            Pages::update(&mut w, look::panel::Input::default());
            text_of(&w).contains("[Make a pilot...]").then_some(())
        });
        let all = [
            View::All,
            View::One(w1),
            View::Make(b),
            View::Enter(b),
            View::Forgot(b),
            View::Code(b),
            View::Change(w1),
            View::Email(w1),
            View::Linked(w1, false),
            View::Linked(w1, true),
            View::Out(w1),
            View::Plain,
            View::Rename(w1),
            View::Delete(w1),
        ];
        for stays in [false, true] {
            w.press(Hit::Stay(stays));
            for v in all {
                w.press(Hit::Go(v));
                settle(&mut w);
                let size = (1024.0, 768.0);
                let f = frame_of(&w, size);
                assert!(f.h < 500.0 && f.w < 700.0, "{v:?}: {f:?}");
                assert!((f.y - (size.1 - f.y - f.h)).abs() <= 2.0, "{v:?}: {f:?}");
                let columns = BitmapFont::columns(f.w - 32.0);
                for l in Pages::lines(&w) {
                    let n = |p: &[look::panel::Piece<Hit>]| -> usize {
                        p.iter().map(|p| p.text.chars().count()).sum()
                    };
                    let long = n(&l.left) + n(&l.right) + l.right.len();
                    let wraps = l.left.len() == 1 && l.right.is_empty() && l.left[0].hit.is_none();
                    assert!(
                        wraps || long <= columns,
                        "{v:?}, {long} of {columns}: {l:?}"
                    );
                }
                let mut list = look::widgets::List::default();
                let shown = look::panel::rows(&w, size);
                assert!(
                    look::panel::count(&w, size) <= shown,
                    "{v:?} needs the wheel"
                );
                // (A caret blinks: that needs a window.)
                if w.typing().is_some() {
                    continue;
                }
                let drawn = look::panel::page(&w, &mut list, size);
                assert!(
                    drawn.iter().all(|d| d.rect.y + d.rect.h <= f.y + f.h),
                    "{v:?}"
                );
            }
        }
        drop(db);
    }

    /// Two pilots on one computer: the one he chose isn't logged in. Nobody flies as the
    /// other one by mistake.
    #[test]
    fn whom_he_chose_he_is() {
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("chosenhost");
        let set = directory::Settings {
            port: 47650,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let at = format!("127.0.0.1:{}", db.port());
        let dir = h.dir.join(ONLINE);
        let mut t = pilots::any(&dir, std::slice::from_ref(&at)).unwrap();
        let mut made = ["Ann", "Bob"].map(|n| {
            let who = (n, "seven red tigers", "");
            accounts::pilot::make(&dir, &mut t, who, "", None).unwrap()
        });
        let name = |a: Option<accounts::pilot::Account>| a.map(|a| a.name);
        let w = |id| pilots::Hit::Fly((made[0].book, id));
        let (ann, bob) = (w(made[0].id), w(made[1].id));
        let mut w = pilots::Window::new(&dir, vec![at.clone()], "", pilots::View::All);
        w.press(ann);
        assert_eq!(name(pilots::account(&dir)), Some("Ann".into()));
        w.press(bob);
        assert_eq!(name(pilots::account(&dir)), Some("Bob".into()));
        let mut t = pilots::any(&dir, std::slice::from_ref(&at)).unwrap();
        made[1].log_out(&mut t, false).unwrap();
        assert_eq!(name(pilots::account(&dir)), None);
        assert_eq!(name(pilots::flies(&dir)), Some("Bob".into()));
        drop(db);
    }

    /// What the plate says while the PFRS comes and goes; and the next start of a game
    /// that stays logged in, and of one that doesn't.
    #[test]
    fn the_plate_and_the_next_start() {
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("platehost");
        let set = directory::Settings {
            port: 47640,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let at = format!("127.0.0.1:{}", db.port());
        let mut g = lan("plate");
        g.directories.add(&at).unwrap();
        g.profile.begin("Ann");
        let folder = g.dir.join(ONLINE);
        let mut t = pilots::any(&folder, std::slice::from_ref(&at)).unwrap();
        let who = ("Ann", "seven red tigers", "");
        let mut a = accounts::pilot::make(&folder, &mut t, who, "", None).unwrap();
        g.look_who();
        let says = |g: &mut Lan, word: &str| {
            wait(|| {
                g.see_to_names(true);
                g.standing_at = g.standing_at.filter(|_| g.looking.is_some());
                (g.plate().word == word).then_some(())
            });
        };
        says(&mut g, "confirmed in the PFRS");
        assert!(g.dialog.is_none() && g.plate().good);
        // No address anywhere: what its owner calls it (owner, 2027-01-01).
        let mut w = pilots::Window::new(&folder, vec![at.clone()], "", pilots::View::All);
        wait(|| {
            settle(&mut w);
            (!text_of(&w).contains("Asking your directories")).then_some(())
        });
        let all = text_of(&w);
        assert!(
            all.contains("Pilot Flight Reporting System (PFRS)") && !all.contains("127.0.0.1"),
            "{all}"
        );
        for v in [
            pilots::View::One((a.book, a.id)),
            pilots::View::Delete((a.book, a.id)),
        ] {
            w.press(pilots::Hit::Go(v));
            settle(&mut w);
            assert!(!text_of(&w).contains("127.0.0.1"), "{}", text_of(&w));
        }
        w.press(pilots::Hit::Go(pilots::View::One((a.book, a.id))));
        settle(&mut w);
        assert!(text_of(&w).contains("PFRS"));
        db.change(|s| s.name = "Ace League".into()).unwrap();
        wait(|| {
            let t = pilots::any(&folder, std::slice::from_ref(&at)).ok()?;
            (t.name == "Ace League").then_some(())
        });
        // The next start: nothing opens by itself, and the plate says how it is. A click
        // on it leads to the password.
        let next = |g: &mut Lan| {
            accounts::pilot::close_game(&g.dir.join(ONLINE));
            (g.standing, g.standing_at, g.asked) = (None, None, false);
            g.look_who();
        };
        next(&mut g);
        says(&mut g, "not logged in: you are ^Ann");
        for _ in 0..3 {
            g.see_to_names(true);
            assert!(g.dialog.is_none());
        }
        wait(|| {
            g.see_to_names(true);
            g.standing.as_ref().filter(|s| s.answers).map(|_| ())
        });
        g.copied = Some("used elsewhere, too".into());
        g.plate_clicked();
        let Some(Dialog::Pilot(w)) = g.dialog.take() else {
            panic!()
        };
        settle(&mut w.0.borrow_mut());
        let all = text_of(&w.0.borrow());
        assert!(
            all.contains("[Log in]") && all.contains("used elsewhere, too"),
            "{all}"
        );
        a = {
            let who = ("Ann", "seven red tigers");
            drop(a);
            accounts::pilot::enter(&folder, &mut t, who, "").unwrap()
        };
        a.stay(&mut t, true).unwrap();
        next(&mut g);
        says(&mut g, "confirmed in the PFRS");
        assert!(g.dialog.is_none());
        // Gone, and back.
        drop((t, db));
        says(&mut g, "PFRS away: you may be ^Ann");
        // The window finds that out, too, without a word in the way; and that it is back.
        let gone = "No Pilot Flight Reporting System (PFRS) answers right now";
        let mut w = pilots::Window::new(&folder, vec![at.clone()], "", pilots::View::All);
        wait(|| {
            settle(&mut w);
            text_of(&w).contains(gone).then_some(())
        });
        assert!(!w.is_warning());
        next(&mut g);
        says(&mut g, "PFRS away: you may be ^Ann");
        assert!(g.dialog.is_none(), "no use asking");
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        says(&mut g, "confirmed in the PFRS");
        let began = Instant::now();
        while text_of(&w).contains(gone) {
            assert!(began.elapsed().as_secs() < 40, "it never looked again");
            settle(&mut w);
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        drop(db);
    }

    /// The player's other directories: one is off, one has pilots of its own and
    /// was told ours. Neither keeps him out. Nor does his directory, once he
    /// knows where the database is.
    #[test]
    fn other_directories_do_not_keep_a_pilot_out() {
        accounts::lock::light_work();
        let _alone = alone();
        let h = lan("severalhost");
        let set = directory::Settings {
            port: 47560,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let to_it = directory::Settings {
            port: 47570,
            pilots: directory::Pilots::At(format!("127.0.0.1:{}", db.port())),
            ..Default::default()
        };
        let d = directory::start(&h.base.join("dir"), &to_it).unwrap();
        let old = directory::Settings {
            port: 47580,
            pilots: directory::Pilots::Here,
            ..Default::default()
        };
        let old = directory::start(&h.base.join("old"), &old).unwrap();
        let at = |port: u16| format!("127.0.0.1:{port}");
        let good = at(d.port());
        let (b, roll) = night(&h, &good, 47590);
        let to: SocketAddr = (Ipv4Addr::LOCALHOST, b.port()).into();
        wait(|| (roll.now().state == "in use").then_some(()));
        let key = roll.about().tickets.unwrap();
        // (Nobody answers there.)
        let hole = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let off = at(hole.local_addr().unwrap().port());
        let mut ann = lan("Several");
        let folder = ann.dir.join(ONLINE);
        let mut t = pilots::any(&folder, std::slice::from_ref(&good)).unwrap();
        assert_eq!(t.key, key);
        let who = ("Ann", "seven red tigers", "");
        accounts::pilot::make(&folder, &mut t, who, "", None).unwrap();
        let of_old = at(old.port());
        // (As the game does while it runs.)
        for _ in 0..2 {
            pilots::bring(&folder, &[good.clone(), of_old.clone()]);
        }
        // (A directory with pilots of its own hears nothing of ours.)
        let t = pilots::any(&folder, std::slice::from_ref(&of_old)).unwrap();
        assert!(!t.marks.contains(&roll.about().pilots.unwrap()));
        let ship = ShipKind::Warbird;
        let mut comes = |all: &[&String]| {
            for a in ann.directories.addresses() {
                ann.directories.remove(&a);
            }
            for a in all {
                ann.directories.add(a).unwrap();
            }
            ann.join(to.into(), None, Way::Typed, ship).unwrap();
            let r = wait(|| ann.poll_joining());
            ann.leave();
            r.map(|w| w.name)
        };
        assert_eq!(comes(&[&off, &good]), Ok("Ann".into()));
        assert_eq!(comes(&[&of_old, &good]), Ok("Ann".into()));
        drop(d);
        assert_eq!(comes(&[&off, &good]), Ok("Ann".into()));
        drop((db, old, hole));
    }

    /// From the first email to the last, as a player sees it: the address is linked with
    /// a code, the password is forgotten, and he is back at once. His other computer
    /// hears of it.
    #[test]
    fn a_forgotten_password() {
        accounts::lock::light_work();
        use pilots::{Field, Hit, View};
        let _alone = alone();
        let letters = accounts::mail::keep_letters();
        let code = |n: usize| {
            let text = wait(|| letters.lock().unwrap().get(n).map(|l| l.1.clone()));
            let at = text.find("code is: ").unwrap() + 9;
            text[at..at + 9].to_owned()
        };
        let h = lan("mailhost");
        let set = directory::Settings {
            port: 47610,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        db.set_mail(accounts::mail::Sender {
            server: "mail.example".into(),
            port: 465,
            address: "db@mail.example".into(),
            password: "x".into(),
        })
        .unwrap();
        let at = format!("127.0.0.1:{}", db.port());
        let folder = |n: &str| h.base.join(n);
        let open = |n: &str, v: View| {
            let mut w = pilots::Window::new(&folder(n), vec![at.clone()], "Ann", v);
            settle(&mut w);
            w
        };
        let book = pilots::any(&folder("pc"), std::slice::from_ref(&at))
            .unwrap()
            .mark;
        let (old, new) = ("seven red tigers", "eight blue whales");
        let mut w = open("pc", View::Make(book));
        assert!(text_of(&w).contains("will not be able to receive a password reset code"));
        fill(
            &mut w,
            &[
                (Field::Name, "Ann"),
                (Field::New, old),
                (Field::Again, old),
                (Field::Email, "ann@mail.com"),
            ],
        );
        assert!(
            text_of(&w).contains("[Link this address]"),
            "{}",
            text_of(&w)
        );
        fill(&mut w, &[(Field::Code, &code(0))]);
        let t = text_of(&w);
        assert!(
            t.contains("linked") && t.contains("[I forgot it...]"),
            "{t}"
        );
        // On another computer, without the password.
        let mut l = open("lap", View::Enter(book));
        l.press(Hit::Go(View::Forgot(book)));
        fill(
            &mut l,
            &[(Field::Name, "Ann"), (Field::Email, "ann@mail.com")],
        );
        let t = text_of(&l);
        assert!(
            t.contains("Send again in") && t.contains("logged out"),
            "{t}"
        );
        l.press(Hit::Stay(true));
        assert!(text_of(&l).contains("[x] Stay logged in"));
        let got = code(1);
        fill(
            &mut l,
            &[(Field::Code, &got), (Field::New, new), (Field::Again, new)],
        );
        let t = text_of(&l);
        assert!(t.contains("you stay logged in"), "{t}");
        assert!(
            !t.contains("was changed with a code"),
            "he did it himself: {t}"
        );
        // The first one is logged out, and is told, once.
        let n = pilots::news(&folder("pc"), std::slice::from_ref(&at));
        assert_eq!(n.reset.map(|r| (r.0, r.1)), Some((book, "Ann".into())));
        let n = pilots::news(&folder("pc"), std::slice::from_ref(&at));
        assert_eq!(n.reset, None);
        let which = (book, accounts::pilot::Account::all(&folder("pc"))[0].id);
        let t = text_of(&open("pc", View::One(which)));
        assert!(
            t.contains("was changed with a code") && t.contains("You aren't logged in"),
            "{t}"
        );
        // From the laptop: out everywhere, there too.
        l.press(Hit::Go(View::Out(which)));
        l.press(Hit::Do);
        settle(&mut l);
        let t = text_of(&l);
        assert!(
            t.contains("You aren't logged in") && t.contains("[Log in...]"),
            "{t}"
        );
        assert!(!accounts::pilot::Account::all(&folder("lap"))[0].stays());
        drop(db);
    }

    /// A pilot is made in the window, and flies in a zone, also from a second
    /// computer; each through the real network code.
    #[test]
    fn a_pilot_of_his_own() {
        accounts::lock::light_work();
        use pilots::{Field, Hit, View};
        let _alone = alone();
        let h = lan("pilothost");
        let set = directory::Settings {
            port: 47380,
            ..directory::Settings::database()
        };
        let db = directory::start(&h.base.join("db"), &set).unwrap();
        let set = directory::Settings {
            port: 47390,
            pilots: directory::Pilots::At(format!("127.0.0.1:{}", db.port())),
            ..Default::default()
        };
        let d = directory::start(&h.base.join("dir"), &set).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        let zone = Arc::new(Zone::built_in("svs").unwrap());
        let about = About {
            zone: zone.key.clone(),
            zone_name: "Night".into(),
            arenas: zone.arenas(),
            copies: zone.copies(),
            version: VERSION.into(),
            ..Default::default()
        };
        let arenas = (0..about.arenas.len())
            .map(|i| -> server::Maker {
                let zone = zone.clone();
                Box::new(move || Ok(Box::new(host::Host::new(zone.host(i)?, "1"))))
            })
            .collect();
        let roll = Arc::new(server::pilots::Roll::open(&h.base.join("roll"), true).0);
        let public = server::Public {
            bans: Default::default(),
            roll: Some((roll.clone(), Box::new(|_| Ok(())))),
            grounds: None,
            port: 47360,
            most: 9,
            owner: [1; 32],
            owners: Default::default(),
            description: String::new(),
            news: String::new(),
            listed: server::listing::Listed {
                directories: vec![at.clone()],
                ..Default::default()
            },
        };
        let id = Identity::make().unwrap();
        let book = Book::open(&h.dir.join("z.scores"), "Z").unwrap().0;
        let places = book.places(&zone.numbered_arenas());
        let book = Some((Arc::new(book), places));
        let b = Beacon::start_public(about, &id, arenas, book, public).unwrap();
        let to: SocketAddr = (Ipv4Addr::LOCALHOST, b.port()).into();
        let known = wait(|| roll.about().pilots);
        wait(|| (roll.now().state == "in use").then_some(()));

        let mut g = lan("pilotguest");
        g.profile.begin("Ann");
        g.directories.add(&at).unwrap();
        let ship = ShipKind::Warbird;
        let online = g.dir.join(ONLINE);
        // Without a pilot he is asked, and may go on without.
        let before = Key::load_or_make(&online).unwrap().id();
        let ask = |g: &mut Lan| {
            g.join(to.into(), None, Way::Typed, ship).unwrap();
            wait(|| {
                assert_eq!(g.poll_joining()?.unwrap_err(), "");
                g.dialog.clone()
            })
        };
        let q = ask(&mut g);
        assert!(matches!(&q, Dialog::NoPilot { guests: true, book, .. } if *book == known));
        assert_eq!(g.answered(Answer::No, ship), Some(Next::Fly));
        let w = wait(|| g.poll_joining()).unwrap();
        assert_eq!((&w.name[..], w.pilot), ("^Ann", false));
        g.leave();
        g.without.clear();
        // He makes one. The key he had becomes his pilot's.
        ask(&mut g);
        g.answered(Answer::Yes, ship);
        let Some(Dialog::Pilot(w)) = g.dialog.clone() else {
            panic!()
        };
        let mut w = w.0.borrow_mut();
        settle(&mut w);
        let new = [
            (Field::New, "seven red tigers"),
            (Field::Again, "seven red tigerz"),
        ];
        fill(&mut w, &new);
        assert!(text_of(&w).contains("aren't the same"), "{}", text_of(&w));
        assert!(!text_of(&w).contains("tigers"));
        w.press(Hit::Ok);
        fill(&mut w, &[(Field::Again, "seven red tigers")]);
        // The zone asked for it: now he goes in.
        assert!(look::panel::Pages::done(&*w), "{}", text_of(&w));
        drop(w);
        assert_eq!(g.answered(Answer::No, ship), Some(Next::Fly));
        assert_eq!(g.pilots, ["Ann"]);
        let a = pilots::account(&online).unwrap();
        assert_eq!(a.id, before, "his scores so far are his pilot's");
        // (And this computer's number is another one now.)
        assert_ne!(a.id, Key::load_or_make(&online).unwrap().id());
        assert_eq!(g.plate().name, "Ann");
        g.join(to.into(), None, Way::Typed, ship).unwrap();
        let w = wait(|| g.poll_joining()).unwrap();
        assert_eq!((&w.name[..], w.pilot), ("Ann", true));
        let mut game = g.enter(w, ship).unwrap();
        let mut chat = crate::chat::Chat::default();
        for _ in 0..400 {
            let now = g.now();
            let s = g.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut game, &mut chat, now), None);
            s.check_soon(now);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(&mut game, now);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let lines: Vec<_> = chat.messages.iter().map(|m| m.text.clone()).collect();
        let lines = lines.join("\n");
        assert!(!lines.contains("WARNING"), "{lines}");
        // The zone tells the database who is in it, his game does too.
        let mut chats = crate::chats::Chats::default();
        wait(|| {
            chats.frame(g.flown(), true, &mut chat);
            chats.is_up().then_some(())
        });
        let mut n = 0;
        wait(|| {
            if n % 100 == 0 {
                chats.command("?find ann");
            }
            n += 1;
            chats.frame(g.flown(), true, &mut chat);
            let now = g.now();
            let s = g.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut game, &mut chat, now), None);
            let mut all = chat.messages.iter();
            all.any(|m| m.text == "Ann is in Night.").then_some(())
        });
        // Her squad shows in the player list.
        chats.command("?squadcreate=The Aces:tiger");
        let t = std::time::Instant::now();
        wait(|| {
            chats.frame(g.flown(), true, &mut chat);
            let now = g.now();
            let s = g.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut game, &mut chat, now), None);
            let me = game.player().id;
            (game.squads == [(me, "The Aces".to_owned())]).then_some(())
        });
        println!("the zone knew after {:?}", t.elapsed());
        chats.close();
        // What the zone says of her is at the directory.
        g.leave();
        let world = g.world();
        let t = wait(|| {
            std::thread::sleep(std::time::Duration::from_millis(100));
            let t = world.pilot("ann").join().unwrap().unwrap();
            (!t.sheets.is_empty()).then_some(t)
        });
        assert_eq!(
            (&t.name[..], &t.sheets[0].1.zone_name[..]),
            ("Ann", "Night")
        );
        assert!(t.sheets[0].1.all.contains("played="), "{t:?}");
        assert!(world.pilot("nobody").join().unwrap().is_err());
        let w = wait(|| {
            g.join(to.into(), None, Way::Typed, ship).unwrap();
            wait(|| g.poll_joining()).ok()
        });
        g.enter(w, ship).unwrap();
        // Another choice counts from the next time he joins, and says so.
        g.open_pilots(View::One((known, a.id)));
        let Some(Dialog::Pilot(w)) = g.dialog.take() else {
            panic!()
        };
        settle(&mut w.0.borrow_mut());
        assert!(!text_of(&w.0.borrow()).contains("you are still"));
        w.0.borrow_mut().press(Hit::Without(known));
        let t = text_of(&w.0.borrow());
        assert!(t.contains("you are still Ann."), "{t}");
        w.0.borrow_mut().press(Hit::Fly((known, a.id)));
        assert!(!text_of(&w.0.borrow()).contains("you are still"));
        settle(&mut w.0.borrow_mut());
        // Whom he flies he can't delete.
        w.0.borrow_mut().press(Hit::Delete((known, a.id)));
        assert!(text_of(&w.0.borrow()).contains("You are flying this pilot"));
        g.leave();
        // A brother plays without: nobody takes him for Ann.
        for (hit, name) in [
            (Hit::Without(known), "^Ann"),
            (Hit::Fly((known, a.id)), "Ann"),
        ] {
            g.open_pilots(View::One((known, a.id)));
            let Some(Dialog::Pilot(w)) = g.dialog.take() else {
                panic!()
            };
            let mut w = w.0.borrow_mut();
            settle(&mut w);
            assert!(look::panel::Pages::lines(&*w).iter().any(|l| {
                let mut p = l.left.iter().chain(&l.right);
                p.any(|p| p.hit == Some(hit))
            }));
            w.press(hit);
            let w = wait(|| {
                g.join(to.into(), None, Way::Typed, ship).unwrap();
                wait(|| g.poll_joining()).ok()
            });
            assert_eq!(w.name, name);
            g.enter(w, ship).unwrap();
            g.leave();
        }
        // On a second computer: the same pilot, and nothing looks wrong.
        let mut l = lan("pilotlaptop");
        l.profile.begin("Someone");
        l.directories.add(&at).unwrap();
        l.open_pilots(View::Enter(known));
        let Some(Dialog::Pilot(w)) = l.dialog.take() else {
            panic!()
        };
        let mut w = w.0.borrow_mut();
        settle(&mut w);
        fill(
            &mut w,
            &[(Field::Name, "ann"), (Field::Password, "seven red tigers")],
        );
        assert!(
            text_of(&w).contains("[Log out everywhere...]"),
            "{}",
            text_of(&w)
        );
        // (The first one's connection may linger for a moment.)
        let w = wait(|| {
            l.join(to.into(), None, Way::Typed, ship).unwrap();
            wait(|| l.poll_joining()).ok()
        });
        assert_eq!((&w.name[..], w.pilot), ("Ann", true));
        let mut game = l.enter(w, ship).unwrap();
        let mut chat = crate::chat::Chat::default();
        for _ in 0..400 {
            let now = l.now();
            let s = l.session.as_mut().unwrap();
            assert_eq!(s.poll(&mut game, &mut chat, now), None);
            s.check_soon(now);
            game.run_tick(sim::ship::Input::NONE);
            s.after_ticks(&mut game, now);
            std::thread::sleep(std::time::Duration::from_millis(3));
        }
        let lines: Vec<_> = chat.messages.iter().map(|m| m.text.clone()).collect();
        let lines = lines.join("\n");
        assert!(!lines.contains("WARNING"), "{lines}");
        l.leave();
        // Taken off the laptop, he is only gone there; back with his password.
        {
            let folder = l.dir.join(ONLINE);
            let on = || accounts::pilot::Account::all(&folder);
            let chats = on()[0].chats();
            std::fs::create_dir_all(&chats).unwrap();
            std::fs::write(chats.join("x.chat"), "x").unwrap();
            let all = l.directories.addresses();
            let mut w = pilots::Window::new(&folder, all, "", View::All);
            settle(&mut w);
            assert!(text_of(&w).contains("[Delete...]"));
            w.press(Hit::Go(View::Delete((known, a.id))));
            assert!(text_of(&w).contains("can't be undone"), "{}", text_of(&w));
            assert_eq!(on().len(), 1);
            w.press(Hit::Delete((known, a.id)));
            assert_eq!(
                look::panel::Pages::note(&w),
                Some("Ann is off this computer.")
            );
            assert!(on().is_empty() && !chats.exists());
            w.press(Hit::Go(View::Enter(known)));
            let who = [(Field::Name, "Ann"), (Field::Password, "seven red tigers")];
            fill(&mut w, &who);
            assert_eq!(on().len(), 1, "{}", text_of(&w));
        }
        // The first computer goes off the list only with a code, if there is an address;
        // here is none, and the page says what that means.
        let which = (known, a.id);
        let all = l.directories.addresses();
        let mut w = pilots::Window::new(&l.dir.join(ONLINE), all, "", View::One(which));
        settle(&mut w);
        let t = text_of(&w);
        assert!(
            t.contains("will not be able to receive a password reset code"),
            "{t}"
        );
        assert!(!t.contains("[I forgot it...]"), "{t}");
        // Every page fits and can be drawn with the longest name.
        for v in [
            View::All,
            View::Email(which),
            View::Linked(which, false),
            View::Linked(which, true),
            View::Forgot(known),
            View::Code(known),
            View::Out(which),
            View::Plain,
        ] {
            w.press(Hit::Go(v));
            settle(&mut w);
            assert!(!text_of(&w).is_empty());
        }
        let p = "eight blue whales";
        w.press(Hit::Go(View::Change(which)));
        fill(
            &mut w,
            &[
                (Field::Password, "seven red tigers"),
                (Field::New, p),
                (Field::Again, p),
            ],
        );
        assert!(
            text_of(&w).contains("[Log out everywhere...]"),
            "{}",
            text_of(&w)
        );
        drop(w);
        // Nothing of all this lies in the clear on the disk.
        for (name, bytes) in testzone::tree(&g.dir) {
            for secret in ["seven red tigers", "eight blue whales"] {
                let there = bytes.windows(secret.len()).any(|x| x == secret.as_bytes());
                assert!(!there, "{name}");
            }
        }
        drop(b);
        drop((d, db));
    }
}
