//! What Zone Host shows and does, without drawing anything: every page is a
//! list of [`Line`]s with things to press on them, and pressing one is
//! [`App::press`].
//!
//! A running zone is known only through its controls
//! ([`net::control::Remote`]), so the pages work the same for a zone on
//! another computer.

use bots::lineup::{BringIn, Lineup, Teams};
use look::panel::{self, bad, button, grey, head, text, Pages, Question};
use look::text::TextColour;
use net::control::{Order, Remote, Wish};
use net::directory::State;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Instant;
use zones::beacon::{self, ArenaBots, BeaconFile, ENDING};
use zones::freeze_log::event;
use zones::hosted::{self, Hosted, Kept, Settings};
use zones::lan::orders;
use zones::rights::{Rule, Who};

mod far;
mod looking;
pub use far::Place;
use looking::Seen;
use zones::away::{Away, System};

/// Lines of the zone's log kept to look at.
const LOG: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    /// Which beacon?
    Start,
    Zone,
    Players,
    Bots,
    Log,
}

/// What is typed into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Path,
    Name,
    Description,
    News,
    Port,
    Most,
    Say,
    /// Why somebody is kicked.
    Reason,
    /// One more directory, and where players go.
    Directory,
    Address,
    /// One more pilot who may change the bots.
    Pilot,
    /// Where the zone's server is.
    Server,
}

/// A thing that can be pressed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Go(Page),
    /// A beacon file of the list, or a zone hosted before.
    File(usize),
    Before(usize),
    Type(Field),
    Start,
    Stop,
    Router,
    /// What the address for players is for.
    AddressHelp,
    RemoveDirectory(usize),
    /// May players without an account come in?
    Guests(bool),
    /// The pilot database that is there now is the right one.
    NewDatabase,
    /// Arena and player: an owner or no longer.
    Owner(u16, u16, bool),
    /// Arena and player: put him out; the same for one who left lately.
    Kick(u16, u16),
    KeepOut(u32),
    /// For so many minutes.
    Minutes(u32),
    NoKick,
    /// He may come in again.
    Lift(u32),
    /// Of the page Bots.
    Arena(usize),
    AddSet(usize),
    RemoveBot(usize),
    RemoveAll,
    Teams,
    BringIn,
    Keep(i8),
    Deploy,
    KeepBots,
    StartingBots,
    Who,
    Allow(usize),
    /// No longer a chosen pilot.
    Unchoose(usize),
    Most(i8),
    SaveIntoBeacon,
    /// A folder for a server; which kind of server.
    ServerVersion,
    For(System),
    /// Whose records count: those here (true) or the server's.
    Records(bool),
    /// Whose settings count: those here (true) or the server's.
    Settings(bool),
    /// The zone doesn't run on a server any more.
    Forget,
    Connect,
    Disconnect,
    NewerBeacon,
    Restart,
    GoHome,
    StopComing,
    /// Of a question.
    Yes,
    No,
}

/// A window in front of everything.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Note {
        title: String,
        text: String,
    },
    /// Yes starts the zone.
    Firewall,
    Stop,
    Quit,
    SaveIntoBeacon(PathBuf),
    /// Which kind of server?
    System,
    /// It ran here and there: whose records count?
    Records(System),
    /// Made before: whose settings count?
    Settings(System),
    Forget,
    /// It lives on a server: start it here?
    TwoPlaces,
    Restart,
    GoHome,
    SendBeacon(PathBuf),
}

impl Ask {
    fn note(title: &str, text: impl Into<String>) -> Ask {
        Ask::Note {
            title: title.into(),
            text: text.into(),
        }
    }

    pub fn title(&self) -> &str {
        match self {
            Ask::Note { title, .. } => title,
            Ask::Firewall => "Windows may ask you something now",
            Ask::Stop => "Shut down this zone?",
            Ask::Quit => "Quit Zone Host?",
            Ask::SaveIntoBeacon(_) => "Save into beacon file",
            Ask::System => "Create headless server version",
            Ask::TwoPlaces => "Run it on this computer?",
            Ask::Records(_) => "Whose records count?",
            Ask::Settings(_) => "Whose settings count?",
            Ask::Forget => "Not on a server any more?",
            Ask::Restart => "Start the zone again?",
            Ask::GoHome => "Bring this zone home?",
            Ask::SendBeacon(_) => "Load a newer beacon",
        }
    }

    pub fn answers(&self) -> &'static [(&'static str, Hit)] {
        match self {
            Ask::Note { .. } => &[("[OK]", Hit::No)],
            Ask::System => &[
                ("[Linux]", Hit::For(System::Linux)),
                ("[Windows]", Hit::For(System::Windows)),
                ("[Cancel]", Hit::No),
            ],
            Ask::Records(_) => &[
                ("[Those on this computer]", Hit::Records(true)),
                ("[Those on the server]", Hit::Records(false)),
                ("[Cancel]", Hit::No),
            ],
            Ask::Settings(_) => &[
                ("[Those on this computer]", Hit::Settings(true)),
                ("[Those on the server]", Hit::Settings(false)),
                ("[Cancel]", Hit::No),
            ],
            Ask::Firewall => &[("[OK]", Hit::Yes), ("[Cancel]", Hit::No)],
            _ => &[("[Yes]", Hit::Yes), ("[No]", Hit::No)],
        }
    }
}

struct Loaded {
    /// Where its file is; in the zone's own folder for one hosted before.
    path: PathBuf,
    beacon: BeaconFile,
    bytes: Vec<u8>,
    dir: PathBuf,
    settings: Settings,
    /// It lives on a server.
    away: Option<Away>,
}

/// A beacon file somewhere on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub path: PathBuf,
    /// The folder as it is shown.
    place: String,
}

/// Somebody the owner wants out, not for how long yet.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Kicking {
    /// Arena and number; or the number of one who left lately.
    who: Result<(u16, u16), u32>,
    name: String,
    reason: String,
}

type Line = panel::Line<Hit>;
type Piece = panel::Piece<Hit>;
type Input = panel::Input<Hit>;

pub struct App {
    data: PathBuf,
    /// Folders looked into for beacons, and what they are called.
    places: Vec<(PathBuf, String)>,
    pub found: Vec<Found>,
    pub before: Vec<(PathBuf, String)>,
    /// Which of those live on a server.
    on_servers: Vec<bool>,
    looked: Option<Instant>,
    pub page: Page,
    loaded: Option<Loaded>,
    zone: Option<Hosted>,
    remote: Option<Remote>,
    pub place: Place,
    there: Option<far::There>,
    homecoming: Option<zones::home::Homecoming>,
    /// A newer beacon for the zone on the server is chosen on the page Start.
    choosing: bool,
    /// The server's settings as they came last.
    told: Vec<u8>,
    /// The beacon sent there last, until it is known whether it runs.
    sent: Option<Vec<u8>>,
    /// When to try again to reach the zone's controls.
    again: Option<Instant>,
    /// Asked to be the starting bots of this arena; not yet known whether
    /// they are.
    keeping: Option<usize>,
    /// Which arena the page Bots shows.
    arena: usize,
    kicking: Option<Kicking>,
    pub typing: Option<(Field, look::widgets::TextField)>,
    pub ask: Option<Ask>,
    pub log: VecDeque<String>,
    /// The directories, as long as the zone doesn't run.
    lookout: looking::Lookout,
    /// A line under the page, and since when.
    note: Option<(String, Instant)>,
    pub done: bool,
}

impl App {
    pub fn new(data: PathBuf, places: Vec<(PathBuf, String)>) -> App {
        let mut a = App {
            data,
            places,
            found: Vec::new(),
            before: Vec::new(),
            on_servers: Vec::new(),
            looked: None,
            page: Page::Start,
            loaded: None,
            zone: None,
            remote: None,
            place: Place::default(),
            there: None,
            homecoming: None,
            choosing: false,
            told: Vec::new(),
            sent: None,
            again: None,
            keeping: None,
            arena: 0,
            kicking: None,
            typing: None,
            ask: None,
            log: VecDeque::new(),
            lookout: looking::Lookout::default(),
            note: None,
            done: false,
        };
        a.look();
        a
    }

    /// Beacon files, the newest first.
    fn look(&mut self) {
        let mut all = Vec::new();
        for (dir, place) in &self.places {
            for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let p = e.path();
                if p.extension()
                    .is_some_and(|x| x.eq_ignore_ascii_case(ENDING))
                    && p.is_file()
                {
                    let when = e.metadata().and_then(|m| m.modified()).ok();
                    all.push((
                        std::cmp::Reverse(when),
                        Found {
                            path: p,
                            place: place.clone(),
                        },
                    ));
                }
            }
        }
        all.sort_by(|a, b| (&a.0, &a.1.path).cmp(&(&b.0, &b.1.path)));
        self.found = all.into_iter().map(|a| a.1).collect();
        self.before = hosted::before(&self.data);
        let away = |b: &(PathBuf, String)| b.0.parent().and_then(Away::open).is_some();
        self.on_servers = self.before.iter().map(away).collect();
        self.looked = Some(Instant::now());
    }

    #[cfg(test)]
    pub fn running(&self) -> bool {
        self.zone.is_some()
    }

    pub fn inside(&self) -> usize {
        if self.there.is_some() {
            let all = self.remote.iter().flat_map(|r| &r.arenas);
            return all.map(|a| a.1.people.len()).sum();
        }
        self.zone.as_ref().map_or(0, |z| z.players())
    }

    fn tell(&mut self, t: impl Into<String>) {
        self.note = Some((t.into(), Instant::now()));
    }

    /// The line under the page.
    pub fn note(&self) -> Option<&str> {
        let n = self.note.as_ref()?;
        (n.1.elapsed().as_secs() < 8).then_some(&n.0)
    }

    pub fn load(&mut self, path: &Path) {
        if self.choosing || self.connected() && self.there.is_some() {
            return self.choose_beacon(path);
        }
        if self.there.is_some() || self.homecoming.is_some() {
            self.ask = Some(Ask::note(
                "Load beacon",
                "Disconnect from the server first.",
            ));
            return;
        }
        if self.zone.is_some() {
            self.ask = Some(Ask::note(
                "Load beacon",
                "A zone is running. Shut it down first, then load another beacon.",
            ));
            return;
        }
        let read = std::fs::read(path)
            .map_err(|e| format!("The file can't be read ({e})."))
            .and_then(|b| Ok((beacon::read(&b)?, b)));
        match read {
            Ok((b, bytes)) => {
                event(format_args!(
                    "loaded {} ({} arenas)",
                    b.name,
                    b.arenas.len()
                ));
                let (dir, settings) = hosted::open(&self.data, &b);
                self.told.clear();
                self.loaded = Some(Loaded {
                    away: Away::open(&dir),
                    path: path.to_owned(),
                    beacon: b,
                    bytes,
                    dir,
                    settings,
                });
                self.arena = 0;
                self.log.clear();
                self.typing = None;
                self.page = Page::Zone;
            }
            Err(e) => {
                event(format_args!("ERROR {} not loaded: {e}", path.display()));
                self.ask = Some(Ask::note("Load beacon", e));
            }
        }
    }

    /// One frame. (The zone runs on by itself however late this comes.)
    pub fn update(&mut self, i: Input) {
        if self.page == Page::Start && self.looked.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.look();
        }
        self.watch();
        self.watch_there();
        if self.page == Page::Zone && self.may_start() {
            let all = self.listing().0;
            self.lookout.tick(&all);
        } else {
            self.lookout = looking::Lookout::default();
        }
        if let Some(p) = i.dropped {
            self.load(&p);
        }
        if i.close {
            self.quit();
        }
        if self.ask.is_some() {
            // (Enter must not shut down a zone by accident.)
            let note = matches!(self.ask, Some(Ask::Note { .. }));
            match i.press {
                Some(
                    h @ (Hit::Yes | Hit::No | Hit::For(_) | Hit::Records(_) | Hit::Settings(_)),
                ) => self.press(h),
                _ if i.esc || i.enter && note => self.press(Hit::No),
                _ if i.enter && self.ask == Some(Ask::Firewall) => self.press(Hit::Yes),
                _ => {}
            }
            return;
        }
        if let Some((_, f)) = &mut self.typing {
            f.typed(&i.letters, i.back);
            if i.enter {
                self.typed();
            } else if i.esc {
                self.typing = None;
            }
        } else if i.esc && self.kicking.is_some() {
            self.kicking = None;
        } else if i.esc {
            match self.page {
                Page::Start if self.choosing => self.press(Hit::Go(Page::Zone)),
                Page::Start => {}
                Page::Zone if !self.on() && self.homecoming.is_none() => {
                    self.press(Hit::Go(Page::Start));
                }
                _ => self.press(Hit::Go(Page::Zone)),
            }
        }
        if let Some(h) = i.press {
            // Pressing something else takes what was typed.
            if self.typing.is_some() {
                self.typed();
            }
            if self.ask.is_none() {
                self.press(h);
            }
        }
    }

    fn quit(&mut self) {
        if self.homecoming.as_ref().is_some_and(|h| !h.may_stop()) {
            return self.tell("One moment: the zone is just arriving.");
        }
        // (A zone on a server runs on by itself.)
        if self.there.is_some() {
            self.disconnect();
        }
        if self.zone.is_some() {
            self.ask = Some(Ask::Quit);
        } else {
            self.done = true;
        }
    }

    /// How the running zone is.
    fn watch(&mut self) {
        let Some(z) = &self.zone else { return };
        z.write_log();
        if self.again.is_some_and(|t| Instant::now() >= t) {
            self.take_controls();
        }
        let lost = self.hear();
        let Some(z) = &self.zone else { return };
        if z.running() && !z.stopping() {
            if let Some(why) = lost {
                // It runs, only our line to it is gone: a new one soon.
                event(format_args!("ERROR lost the zone's controls: {why}"));
                self.no_controls();
            }
            return;
        }
        let by_itself = !z.stopping();
        self.put_down();
        if by_itself {
            event("ERROR the zone stopped by itself");
            self.ask = Some(Ask::note(
                "The zone stopped",
                "A part of the zone failed, so it was shut down. Its records are safe. You can \
                 start it again. Please keep the newest file in the \"logs\" folder: it says \
                 what happened.",
            ));
        }
    }

    /// Hear the zone's controls. `Some`: they are lost, and why.
    fn hear(&mut self) -> Option<String> {
        match &mut self.remote {
            Some(r) => {
                let lost = r.poll().err();
                self.log.extend(r.log.drain(..));
                let old = self.log.len().saturating_sub(LOG);
                self.log.drain(..old);
                let no = r.refused.pop();
                r.refused.clear();
                let kept = self.keeping.is_some_and(|i| {
                    let now = self.remote.as_ref().and_then(|r| r.arenas.get(i));
                    now.is_some_and(|a| a.1.as_started)
                });
                if let Some(no) = no {
                    self.sent = None;
                    self.keeping = None;
                    self.tell(no);
                } else if kept {
                    self.keeping = None;
                    self.tell("This arena starts with these bots from now on.");
                }
                lost
            }
            None => None,
        }
    }

    /// The zone is over: wait for its goodbyes, and remember what changed.
    fn put_down(&mut self) {
        if let Some(mut r) = self.remote.take() {
            r.leave();
        }
        if let Some(z) = self.zone.take() {
            z.stop();
            z.write_log();
            let s = z.settings();
            if let Some(l) = &mut self.loaded {
                l.settings = s;
            }
            event("the zone is shut down");
        }
    }

    fn no_controls(&mut self) {
        self.remote = None;
        self.keeping = None;
        self.again = Some(Instant::now() + std::time::Duration::from_secs(2));
    }

    fn take_controls(&mut self) {
        self.again = None;
        let Some(z) = &self.zone else { return };
        let to = std::net::SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, z.port()));
        let made = hosted::control_key(&self.data)
            .and_then(|k| Remote::connect(to, Some(z.fingerprint), k));
        match made {
            Ok(r) => self.remote = Some(r),
            Err(e) => {
                self.no_controls();
                event(format_args!("ERROR no controls: {e}"));
            }
        }
    }

    /// The zone's controls, if we are at them; else that is said.
    fn controls(&mut self) -> Option<&mut Remote> {
        if !self.connected() {
            self.tell("Not connected to the zone yet. Try again in a moment.");
        }
        self.remote.as_mut().filter(|r| r.ready())
    }

    fn connected(&self) -> bool {
        self.remote.as_ref().is_some_and(|r| r.ready())
    }

    /// The settings as they are kept now: another window of Zone Host may
    /// have run this zone meanwhile.
    fn refresh(&mut self) {
        if !self.on() {
            if let Some(l) = &mut self.loaded {
                l.settings = hosted::open(&self.data, &l.beacon).1;
            }
        }
    }

    /// Windows asks once for each program and folder.
    fn firewall_told(&self) -> bool {
        let at = std::fs::read_to_string(self.data.join("zone-host.txt")).unwrap_or_default();
        !cfg!(windows) || at.trim() == here()
    }

    fn start(&mut self) {
        self.refresh();
        let Some(l) = &self.loaded else { return };
        self.log.clear();
        let run = hosted::control_key(&self.data)
            .and_then(|k| hosted::start(&l.dir, &l.beacon, &l.bytes, &l.settings, k.id()));
        match run {
            Ok(z) => {
                if z.port() != l.settings.port {
                    let (is, was) = (z.port(), l.settings.port);
                    self.tell(format!("Port {was} is in use: this zone took {is}."));
                }
                self.zone = Some(z);
                self.also_here();
                self.take_controls();
            }
            Err(e) => {
                event(format_args!("ERROR the zone doesn't start: {e}"));
                self.ask = Some(Ask::note("The zone can't start", e));
            }
        }
    }

    /// What was typed counts.
    fn typed(&mut self) {
        let Some((field, f)) = self.typing.take() else {
            return;
        };
        let t = f.text.trim().to_owned();
        if field == Field::Path {
            if !t.is_empty() {
                // (As Windows' "Copy as path" gives it.)
                self.load(Path::new(t.trim_matches('"')));
            }
            return;
        }
        if matches!(field, Field::Directory | Field::Address) {
            if field == Field::Address {
                self.wish(Wish::Address(t));
            } else if !t.is_empty() {
                self.wish(Wish::Add(t));
            }
            return;
        }
        if field == Field::Pilot {
            match accounts::book::good_name(&t) {
                _ if t.is_empty() => {}
                Ok(()) => self.change_rule(|r| r.choose(&t, None)),
                Err(e) => self.tell(e),
            }
            return;
        }
        if field == Field::Reason {
            if let Some(k) = &mut self.kicking {
                k.reason = t;
            }
            return;
        }
        if field == Field::Say {
            if t.is_empty() {
                return;
            }
            if let Some(r) = self.controls() {
                r.order(&Order::Say(t));
                self.tell("Said to everybody in the zone.");
            }
            return;
        }
        if field == Field::Server {
            return self.server_address(&t);
        }
        self.refresh();
        let there = self.there.is_some();
        let Some(l) = &mut self.loaded else { return };
        let key = match field {
            Field::Name => "name",
            Field::Description => "description",
            Field::News => "news",
            Field::Port => "port",
            Field::Most => "players",
            _ => return,
        };
        let line = format!("{key} = {}", hosted::plain(&t, hosted::MOST_NEWS));
        match l.settings.clone().set(key, &t) {
            Err(no) => self.tell(no),
            Ok(()) if there => {
                if let Some(r) = self.controls() {
                    r.order(&Order::Settings(line));
                }
            }
            Ok(()) => {
                let _ = l.settings.set(key, &t);
                self.save();
            }
        }
    }

    /// The directories, and the address players use, as they are now.
    fn listing(&self) -> (Vec<String>, String) {
        let s = match (&self.zone, &self.loaded) {
            (Some(z), _) => z.settings(),
            (None, Some(l)) => l.settings.clone(),
            _ => return Default::default(),
        };
        (s.directories, s.address)
    }

    /// One change of that, at once and from now on.
    fn wish(&mut self, w: Wish) {
        use server::listing::{directory_address, players_address, MOST_DIRECTORIES};
        let checked = match &w {
            Wish::Add(d) => directory_address(d).map(Wish::Add),
            Wish::Address(a) => players_address(a).map(Wish::Address),
            Wish::Remove(_) | Wish::Guests(_) | Wish::NewDatabase => Ok(w),
        };
        let w = match checked {
            Ok(w) => w,
            Err(e) => return self.tell(e),
        };
        let full = self.listing().0.len() >= MOST_DIRECTORIES;
        if full && matches!(w, Wish::Add(_)) {
            return self.tell(format!(
                "A zone is in {MOST_DIRECTORIES} directories at most."
            ));
        }
        if self.on() {
            if let Some(r) = self.controls() {
                r.order(&Order::Listing(w));
            }
            return;
        }
        self.refresh();
        if let Some(l) = &mut self.loaded {
            let s = &mut l.settings;
            match w {
                Wish::Add(d) if s.directories.contains(&d) => {}
                Wish::Add(d) => s.directories.push(d),
                Wish::Remove(d) => s.directories.retain(|x| *x != d),
                Wish::Address(a) => s.address = a,
                Wish::Guests(may) => s.guests = may,
                // (Asked only of a zone that runs.)
                Wish::NewDatabase => {}
            }
        }
        self.save();
    }

    fn save(&mut self) {
        let Some(l) = &self.loaded else { return };
        if let Err(e) = hosted::save(&l.dir, &l.settings) {
            event(format_args!("ERROR {e}"));
            self.tell(format!("Not changed: {e}"));
            self.refresh();
        }
    }

    // ---- the bots of one arena ----

    pub fn arenas(&self) -> Vec<String> {
        let l = self.loaded.as_ref();
        l.map_or(Vec::new(), |l| {
            l.beacon.arenas.iter().map(|a| a.arena.clone()).collect()
        })
    }

    /// The line-up of the arena shown: as it is now, or as it will start.
    pub fn lineup(&self) -> Lineup {
        if self.on() {
            let now = self.remote.as_ref().and_then(|r| r.arenas.get(self.arena));
            return now
                .and_then(|a| orders::lineup(&a.1.bots, Some))
                .unwrap_or_default();
        }
        let Some(l) = &self.loaded else {
            return Lineup::default();
        };
        match l.settings.arena(&l.beacon, self.arena).0 {
            Some(t) => zones::bot_files::parse_zone(&t).0,
            None => Lineup::default(),
        }
    }

    pub fn rule(&self) -> Rule {
        if self.on() {
            let now = self.remote.as_ref().and_then(|r| r.arenas.get(self.arena));
            return now.map_or(Rule::default(), |a| Rule::parse(&a.1.rule));
        }
        let l = self.loaded.as_ref();
        l.map_or(Rule::default(), |l| {
            l.settings.arena(&l.beacon, self.arena).1
        })
    }

    fn sets(&self) -> Vec<bots::set::BotSet> {
        (self.loaded.as_ref()).map_or(Vec::new(), |l| l.beacon.all_sets())
    }

    fn kept(&mut self) -> Option<&mut Kept> {
        let l = self.loaded.as_mut()?;
        let arena = l.beacon.arenas.get(self.arena)?.arena.clone();
        let i = l.settings.kept.iter().position(|k| k.arena == arena);
        let i = i.unwrap_or_else(|| {
            l.settings.kept.push(Kept {
                arena,
                ..Default::default()
            });
            l.settings.kept.len() - 1
        });
        l.settings.kept.get_mut(i)
    }

    fn change_bots(&mut self, f: impl FnOnce(&mut Lineup)) {
        if self.on() && self.controls().is_none() {
            return;
        }
        self.refresh();
        let mut l = self.lineup();
        f(&mut l);
        if l.bots.len() > orders::MOST_BOTS {
            return self.tell(format!("At most {} bots in an arena.", orders::MOST_BOTS));
        }
        if self.on() {
            let arena = self.arena as u16;
            if let Some(r) = self.controls() {
                r.order_bots(arena, orders::message(&l, Some));
            }
            return;
        }
        let who = bots::admin::Permissions::launcher("You");
        if let Some(k) = self.kept() {
            k.start = Some(zones::bot_files::zone_text(&l, &who));
        }
        self.save();
    }

    fn change_rule(&mut self, f: impl FnOnce(&mut Rule)) {
        if self.on() && self.controls().is_none() {
            return;
        }
        self.refresh();
        let mut r = self.rule();
        f(&mut r);
        if self.on() {
            let arena = self.arena as u16;
            if let Some(c) = self.controls() {
                let rule = r.text();
                // (Shown at once; the zone tells it again.)
                c.arenas[arena as usize].1.rule.clone_from(&rule);
                c.order(&Order::Rule { arena, rule });
            }
            return;
        }
        if let Some(k) = self.kept() {
            k.rule = Some(r);
        }
        self.save();
    }

    /// The beacon with the bots and rules this zone starts with.
    fn with_bots(&self) -> Option<BeaconFile> {
        let l = self.loaded.as_ref()?;
        let s = self
            .zone
            .as_ref()
            .map_or(l.settings.clone(), |z| z.settings());
        let mut b = l.beacon.clone();
        b.arenas = (0..b.arenas.len())
            .map(|i| {
                let (start, mut rule) = s.arena(&l.beacon, i);
                // (Pilots belong to this zone's database, not to the beacon.)
                rule.pilots.clear();
                ArenaBots {
                    arena: l.beacon.arenas[i].arena.clone(),
                    start,
                    rule,
                }
            })
            .collect();
        Some(b)
    }

    /// Where "Save into beacon file" writes: the file that was loaded; for
    /// a zone hosted before, the game's folder of beacons.
    fn beacon_path(&self) -> Option<PathBuf> {
        let l = self.loaded.as_ref()?;
        if !l.path.starts_with(self.data.join(hosted::FOLDER)) {
            return Some(l.path.clone());
        }
        let (dir, _) = self.places.first()?;
        Some(dir.join(beacon::file_name(&l.beacon.name)))
    }

    fn save_into(&mut self, path: &Path) {
        let Some(b) = self.with_bots() else { return };
        match hosted::write_whole(path, &beacon::write(&b)) {
            Ok(()) => {
                event(format_args!("bots saved into {}", path.display()));
                self.tell(format!("Saved into {}.", path.display()));
            }
            Err(e) => self.ask = Some(Ask::note("Save into beacon file", e)),
        }
    }

    // ---- pressing ----

    fn field(&self, f: Field) -> look::widgets::TextField {
        use look::widgets::TextField as T;
        let s = self.loaded.as_ref().map(|l| &l.settings);
        match (f, s) {
            (Field::Name, Some(s)) => T::new(&s.name, hosted::MOST_NAME),
            (Field::Description, Some(s)) => T::new(&s.description, hosted::MOST_DESCRIPTION),
            (Field::News, Some(s)) => T::new(&s.news, hosted::MOST_NEWS),
            (Field::Port, Some(s)) => T::new(&s.port.to_string(), 5),
            (Field::Most, Some(s)) => T::new(&s.most.to_string(), 3),
            (Field::Say, _) => T::new("", 200),
            (Field::Reason, _) => {
                let r = self.kicking.as_ref().map_or("", |k| &k.reason);
                T::new(r, net::control::MAX_REASON)
            }
            (Field::Pilot, _) => T::new("", 24),
            (Field::Server, _) => {
                let a = self.loaded.as_ref().and_then(|l| l.away.as_ref());
                T::new(a.map_or("", |a| &a.address), net::directory::MAX_ADDRESS)
            }
            (Field::Directory, _) => T::new("", net::directory::MAX_ADDRESS),
            (Field::Address, _) => T::new(&self.listing().1, net::directory::MAX_ADDRESS),
            _ => T::new("", 400),
        }
    }

    pub fn press(&mut self, h: Hit) {
        match h {
            Hit::Go(p) => {
                self.kicking = None;
                self.page = p;
                self.looked = None;
                if p != Page::Start {
                    self.choosing = false;
                }
                if p == Page::Start && !self.on() {
                    self.loaded = None;
                }
            }
            Hit::File(i) => {
                if let Some(f) = self.found.get(i).cloned() {
                    self.load(&f.path);
                }
            }
            Hit::Before(i) => {
                if let Some((p, _)) = self.before.get(i).cloned() {
                    self.load(&p);
                }
            }
            Hit::Type(f) => self.typing = Some((f, self.field(f))),
            Hit::Start if self.is_away() => self.ask = Some(Ask::TwoPlaces),
            Hit::Start if self.firewall_told() => self.start(),
            Hit::Start => self.ask = Some(Ask::Firewall),
            Hit::Stop => self.ask = Some(Ask::Stop),
            Hit::Router => {
                let port = self.port();
                self.ask = Some(Ask::note(
                    "Letting friends in from outside your home",
                    format!(
                        "Your router keeps strangers out, so it must be told to let port {port} \
                         through to this computer:\n\n1. Open your router's page. Its address is \
                         usually on a sticker on the router, often 192.168.1.1 or 192.168.0.1.\n2. \
                         Look for \"Port forwarding\" (also \"Virtual server\" or \"NAT\").\n3. Add \
                         a rule: port {port}, kind UDP, to this computer's address {}.\n4. Tell \
                         your friends your internet address (search the web for \"what is my \
                         IP\") and :{port} behind it.\n\nFriends in your own home need none of \
                         this. Whoever has your internet address can tell roughly where you live, \
                         so give it only to people you trust.",
                        own_address()
                    ),
                ));
            }
            Hit::AddressHelp => {
                let port = self.port();
                self.ask = Some(Ask::note(
                    "Address players use",
                    format!(
                        "Leave this empty, and a directory lists the address your zone comes from. \
                         At home that is your home's internet address, and everybody who sees the \
                         list can look it up.\n\nIf you use a relay (such as playit.gg), a domain \
                         name of your own, or a rented computer that passes everything on, type \
                         that address here, for example play.example.com:{port}. Then players only \
                         see that one. It must pass UDP on to port {port} of this computer.\n\nIf it \
                         stops working your zone isn't listed; your real address is never shown \
                         instead. Whoever runs the directory can still see where your zone comes \
                         from."
                    ),
                ));
            }
            Hit::RemoveDirectory(i) => {
                if let Some(d) = self.listing().0.get(i).cloned() {
                    self.wish(Wish::Remove(d));
                }
            }
            Hit::Guests(may) => self.wish(Wish::Guests(may)),
            Hit::NewDatabase => self.wish(Wish::NewDatabase),
            Hit::Owner(arena, player, is) => {
                if let Some(r) = self.controls() {
                    let there = r.arenas.get(arena as usize).map(|a| &a.1.people);
                    let name = there.and_then(|p| p.iter().find(|p| p.id == player));
                    let name = name.map_or(String::new(), |p| p.name.clone());
                    r.order(&Order::Owner {
                        arena,
                        player,
                        name,
                        is,
                    });
                }
            }
            Hit::Kick(arena, player) => {
                let r = self.remote.as_ref();
                let a = r.and_then(|r| r.arenas.get(arena as usize));
                let p = a.and_then(|a| a.1.people.iter().find(|p| p.id == player));
                if let Some(p) = p {
                    self.kicking = Some(Kicking {
                        who: Ok((arena, player)),
                        name: p.name.clone(),
                        reason: String::new(),
                    });
                }
            }
            Hit::KeepOut(n) => {
                let mut gone = self.remote.iter().flat_map(|r| &r.gone);
                if let Some(g) = gone.find(|g| g.number == n) {
                    self.kicking = Some(Kicking {
                        who: Err(n),
                        name: g.name.clone(),
                        reason: String::new(),
                    });
                }
            }
            Hit::NoKick => self.kicking = None,
            Hit::Minutes(minutes) => {
                if let (Some(k), Some(r)) = (self.kicking.take(), self.controls()) {
                    let (name, reason) = (k.name, k.reason);
                    r.order(&match k.who {
                        Ok((arena, player)) => Order::Kick {
                            arena,
                            player,
                            name,
                            minutes,
                            reason,
                        },
                        Err(number) => Order::Ban {
                            number,
                            minutes,
                            reason,
                        },
                    });
                }
            }
            Hit::Lift(n) => {
                if let Some(r) = self.controls() {
                    r.order(&Order::Lift(n));
                }
            }
            Hit::Arena(i) => self.arena = i.min(self.arenas().len().saturating_sub(1)),
            Hit::AddSet(i) => {
                if let Some(s) = self.sets().get(i) {
                    self.change_bots(|l| {
                        if l.bots.is_empty() {
                            l.deploy_all = true;
                        }
                        l.add_set(s);
                    });
                }
            }
            Hit::RemoveBot(i) => self.change_bots(|l| {
                if i < l.bots.len() {
                    l.bots.remove(i);
                }
            }),
            Hit::RemoveAll => self.change_bots(|l| l.bots.clear()),
            Hit::Teams => self.change_bots(|l| {
                const ALL: [Teams; 4] = [Teams::Even, Teams::One, Teams::Own, Teams::AsSet];
                let i = ALL
                    .iter()
                    .position(|t| *t == l.dispersal.teams)
                    .unwrap_or(0);
                l.dispersal.teams = ALL[(i + 1) % ALL.len()];
            }),
            Hit::BringIn => self.change_bots(|l| {
                l.dispersal.bring_in = match l.dispersal.bring_in {
                    BringIn::AllAtOnce => BringIn::Every(1),
                    BringIn::Every(n) if n < 5 => BringIn::Every(n + 1),
                    BringIn::Every(_) => BringIn::AllAtOnce,
                };
            }),
            Hit::Keep(by) => self.change_bots(|l| {
                let n = i32::from(l.dispersal.keep.unwrap_or(0)) + i32::from(by);
                l.dispersal.keep = Some(n.clamp(0, 32) as u8).filter(|n| *n > 0);
            }),
            Hit::Deploy => self.change_bots(|l| l.deploy_all = !l.deploy_all),
            Hit::KeepBots => {
                let arena = self.arena as u16;
                if let Some(r) = self.controls() {
                    r.order(&Order::KeepBots { arena });
                    // (Said once the zone has kept them.)
                    self.keeping = Some(self.arena);
                }
            }
            Hit::StartingBots => {
                let arena = self.arena as u16;
                if self.on() {
                    if let Some(r) = self.controls() {
                        r.order(&Order::StartingBots { arena });
                    }
                } else {
                    // Not running: back to what the beacon has.
                    self.refresh();
                    if let Some(k) = self.kept() {
                        k.start = None;
                    }
                    self.save();
                }
            }
            Hit::Who => {
                // "Everyone" with no set to choose from would allow nothing.
                let all: Vec<String> = self.sets().into_iter().map(|s| s.name).collect();
                self.change_rule(|r| match r.who {
                    Who::Staff => {
                        r.who = Who::Pilots;
                        if r.sets.is_empty() {
                            r.sets = all;
                        }
                    }
                    Who::Pilots => r.who = Who::Everyone,
                    Who::Everyone => r.who = Who::Staff,
                });
            }
            Hit::Unchoose(i) => self.change_rule(|r| {
                if i < r.pilots.len() {
                    r.pilots.remove(i);
                }
            }),
            Hit::Allow(i) => {
                if let Some(s) = self.sets().get(i) {
                    self.change_rule(|r| {
                        if r.allows(&s.name) {
                            r.sets.retain(|n| !n.eq_ignore_ascii_case(&s.name));
                        } else {
                            r.sets.push(s.name.clone());
                        }
                    });
                }
            }
            Hit::Most(by) => self.change_rule(|r| {
                let n = i32::from(r.most) + i32::from(by);
                r.most = n.clamp(1, i32::from(zones::rights::MOST_EVER)) as u16;
            }),
            Hit::SaveIntoBeacon => {
                if let Some(p) = self.beacon_path() {
                    self.ask = Some(Ask::SaveIntoBeacon(p));
                }
            }
            Hit::ServerVersion => self.ask = Some(Ask::System),
            Hit::For(sys) => {
                let away = self.loaded.as_ref().and_then(|l| l.away.as_ref());
                match away.map(|a| a.here) {
                    Some(true) => self.ask = Some(Ask::Records(sys)),
                    Some(false) => self.ask = Some(Ask::Settings(sys)),
                    None => {
                        self.ask = None;
                        self.make_server(sys, false, false);
                    }
                }
            }
            Hit::Records(here) => {
                if let Some(Ask::Records(sys)) = self.ask.take() {
                    if here {
                        // (With everything that is here.)
                        self.make_server(sys, true, true);
                    } else {
                        self.ask = Some(Ask::Settings(sys));
                    }
                }
            }
            Hit::Settings(here) => {
                if let Some(Ask::Settings(sys)) = self.ask.take() {
                    self.make_server(sys, false, here);
                }
            }
            Hit::Forget => self.ask = Some(Ask::Forget),
            Hit::Connect => self.connect(),
            Hit::Disconnect => self.disconnect(),
            Hit::NewerBeacon => {
                self.choosing = true;
                self.page = Page::Start;
                self.looked = None;
            }
            Hit::Restart => self.ask = Some(Ask::Restart),
            Hit::GoHome => self.ask = Some(Ask::GoHome),
            Hit::StopComing => self.stop_coming(),
            Hit::Yes => match self.ask.take() {
                Some(Ask::TwoPlaces) if self.firewall_told() => self.start(),
                Some(Ask::TwoPlaces) => self.ask = Some(Ask::Firewall),
                Some(Ask::Forget) => self.forget_server(),
                Some(Ask::Records(_) | Ask::Settings(_)) => {}
                Some(Ask::Restart) => {
                    if let Some(r) = self.controls() {
                        r.order(&Order::Restart);
                    }
                }
                Some(Ask::GoHome) => self.go_home(),
                Some(Ask::SendBeacon(p)) => self.send_beacon(&p),
                Some(Ask::System) => {}
                Some(Ask::Stop) if self.there.is_some() => {
                    if let Some(r) = self.controls() {
                        r.order(&Order::ShutDown);
                    }
                }
                Some(Ask::Firewall) => {
                    let at = self.data.join("zone-host.txt");
                    let _ = hosted::write_whole(&at, here().as_bytes());
                    self.start();
                }
                Some(Ask::Stop) => self.put_down(),
                Some(Ask::Quit) => {
                    self.put_down();
                    self.done = true;
                }
                Some(Ask::SaveIntoBeacon(p)) => self.save_into(&p),
                Some(Ask::Note { .. }) | None => {}
            },
            Hit::No => self.ask = None,
        }
    }

    pub fn port(&self) -> u16 {
        let l = self.loaded.as_ref();
        (self.zone.as_ref().map(|z| z.port()))
            .or(l.map(|l| l.settings.port))
            .unwrap_or(7650)
    }

    // ---- what is shown ----

    pub fn question(&self) -> Option<(String, String)> {
        let a = self.ask.as_ref()?;
        let t = match a {
            Ask::Note { text, .. } => text.clone(),
            Ask::Firewall => "Windows asks once whether this program may use your network. Press \
                              \"Allow access\" (or \"Allow\"), or nobody can join your zone. If \
                              it shows boxes for Private and Public networks, tick both."
                .into(),
            Ask::System => {
                let on = if self.zone.is_some() {
                    format!(
                        "\n\nThe zone runs on this computer now ({} inside). It is shut down for \
                         that: a zone runs in one place at a time, or its records would split.",
                        people(self.inside())
                    )
                } else {
                    String::new()
                };
                format!(
                    "This makes a folder with everything a server needs to run this zone without a \
                     window: the beacon, your settings, the records so far, and a page with plain \
                     steps. You copy it to the server, and control the zone from here.\n\nWhich \
                     system does the server have? Rented ones mostly have Linux. For another PC of \
                     yours, take Windows.{on}"
                )
            }
            Ask::Records(_) => "This zone ran on this computer after it went to the server, so both have \
                                records of their own, and they can't be put together.\n\nWhich ones \
                                is it to go on with? If the server still has the others, they are put \
                                aside there (in \"data/old\"), not deleted."
                .into(),
            Ask::Settings(_) => "If the server already has this zone: which settings is it to go on with? \
                                 That is name, description, number of players, directories, starting \
                                 bots and who may change them.\n\nTake those on this computer if you \
                                 changed something here. Take those on the server if you changed \
                                 something there, in the game or over [Connect to my server].\n\nThe \
                                 players' records on the server stay either way."
                .into(),
            Ask::Forget => "Say yes only if the zone doesn't run on the server any more: its folder \
                            there is stopped or deleted. Then this computer is its only home again, \
                            with the records that are here.\n\nIs that so?"
                .into(),
            Ask::TwoPlaces => "This zone lives on your server. If it runs there and here, its records \
                               split, and both parts can't be put together again.\n\nTo move it here \
                               with its records, connect to the server and press [Bring this zone \
                               home...] instead.\n\nRun it here anyway, with the records as they \
                               were when it went to the server?"
                .into(),
            Ask::Restart => format!(
                "Everybody has to come in again ({} inside). It takes a few seconds.",
                people(self.inside())
            ),
            Ask::GoHome => format!(
                "The zone on the server is shut down ({} inside), and everything it has comes to \
                 this computer. The server doesn't run it any more after that. If something goes \
                 wrong on the way, it stays where it is.",
                people(self.inside())
            ),
            Ask::SendBeacon(p) => format!(
                "The zone on the server starts again with this beacon. Everybody has to come in \
                 again ({} inside). Records and settings stay.\n\n{}",
                people(self.inside()),
                p.display()
            ),
            Ask::Stop if self.there.is_some() => format!(
                "Do you really want to shut down the zone on the server? {} inside.\n\nFrom here you \
                 can't start it again: it stays off until the server computer restarts or you run \
                 its start file there. To only start it anew, use [Start it again].",
                people(self.inside())
            ),
            Ask::Stop => format!(
                "Do you really want to shut down this zone? {} inside.",
                people(self.inside())
            ),
            Ask::Quit => format!(
                "This also shuts down your zone ({} inside). Quit?",
                people(self.inside())
            ),
            Ask::SaveIntoBeacon(p) => format!(
                "The bots each arena starts with, and who may change them, go into this file for \
                 whoever gets it:\n\n{}\n\nA file of that name is replaced. Go on?",
                p.display()
            ),
        };
        Some((a.title().to_owned(), t))
    }

    /// The pages to choose from.
    pub fn pages(&self) -> Vec<(&'static str, Page)> {
        if self.loaded.is_none() {
            return vec![("Load beacon", Page::Start)];
        }
        // (Nothing of it can be changed from here now.)
        if self.homecoming.is_some() {
            return vec![("Zone", Page::Zone)];
        }
        let mut all = vec![("Zone", Page::Zone), ("Bots", Page::Bots)];
        if self.on() {
            all.extend([("Players", Page::Players), ("Log", Page::Log)]);
        }
        all
    }

    pub fn lines(&self) -> Vec<Line> {
        let busy = matches!(self.page, Page::Players | Page::Bots);
        if let Some(l) = self.far_lines() {
            return l;
        }
        if busy && self.on() && !self.connected() {
            return vec![Line::from(text("Connecting to the zone..."))];
        }
        match self.page {
            Page::Start => self.start_page(),
            Page::Zone => self.zone_page(),
            Page::Players if self.on() => self.players_page(),
            Page::Bots => self.bots_page(),
            Page::Log | Page::Players => (self.log.iter())
                .map(|l| Line::from(grey(l.clone())))
                .collect(),
        }
    }

    /// Being typed, or as it is.
    fn value(&self, f: Field, now: String) -> Piece {
        match &self.typing {
            Some((t, field)) if *t == f => Piece {
                text: field.text.clone(),
                hit: Some(Hit::Type(f)),
                colour: TextColour::White,
                bar: None,
            },
            _ => text(now),
        }
    }

    fn start_page(&self) -> Vec<Line> {
        let mut out = vec![
            Line::from(text(
                "A zone starts with a public beacon file. The game makes one: hangar,",
            )),
            Line::from(text("Deployment, \"Export beacon\".")),
            Line::default(),
            head("Beacon files on this computer"),
        ];
        if self.choosing {
            out = vec![
                Line::from(text("Which one is to run on the server from now on?")),
                Line::from(button("[Cancel]", Hit::Go(Page::Zone))),
                Line::default(),
                head("Beacon files on this computer"),
            ];
        }
        for (i, f) in self.found.iter().enumerate() {
            let name = f.path.file_stem().unwrap_or_default().to_string_lossy();
            let line = Line::from(button(name.into_owned(), Hit::File(i)));
            out.push(line.end(grey(f.place.clone())));
        }
        if self.found.is_empty() {
            out.push(Line::from(grey("  None found yet.")));
        }
        out.push(Line::default());
        let typing = matches!(self.typing, Some((Field::Path, _)));
        let line = Line::from(text("Another place: "));
        out.push(if typing {
            line.and(self.value(Field::Path, String::new()))
        } else {
            line.and(button("[Type its path...]", Hit::Type(Field::Path)))
                .and(grey(" or drop the file on this window"))
        });
        let kinds = [
            (true, "Zones on your server: choose one to connect to it"),
            (false, "Zones you hosted before"),
        ];
        for (there, title) in kinds {
            let mut all = (self.before.iter().zip(&self.on_servers).enumerate())
                .filter(|(_, (_, on))| **on == there)
                .peekable();
            if self.choosing || all.peek().is_none() {
                continue;
            }
            out.extend([Line::default(), head(title)]);
            for (i, ((_, name), _)) in all {
                out.push(Line::from(button(name.clone(), Hit::Before(i))));
            }
        }
        out
    }

    /// Who has an account, and who may do without.
    fn pilot_lines(&self, out: &mut Vec<Line>) {
        let guests = match (&self.zone, &self.loaded) {
            (Some(z), _) => z.settings().guests,
            (None, Some(l)) => l.settings.guests,
            _ => return,
        };
        let now = self.remote.as_ref().map(|r| &r.pilots);
        if let Some(p) = now.filter(|p| p.knows || !p.state.is_empty()) {
            let line = Line::from(grey("  Pilots with an account: "));
            let count = format!("{} known", p.pilots);
            out.push(match (&p.state[..], p.knows) {
                ("in use", _) => line.and(text(count)),
                (_, true) => line.and(text(count)),
                ("This directory has no PFRS.", _) => {
                    line.and(grey("your first directory keeps none"))
                }
                _ => line.and(bad("not reached yet")),
            });
            if p.knows && p.state != "in use" {
                out.push(Line::from(bad(format!("    {}", p.state))));
                if p.other {
                    let b = button("[Take the new one]", Hit::NewDatabase);
                    out.push(Line::from(grey("    Only if you know why: ")).end(b));
                }
            }
        }
        let (word, other) = if guests {
            ("may come in, with ^ before the name", false)
        } else {
            ("can't come in, but while the PFRS is away", true)
        };
        out.push(
            Line::from(grey("  Players without an account: "))
                .and(text(word))
                .end(button("[Change]", Hit::Guests(other))),
        );
    }

    fn zone_page(&self) -> Vec<Line> {
        let Some(l) = &self.loaded else {
            return Vec::new();
        };
        let (s, on) = (&l.settings, self.on());
        let row = |label: &str, f: Field, now: String, after: &str| {
            let empty = now.is_empty();
            let shown = if empty { "(none)".to_owned() } else { now };
            let line = Line::from(grey(format!("{label:<14}"))).and(self.value(f, shown));
            let line = line.and(grey(format!("  {after}")));
            // (Firewalls on the server know the old port.)
            if on && (self.there.is_none() || f == Field::Port) {
                line
            } else {
                line.end(button("[Change]", Hit::Type(f)))
            }
        };
        // (Running, it may have had to take another one.)
        let port = if on { self.port() } else { s.port };
        let file = l.path.file_name().unwrap_or_default().to_string_lossy();
        let made = format!(
            "{} (made with version {})",
            l.beacon.name, l.beacon.made_with
        );
        let beacon = Line::from(grey(format!("{:<14}", "Beacon:"))).and(text(made));
        // (All of it shows while it is changed.)
        let mut news: String = s.news.chars().take(40).collect();
        if news.len() < s.news.len() {
            news += "...";
        }
        let mut out = Vec::new();
        if let Some(a) = l.away.as_ref().filter(|_| !on) {
            self.away_lines(a, &mut out);
        }
        out.extend([
            if on {
                beacon
            } else {
                beacon.end(button("[Load another...]", Hit::Go(Page::Start)))
            },
            Line::from(grey(format!("{:<14}{file}", ""))),
            Line::from(grey(format!("{:<14}", "Arenas:"))).and(text(self.arenas().join(", "))),
            Line::default(),
            row("Zone name:", Field::Name, s.name.clone(), ""),
            row(
                "Description:",
                Field::Description,
                s.description.clone(),
                "",
            ),
            row("News:", Field::News, news, "(for ?getnews)"),
            row("Most players:", Field::Most, s.most.to_string(), ""),
            row("Port:", Field::Port, port.to_string(), "(usually 7650)"),
        ]);
        // (Made and unmade while it runs.)
        let owners = self.zone.as_ref().map(|z| z.settings().owners.len());
        if self.there.is_some() {
            out.push(Line::from(grey(
                "              Changes count from its next start. The port is changed at home, before the folder \
                 is made.",
            )));
        }
        let owners = match owners.unwrap_or(s.owners.len()) {
            0 if self.is_away() => "nobody here; those made on the server stay".to_owned(),
            0 => "nobody yet: join your zone, then Players, [Make owner]".to_owned(),
            n => people(n),
        };
        out.push(Line::from(grey(format!("{:<14}", "Game owners:"))).and(text(owners)));
        out.push(Line::default());
        self.directory_lines(&mut out);
        self.pilot_lines(&mut out);
        out.push(Line::default());
        if self.is_away() {
            return out;
        }
        if !on {
            out.push(Line::from(button(
                "[Start hosting on this computer]",
                Hit::Start,
            )));
            out.push(Line::from(button(
                "[Create headless server version...]",
                Hit::ServerVersion,
            )));
            return out;
        }
        if let Some(t) = &self.there {
            self.there_lines(t, &mut out);
            self.busy_line(&mut out);
            return out;
        }
        out.push(Line::from(button("[Shut down this zone]", Hit::Stop)));
        out.push(Line::from(button(
            "[Create headless server version...]",
            Hit::ServerVersion,
        )));
        out.push(Line::default());
        let n = self.inside();
        out.push(Line::from(grey(format!("{:<14}", "Status:"))).and(Piece {
            colour: TextColour::Yellow,
            ..text(format!(
                "ONLINE   {n} player{}",
                if n == 1 { "" } else { "s" }
            ))
        }));
        let port = self.port();
        out.extend([
            Line::default(),
            head("Without a directory (in the game: Zones, \"Add Zone...\" beside Online Zones, \"Enter a zone's address...\")"),
            Line::from(grey(format!("{:<26}", "On this computer:")))
                .and(text(format!("127.0.0.1:{port}"))),
            Line::from(grey(format!("{:<26}", "In your home:")))
                .and(text(format!("{}:{port}", own_address()))),
            Line::from(grey(format!("{:<26}", "From anywhere else:")))
                .and(text(format!("your internet address:{port}")))
                .end(button("[How?]", Hit::Router)),
        ]);
        self.busy_line(&mut out);
        out
    }

    /// How much of its time the zone needs.
    fn busy_line(&self, out: &mut Vec<Line>) {
        let slow = (self.remote.iter().flat_map(|r| &r.arenas))
            .map(|a| a.1.tick_us)
            .max();
        if let Some(us) = slow.filter(|us| *us > 0) {
            let part = us as f32 / 100.0;
            out.push(Line::default());
            out.push(
                Line::from(grey(format!("{:<26}", "The busiest arena uses:")))
                    .and(text(format!("{part:.1} % of the time it has"))),
            );
        }
    }

    /// [Start hosting on this computer] is there.
    fn may_start(&self) -> bool {
        self.loaded.is_some() && !self.on() && !self.is_away()
    }

    fn directory_lines(&self, out: &mut Vec<Line>) {
        let (all, address) = self.listing();
        let told = self.remote.as_ref().map(|r| &r.listing);
        out.push(head("Directories (lists of zones that players see)"));
        // Other directories of the network, found through ours: nobody typed them, and the
        // zone is in their lists already. One is shown when it takes the place of ours.
        let found = told.into_iter().flatten().filter(|s| !all.contains(&s.0));
        let (up, rest): (Vec<_>, Vec<_>) = found.partition(|s| s.1.is_listed());
        let mut up = up.into_iter();
        let comes = |s: &State| matches!(s, State::Connecting | State::Checking);
        let comes = rest.iter().any(|s| comes(&s.1));
        let typed_up = (told.into_iter().flatten()).any(|s| all.contains(&s.0) && s.1.is_listed());
        for (i, d) in all.iter().enumerate() {
            let state = told.and_then(|l| l.iter().find(|s| s.0 == *d));
            let (mut more, mut then) = (None, None);
            let piece = match state.map(|s| &s.1) {
                None if self.may_start() => match self.lookout.of(d) {
                    Seen::Looking => grey("looking for it..."),
                    Seen::Online => {
                        more = Some(grey(
                            "    Click [Start hosting on this computer] for your zone to be listed \
                             there.",
                        ));
                        panel::bright("directory online")
                    }
                    Seen::Silent => {
                        more = Some(grey(
                            "    It doesn't run, or a router or firewall in front of it is in the way. \
                             Looking again...",
                        ));
                        panel::bad("no answer")
                    }
                    Seen::No(why) => {
                        more = Some(panel::bad(format!("    {why}")));
                        panel::bad("can't be used")
                    }
                },
                None if !self.on() => grey("your zone is listed there while it runs"),
                None | Some(State::Connecting) => grey("connecting..."),
                Some(State::Checking) => grey("checking your address..."),
                Some(State::Listed) => panel::bright("LISTED"),
                Some(State::AtHome) => {
                    more = Some(grey(
                        "    This directory is in your own home, so it can't tell whether players \
                         outside reach you: see [How?] below.",
                    ));
                    panel::bright("LISTED")
                }
                Some(State::No(why)) if why.starts_with("No answer") => {
                    if let Some((now, _)) = up.next() {
                        out.push(
                            Line::from(text(format!("  {now:<40} ")))
                                .and(panel::bright("LISTED"))
                                .end(button("[Remove]", Hit::RemoveDirectory(i))),
                        );
                        out.push(Line::from(grey(format!(
                            "    in place of {d}, which is away"
                        ))));
                        continue;
                    }
                    // (Another one he typed has it: nothing is missing.)
                    if typed_up {
                        out.push(
                            Line::from(text(format!("  {d:<40} ")))
                                .and(grey("away"))
                                .end(button("[Remove]", Hit::RemoveDirectory(i))),
                        );
                        out.push(Line::from(grey(
                            "    It doesn't answer now. Players find your zone in the other list here.",
                        )));
                        continue;
                    }
                    then = Some(match comes {
                        true => text("      cluster still healthy, re-directing to next in line..."),
                        false => grey(
                            "      It knows no other directory that can be reached from outside. With one, \
                             your zone goes there by itself.",
                        ),
                    });
                    more = Some(panel::bad(format!("    {why}")));
                    panel::bad("not listed")
                }
                Some(State::No(why)) => {
                    more = Some(panel::bad(format!("    {why}")));
                    panel::bad("not listed")
                }
            };
            out.push(
                Line::from(text(format!("  {d:<40} ")))
                    .and(piece)
                    .end(button("[Remove]", Hit::RemoveDirectory(i))),
            );
            out.extend(more.into_iter().chain(then).map(Line::from));
        }
        let line = Line::from(text("  "));
        out.push(if matches!(self.typing, Some((Field::Directory, _))) {
            line.and(grey("Its address: "))
                .and(self.value(Field::Directory, String::new()))
        } else {
            line.and(button("[Add a directory...]", Hit::Type(Field::Directory)))
        });
        let shown = if address.is_empty() {
            if self.there.is_some() {
                "(the server's)".to_owned()
            } else {
                "(where this zone is: at home, your internet address)".to_owned()
            }
        } else {
            address
        };
        out.push(
            Line::from(grey("  Address players use: "))
                .and(self.value(Field::Address, shown))
                .end(button("[Change]", Hit::Type(Field::Address)))
                .end(button("[?]", Hit::AddressHelp)),
        );
    }

    fn kick_page(&self, k: &Kicking) -> Vec<Line> {
        let typing = matches!(self.typing, Some((Field::Reason, _)));
        let reason = Line::from(text("Reason (he is told): "));
        let mut out = vec![
            head(format!("Kick {}", k.name)),
            Line::default(),
            match (typing, &k.reason[..]) {
                (true, _) => reason.and(self.value(Field::Reason, String::new())),
                (_, "") => reason.and(button("[Type...]", Hit::Type(Field::Reason))),
                (_, r) => (reason.and(text(r)))
                    .and(text("  "))
                    .and(button("[Change]", Hit::Type(Field::Reason))),
            },
            Line::default(),
        ];
        if k.who.is_ok() {
            out.push(
                Line::from(button("[Only now]", Hit::Minutes(0)))
                    .and(grey("  He is put out, and may come back at once.")),
            );
        }
        let mut times = Line::from(text(""));
        for (label, m) in [
            ("[10 minutes]", 10),
            ("[1 hour]", 60),
            ("[1 day]", 1440),
            ("[1 week]", 7 * 1440),
            ("[30 days]", 30 * 1440),
        ] {
            times = times.and(button(label, Hit::Minutes(m))).and(text(" "));
        }
        out.extend([
            times,
            Line::from(button("[For good]", Hit::Minutes(net::control::FOR_GOOD)))
                .and(grey("  Until you let him in again, on this page.")),
            Line::default(),
            Line::from(button("[Cancel]", Hit::NoKick)),
            Line::default(),
            Line::from(grey(
                "This counts for your zone only. A pilot is kept out on all his computers and under \
                 any name. Meanwhile nobody comes in from his home without an account, or with a new \
                 one; others who live there and have had one before still can.",
            )),
        ]);
        out
    }

    /// Those kept out, and those who left lately.
    fn kept_out(&self, out: &mut Vec<Line>) {
        let Some(r) = &self.remote else { return };
        let now = accounts::pilot::unix();
        if !r.bans.is_empty() {
            out.extend([Line::default(), head("Kept out")]);
        }
        for b in &r.bans {
            let long = match b.until {
                0 => "for good".to_owned(),
                t => format!("{} left", server::bans::left(t.saturating_sub(now))),
            };
            let why = match (&b.by[..], &b.reason[..]) {
                ("", r) => r.to_owned(),
                (by, "") => format!("by {by}"),
                (by, r) => format!("{r} (by {by})"),
            };
            let line = Line::from(text(format!("  {:<26}{long:<16}", b.name)));
            out.push(
                line.and(grey(look::text::fit_text(&why, 240.0)))
                    .end(button("[Let in again]", Hit::Lift(b.number))),
            );
        }
        if !r.gone.is_empty() {
            out.extend([Line::default(), head("Left lately")]);
        }
        for g in &r.gone {
            let ago = now.saturating_sub(g.at) / 60;
            let line = Line::from(text(format!("  {:<26}", g.name)));
            out.push(
                line.and(grey(format!("{ago} min ago")))
                    .end(button("[Keep out...]", Hit::KeepOut(g.number))),
            );
        }
    }

    fn players_page(&self) -> Vec<Line> {
        if let Some(k) = &self.kicking {
            return self.kick_page(k);
        }
        let mut out = vec![Line::from(grey(
            "An owner has Zone Admin in the game: he changes the bots while playing.",
        ))];
        let typing = matches!(self.typing, Some((Field::Say, _)));
        let say = Line::from(text("Say to everybody: "));
        out.push(if typing {
            say.and(self.value(Field::Say, String::new()))
        } else {
            say.and(button("[Type...]", Hit::Type(Field::Say)))
        });
        for (i, (name, a)) in self.remote.iter().flat_map(|r| r.arenas.iter()).enumerate() {
            out.extend([
                Line::default(),
                head(format!("{name}: {}", people(a.people.len()))),
            ]);
            for p in &a.people {
                let where_ = if p.spectating {
                    "watching".to_owned()
                } else {
                    format!("team {}", p.freq)
                };
                let line = Line::from(text(format!("  {:<26}{where_:<12}", p.name)));
                // (0: not measured yet.)
                let line = match (p.ping, p.lost) {
                    (0, 0) => line,
                    (ms, lost) => line.and(grey(format!(
                        "ping {ms} ms, {}.{} % lost",
                        lost / 10,
                        lost % 10
                    ))),
                };
                let (label, is) = if p.owner {
                    ("[No longer owner]", false)
                } else {
                    ("[Make owner]", true)
                };
                let line = match p.owner {
                    true => line,
                    false => line.end(button("[Kick...]", Hit::Kick(i as u16, p.id))),
                };
                out.push(line.end(button(label, Hit::Owner(i as u16, p.id, is))));
            }
        }
        self.kept_out(&mut out);
        out
    }

    fn bots_page(&self) -> Vec<Line> {
        let (l, rule, on) = (self.lineup(), self.rule(), self.on());
        let names = self.arenas();
        let mut out = Vec::new();
        if names.len() > 1 {
            let mut line = Line::from(grey("Arena: "));
            let mut wide = 7;
            for (i, n) in names.iter().enumerate() {
                let label = if i == self.arena {
                    Piece {
                        colour: TextColour::White,
                        ..button(format!("<{n}> "), Hit::Arena(i))
                    }
                } else {
                    button(format!("[{n}] "), Hit::Arena(i))
                };
                // (As many lines as they need.)
                if wide + label.text.len() > panel::COLUMNS {
                    out.push(std::mem::replace(&mut line, Line::from(grey("       "))));
                    wide = 7;
                }
                wide += label.text.len();
                line = line.and(label);
            }
            out.extend([line, Line::default()]);
        }
        let now = self.remote.as_ref().and_then(|r| r.arenas.get(self.arena));
        let as_started = now.is_some_and(|a| a.1.as_started);
        out.push(head(match on {
            true => format!("Bots now: {} listed, {} in play", l.bots.len(), l.in_play()),
            false => format!("Bots it starts with: {}", l.bots.len()),
        }));
        if let Some(n) = now.map(|a| &a.1.note).filter(|n| !n.is_empty()) {
            out.push(Line::from(Piece {
                colour: TextColour::Red,
                ..text(format!("  {n}"))
            }));
        }
        for (i, b) in l.bots.iter().enumerate() {
            let team = match b.spec.freq {
                bots::set::Freq::Auto => "auto".to_owned(),
                bots::set::Freq::Fixed(f) => format!("team {f}"),
            };
            let t = format!(
                "  {:<14}{:<12}{:<10}{:<8}{}",
                b.spec.name,
                b.spec.ship.section_name(),
                team,
                b.spec.skill.name(),
                b.spec.behaviour.name()
            );
            out.push(Line::from(text(t)).end(button("[Remove]", Hit::RemoveBot(i))));
        }
        let mut under = Line::from(text("  "));
        if !l.bots.is_empty() {
            under = under
                .and(button("[Remove all]", Hit::RemoveAll))
                .and(text(" "));
        }
        if on && !as_started {
            under = under
                .and(button("[Keep as starting bots]", Hit::KeepBots))
                .and(text(" "))
                .and(button("[Back to starting bots]", Hit::StartingBots))
                .and(text(" "));
        } else if !on && self.starts_changed() {
            under = under
                .and(button("[Back to the beacon's bots]", Hit::StartingBots))
                .and(text(" "));
        }
        out.push(under.and(button("[Save into beacon file]", Hit::SaveIntoBeacon)));
        if on && !as_started {
            out.push(Line::from(grey(
                "  These bots last until the zone is shut down, unless you keep them.",
            )));
        }
        out.extend([Line::default(), head("How they come in")]);
        let d = &l.dispersal;
        let setting = |k: &str, v: String| Line::from(grey(format!("  {k:<22}"))).and(text(v));
        let deploy = if l.deploy_all { "yes" } else { "no" };
        let keep = d.keep.map_or("off".into(), |n| n.to_string());
        out.extend([
            setting("All listed play", deploy.into()).end(button("[Change]", Hit::Deploy)),
            setting("Teams", d.teams.name().into()).end(button("[Change]", Hit::Teams)),
            setting("Pace", d.bring_in.name()).end(button("[Change]", Hit::BringIn)),
            setting("Fill up to (pilots)", keep)
                .end(button("[-]", Hit::Keep(-1)))
                .end(button("[+]", Hit::Keep(1))),
            Line::default(),
            head("Who may change the bots while playing"),
            Line::from(text(format!("  {}", rule.who.label()))).end(button("[Change]", Hit::Who)),
        ]);
        let others = rule.who != Who::Staff;
        if rule.who == Who::Pilots {
            for (i, (name, id)) in rule.pilots.iter().enumerate() {
                let line = Line::from(text(format!("    {name}")));
                let line = match id {
                    Some(_) => line,
                    None => line.and(grey("   (looked up when the zone runs)")),
                };
                out.push(line.end(button("[Remove]", Hit::Unchoose(i))));
            }
            if self.typing.as_ref().is_some_and(|t| t.0 == Field::Pilot) {
                out.push(Line::from(grey("    ")).and(self.value(Field::Pilot, String::new())));
            }
            out.push(Line::from(button(
                "    [Choose a pilot...]",
                Hit::Type(Field::Pilot),
            )));
        }
        if others {
            out.push(
                setting("At most", format!("{} bots", rule.most))
                    .end(button("[-]", Hit::Most(-1)))
                    .end(button("[+]", Hit::Most(1))),
            );
            out.push(Line::from(grey(
                "  They choose from the sets marked x below. You can always change the bots.",
            )));
        }
        out.extend([Line::default(), head("Bot sets")]);
        for (i, s) in self.sets().iter().enumerate() {
            let (n, s_) = (s.bots.len(), if s.bots.len() == 1 { "" } else { "s" });
            let label = format!("  {:<34}{n:>3} bot{s_}", s.name);
            let mut line = Line::from(text(label));
            if others {
                let mark = if rule.allows(&s.name) {
                    "[x] players may add it"
                } else {
                    "[ ] players may add it"
                };
                line = line.end(button(mark, Hit::Allow(i))).end(text(" "));
            }
            out.push(line.end(button("[Add]", Hit::AddSet(i))));
        }
        out
    }

    /// Whether the arena shown starts with other bots than the beacon has.
    fn starts_changed(&self) -> bool {
        self.loaded.as_ref().is_some_and(|l| {
            let a = l.beacon.arenas.get(self.arena).map(|a| &a.arena);
            let k = l.settings.kept.iter().find(|k| Some(&k.arena) == a);
            k.is_some_and(|k| k.start.is_some())
        })
    }
}

fn people(n: usize) -> String {
    format!("{n} player{}", if n == 1 { "" } else { "s" })
}

impl Pages for App {
    type Hit = Hit;
    fn title(&self) -> &'static str {
        "Zone Host"
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let all = self.pages().into_iter();
        all.map(|(t, p)| (t, Hit::Go(p), p == self.page)).collect()
    }
    fn lines(&self) -> Vec<Line> {
        self.lines()
    }
    fn typing(&self) -> Option<Hit> {
        self.typing.as_ref().map(|t| Hit::Type(t.0))
    }
    fn question(&self) -> Option<Question<Hit>> {
        let (title, text) = self.question()?;
        let all = self.ask.as_ref()?.answers().iter();
        Some(Question {
            title,
            text,
            answers: all.map(|(l, h)| ((*l).to_owned(), *h)).collect(),
        })
    }
    fn note(&self) -> Option<&str> {
        self.note()
    }
    fn follows(&self) -> bool {
        self.page == Page::Log
    }
    fn update(&mut self, i: Input) {
        self.update(i);
    }
    fn done(&self) -> bool {
        self.done
    }
}

/// This computer in its home.
fn own_address() -> String {
    net::discovery::own_address().map_or("no network".into(), |a| a.to_string())
}

fn here() -> String {
    let p = std::env::current_exe().unwrap_or_default();
    p.display().to_string()
}

/// Folders beacon files are likely in.
pub fn places() -> Vec<(PathBuf, String)> {
    let game = zones::bot_files::program_dir().join(beacon::FOLDER);
    let mut all = vec![(game, format!("the game's \"{}\"", beacon::FOLDER))];
    let home = std::env::var_os("USERPROFILE").or(std::env::var_os("HOME"));
    if let Some(h) = home.filter(|h| !h.is_empty()) {
        for n in ["Downloads", "Desktop", "Documents"] {
            all.push((Path::new(&h).join(n), n.to_owned()));
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use zones::lan::testzone;

    fn app(name: &str) -> (App, PathBuf) {
        let base = testzone::folder(name);
        testzone::build(&base);
        let bytes = beacon::export(&base, "warzone night", &[]).unwrap();
        let dir = base.join("public beacons");
        testzone::put(&base, "public beacons/Warzone Night.beacon", &bytes);
        testzone::put(&base, "public beacons/Broken.beacon", &bytes[..5000]);
        testzone::put(&base, "public beacons/readme.txt", b"no");
        let mut a = App::new(base.join("data"), vec![(dir, "here".into())]);
        a.found.sort_by(|a, b| b.path.cmp(&a.path));
        (a, base)
    }

    fn press(a: &mut App, h: Hit) {
        assert!(
            a.lines()
                .iter()
                .any(|l| { l.left.iter().chain(&l.right).any(|p| p.hit == Some(h)) })
                || a.ask
                    .as_ref()
                    .is_some_and(|q| q.answers().iter().any(|b| b.1 == h))
                || a.pages().iter().any(|t| Hit::Go(t.1) == h),
            "{h:?} isn't on the page: {:#?}",
            a.lines()
        );
        a.update(Input {
            press: Some(h),
            ..Default::default()
        });
    }

    fn write(a: &mut App, f: Field, t: &str) {
        a.press(Hit::Type(f));
        a.update(Input {
            back: 500,
            ..Default::default()
        });
        a.update(Input {
            letters: t.chars().collect(),
            enter: true,
            ..Default::default()
        });
    }

    fn until(a: &mut App, f: impl Fn(&App) -> bool) {
        until_in(a, 20, f);
    }

    fn until_in(a: &mut App, seconds: u64, f: impl Fn(&App) -> bool) {
        let end = Instant::now() + Duration::from_secs(seconds);
        while !f(a) {
            a.update(Input::default());
            assert!(
                Instant::now() < end,
                "never happens: {:?}\n{}",
                a.note(),
                all_text(a)
            );
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn all_text(a: &App) -> String {
        let line = |l: &Line| -> String {
            let p = l.left.iter().chain(&l.right);
            p.map(|p| p.text.clone()).collect::<Vec<_>>().join("")
        };
        a.lines().iter().map(line).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn a_bad_beacon_says_why_and_a_good_one_loads() {
        let (mut a, _) = app("app-load");
        assert_eq!(a.found.len(), 2, "{:?}", a.found);
        let i = |a: &App, n: &str| (a.found.iter()).position(|f| f.path.ends_with(n)).unwrap();
        let bad = i(&a, "Broken.beacon");
        press(&mut a, Hit::File(bad));
        assert!(a.question().unwrap().1.contains("Copy it again"));
        assert_eq!(a.page, Page::Start);
        press(&mut a, Hit::No);
        let good = i(&a, "Warzone Night.beacon");
        press(&mut a, Hit::File(good));
        assert_eq!((a.page, a.ask.is_none()), (Page::Zone, true));
        assert!(all_text(&a).contains("myduel, nightturf, svs"));
        // By its path, quoted as Windows copies it, and one that isn't there.
        a.press(Hit::Go(Page::Start));
        let path = a.found[good].path.display().to_string();
        write(&mut a, Field::Path, &format!("\"{path}\""));
        assert_eq!(a.page, Page::Zone);
        a.press(Hit::Go(Page::Start));
        write(&mut a, Field::Path, "/nowhere/x.beacon");
        assert!(a.question().unwrap().1.contains("can't be read"));
    }

    #[test]
    fn settings_come_back_and_wrong_ones_are_told() {
        let (mut a, _) = app("app-settings");
        let good = a.found[0].path.clone();
        a.load(&good);
        write(&mut a, Field::Name, "  Friday Night  ");
        write(&mut a, Field::Description, "All welcome");
        write(&mut a, Field::Port, "80");
        assert!(a.note().unwrap().contains("1024"));
        write(&mut a, Field::Port, "48450");
        write(&mut a, Field::Most, "500");
        assert!(a.note().unwrap().contains("128"));
        write(&mut a, Field::Most, "12");
        write(&mut a, Field::Name, "");
        assert!(a.note().unwrap().contains("needs a name"));
        let mut b = App::new(a.data.clone(), a.places.clone());
        b.load(&good);
        let s = &b.loaded.as_ref().unwrap().settings;
        assert_eq!(
            (&s.name[..], &s.description[..], s.port, s.most),
            ("Friday Night", "All welcome", 48450, 12)
        );
        // Esc leaves it as it was.
        b.press(Hit::Type(Field::Name));
        b.update(Input {
            letters: vec!['x'],
            ..Default::default()
        });
        b.update(Input {
            esc: true,
            ..Default::default()
        });
        assert!(all_text(&b).contains("Friday Night") && !all_text(&b).contains("Nightx"));
    }

    #[test]
    fn a_zone_starts_changes_its_bots_and_stops() {
        let (mut a, _) = app("app-run");
        let good = a.found[0].path.clone();
        a.load(&good);
        write(&mut a, Field::Port, "48550");
        // Before it runs: the bots it starts with.
        press(&mut a, Hit::Go(Page::Bots));
        press(&mut a, Hit::Arena(2));
        assert_eq!(a.lineup().bots.len(), 0);
        press(&mut a, Hit::AddSet(0));
        let n = a.lineup().bots.len();
        assert!(n > 3 && a.lineup().deploy_all);
        press(&mut a, Hit::RemoveBot(0));
        press(&mut a, Hit::BringIn);
        press(&mut a, Hit::Go(Page::Zone));
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        assert!(a.running(), "{:?}", a.ask);
        until(&mut a, |a| a.remote.as_ref().is_some_and(|r| r.ready()));
        press(&mut a, Hit::Go(Page::Bots));
        until(&mut a, |a| a.lineup().bots.len() == n - 1);
        // Live: more bots, which last until they are kept.
        press(&mut a, Hit::RemoveAll);
        until(&mut a, |a| {
            let r = &a.remote.as_ref().unwrap().arenas[2].1;
            r.bots.bots.is_empty() && !r.as_started
        });
        press(&mut a, Hit::StartingBots);
        until(&mut a, |a| a.lineup().bots.len() == n - 1);
        press(&mut a, Hit::AddSet(0));
        until(&mut a, |a| {
            !a.remote.as_ref().unwrap().arenas[2].1.as_started
        });
        press(&mut a, Hit::KeepBots);
        until(&mut a, |a| {
            a.remote.as_ref().unwrap().arenas[2].1.as_started
        });
        let kept = a.lineup().bots.len();
        assert_eq!(kept, 2 * n - 1);
        press(&mut a, Hit::Who);
        let sets = a.sets().len();
        assert_eq!(a.rule().sets.len(), sets, "all may be added at first");
        press(&mut a, Hit::Allow(1));
        press(&mut a, Hit::Most(1));
        until(&mut a, |a| {
            let r = a.zone.as_ref().unwrap().settings();
            r.kept.iter().any(|k| {
                k.rule
                    .as_ref()
                    .is_some_and(|r| r.most == 21 && r.sets.len() == sets - 1)
            })
        });
        press(&mut a, Hit::Go(Page::Log));
        until(&mut a, |a| {
            all_text(a).contains("an owner is at the controls")
        });
        // Another beacon has to wait.
        a.load(&good);
        assert!(a.question().unwrap().1.contains("Shut it down first"));
        press(&mut a, Hit::No);
        // The window's close button asks; Enter alone does nothing.
        a.update(Input {
            close: true,
            ..Default::default()
        });
        assert_eq!(
            a.question().unwrap().1,
            "This also shuts down your zone (0 players inside). Quit?"
        );
        a.update(Input {
            enter: true,
            ..Default::default()
        });
        assert!(a.ask.is_some() && !a.done);
        press(&mut a, Hit::No);
        assert!(a.running());
        press(&mut a, Hit::Go(Page::Zone));
        press(&mut a, Hit::Stop);
        press(&mut a, Hit::Yes);
        assert!(!a.running() && !a.done);
        press(&mut a, Hit::Go(Page::Bots));
        assert_eq!(a.lineup().bots.len(), kept, "as it was kept");
        assert_eq!(a.rule().most, 21);

        // Into the beacon file, for whoever gets it.
        press(&mut a, Hit::SaveIntoBeacon);
        press(&mut a, Hit::Yes);
        let b = beacon::read(&std::fs::read(&good).unwrap()).unwrap();
        assert_eq!(b.arenas[2].rule.most, 21);
        let start = b.arenas[2].start.clone().unwrap();
        assert_eq!(start.matches("Bot=").count(), kept);
        a.update(Input {
            close: true,
            ..Default::default()
        });
        assert!(a.done, "nothing runs: no question");
        // Next time it is among those hosted before.
        let b = App::new(a.data.clone(), Vec::new());
        assert_eq!(b.before.len(), 1);
    }

    /// Two windows of Zone Host with one zone: what the running one keeps
    /// isn't undone by the other.
    #[test]
    fn another_window_harms_nothing() {
        let (mut a, _) = app("app-windows");
        let good = a.found[0].path.clone();
        a.load(&good);
        write(&mut a, Field::Port, "48850");
        let mut b = App::new(a.data.clone(), a.places.clone());
        b.load(&good);
        a.start();
        a.press(Hit::Go(Page::Bots));
        // At once, before anything is known of the zone: nothing is lost,
        // and nothing untrue is said.
        a.press(Hit::KeepBots);
        a.press(Hit::AddSet(0));
        assert!(a.note().unwrap().contains("Not connected"));
        assert!(all_text(&a).contains("Connecting"));
        until(&mut a, |a| a.connected());
        a.press(Hit::AddSet(0));
        until(&mut a, |a| {
            !a.remote.as_ref().unwrap().arenas[0].1.as_started
        });
        a.press(Hit::KeepBots);
        assert!(!a.note().is_some_and(|n| n.contains("from now on")));
        until(&mut a, |a| {
            a.note().is_some_and(|n| n.contains("from now on"))
        });
        write(&mut b, Field::Description, "Mine");
        assert!(b.note().unwrap().contains("already running"));
        assert!(!all_text(&b).contains("Mine"));
        a.press(Hit::Yes);
        a.put_down();
        write(&mut b, Field::Description, "Mine");
        let s = hosted::open(&b.data, &b.loaded.as_ref().unwrap().beacon).1;
        assert_eq!((&s.description[..], s.kept.len()), ("Mine", 1));
        assert!(s.kept[0].start.as_ref().unwrap().contains("Bot="));
    }

    /// What couldn't be kept isn't said to be.
    #[test]
    fn a_full_disk_is_told() {
        let (mut a, _) = app("app-disk");
        a.load(&a.found[0].path.clone());
        write(&mut a, Field::Port, "48950");
        a.start();
        until(&mut a, |a| a.connected());
        // (Nothing can be written over a folder.)
        let dir = a.loaded.as_ref().unwrap().dir.clone();
        std::fs::create_dir(dir.join("zone.txt.part")).unwrap();
        a.press(Hit::AddSet(0));
        until(&mut a, |a| {
            !a.remote.as_ref().unwrap().arenas[0].1.as_started
        });
        a.press(Hit::KeepBots);
        until(&mut a, |a| {
            a.note().is_some_and(|n| n.contains("can't be saved"))
        });
        assert!(!a.remote.as_ref().unwrap().arenas[0].1.as_started);
    }

    /// Its owner typed one directory and never heard of the second one. The first is gone:
    /// the zone is in the list of the second.
    #[test]
    fn a_zone_finds_the_other_directories_by_itself() {
        let (mut a, base) = app("app-found");
        a.load(&a.found[0].path.clone());
        write(&mut a, Field::Port, "29070");
        let set = |port: u16, to: &[u16]| directory::Settings {
            port,
            name: format!("D{port}"),
            address: format!("127.0.0.1:{port}"),
            pilots: directory::Pilots::Here,
            links: to.iter().map(|p| format!("127.0.0.1:{p}")).collect(),
            begin: to.is_empty(),
            ..Default::default()
        };
        let one = directory::start(&base.join("one"), &set(29071, &[])).unwrap();
        write(&mut a, Field::Directory, "127.0.0.1:29071");
        a.start();
        until(&mut a, |a| a.connected() && all_text(a).contains("LISTED"));
        // It begins later, and only the first one is told of it.
        let two = directory::start(&base.join("two"), &set(29072, &[29071])).unwrap();
        // (In a home only an address its owner typed is called back.)
        one.change(|s| s.links.push("127.0.0.1:29072".into()))
            .unwrap();
        until(&mut a, |a| {
            let r = a.remote.as_ref().unwrap();
            r.listing.len() == 2 && r.listing.iter().all(|l| l.1.is_listed())
        });
        assert_eq!(a.listing().0, ["127.0.0.1:29071"], "he typed one");
        let t = all_text(&a);
        assert!(!t.contains("127.0.0.1:29072"), "and sees one: {t}");
        drop(one);
        until(&mut a, |a| all_text(a).contains("127.0.0.1:29072"));
        let t = all_text(&a);
        assert!(t.contains("LISTED") && !t.contains("not listed"), "{t}");
        assert!(t.contains("in place of 127.0.0.1:29071"), "{t}");
        // What is said meanwhile, or if there is no other.
        let away = State::No("No answer from that directory. Trying again.".into());
        let ours = ("127.0.0.1:29071".to_owned(), away.clone());
        let say = |a: &mut App, other: State| {
            let l = &mut a.remote.as_mut().unwrap().listing;
            *l = vec![ours.clone(), ("192.0.2.1:7700".to_owned(), other)];
            all_text(a)
        };
        assert!(say(&mut a, State::Connecting).contains("cluster still healthy"));
        let t = say(&mut a, away);
        assert!(
            !t.contains("healthy") && t.contains("no other directory"),
            "{t}"
        );
        // He typed two, and the second one has it.
        write(&mut a, Field::Directory, "127.0.0.1:29072");
        until(&mut a, |a| {
            let t = all_text(a);
            t.contains("LISTED") && t.contains("in the other list") && !t.contains("not listed")
        });
        until(&mut a, |_| !two.shown().zones.is_empty());
    }

    /// Before the zone runs: is the directory there at all, and what is to be done
    /// (owner, 2027-01-01)?
    #[test]
    fn a_directory_is_looked_for_before_the_zone_runs() {
        let (mut a, base) = app("app-directory-there");
        a.load(&a.found[0].path.clone());
        let set = directory::Settings {
            port: 29063,
            ..Default::default()
        };
        let d = directory::start(&base.join("dir"), &set).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        write(&mut a, Field::Directory, &at);
        assert!(all_text(&a).contains("looking for it..."));
        until(&mut a, |a| all_text(a).contains("directory online"));
        let t = all_text(&a);
        assert!(
            t.contains("Click [Start hosting on this computer] for your zone to be listed there."),
            "{t}"
        );
        assert!(d.shown().zones.is_empty(), "only looked");
        press(&mut a, Hit::RemoveDirectory(0));
        // A PFRS has no list: said before the zone runs, too.
        let mut set = directory::Settings::database();
        set.port = 29064;
        let db = directory::start(&base.join("db"), &set).unwrap();
        write(
            &mut a,
            Field::Directory,
            &format!("127.0.0.1:{}", db.port()),
        );
        until(&mut a, |a| all_text(a).contains("This is a PFRS"));
        press(&mut a, Hit::RemoveDirectory(0));
        // Nobody there.
        write(&mut a, Field::Directory, "127.0.0.1:29065");
        until(&mut a, |a| all_text(a).contains("no answer"));
        assert!(!all_text(&a).contains("directory online"));
    }

    /// Into a directory while it runs, and out again; what was typed wrong
    /// is told, and all of it is there next time.
    #[test]
    fn a_zone_goes_into_a_directory() {
        let (mut a, base) = app("app-directory");
        a.load(&a.found[0].path.clone());
        write(&mut a, Field::Port, "29050");
        write(&mut a, Field::Directory, "not an address");
        assert!(a.note().unwrap().contains("isn't an address"));
        let set = directory::Settings {
            port: 29060,
            ..Default::default()
        };
        let d = directory::start(&base.join("dir"), &set).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        write(&mut a, Field::Directory, &at);
        write(&mut a, Field::Directory, &at);
        assert_eq!(a.listing().0, std::slice::from_ref(&at), "once");
        a.start();
        until(&mut a, |a| a.connected() && all_text(a).contains("LISTED"));
        // (Put together anew once somebody looks.)
        until(&mut a, |_| !d.shown().zones.is_empty());
        let zones = d.shown().zones;
        assert_eq!(zones[0].card.name, "Warzone Night");
        assert_eq!((zones[0].card.arenas, zones[0].card.most), (3, 60));
        press(&mut a, Hit::RemoveDirectory(0));
        until(&mut a, |a| a.listing().0.is_empty());
        until(&mut a, |_| d.shown().zones.is_empty());
        // Where nothing passes it on: not listed, and it is said why.
        write(&mut a, Field::Address, "localhost:29050");
        until(&mut a, |a| a.listing().1 == "localhost:29050");
        write(&mut a, Field::Directory, &at);
        until(&mut a, |a| all_text(a).contains("not listed"));
        // Typed, and at once something else pressed: neither is lost.
        a.press(Hit::Type(Field::Address));
        a.update(Input {
            back: 200,
            letters: "localhost:29051".chars().collect(),
            press: Some(Hit::RemoveDirectory(0)),
            ..Default::default()
        });
        until(&mut a, |a| {
            a.listing() == (vec![], "localhost:29051".into())
        });
        write(&mut a, Field::Address, "localhost:29050");
        write(&mut a, Field::Directory, &at);
        until(&mut a, |a| all_text(a).contains("not listed"));
        assert!(all_text(&a).contains("address players use"));
        a.put_down();
        let mut b = App::new(a.data.clone(), a.places.clone());
        b.load(&a.found[0].path.clone());
        assert_eq!(b.listing(), (vec![at], "localhost:29050".into()));
    }

    /// The whole way of a zone to a server and back, as its owner goes it.
    #[test]
    fn a_zone_goes_to_a_server_and_comes_home() {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        let (mut a, base) = app("app-far");
        a.place = Place {
            servers: base.join("servers"),
            program: |_| {
                let p = std::env::temp_dir().join("sse-server-program");
                std::fs::write(&p, b"program").unwrap();
                Ok(p)
            },
            show: |_| {},
        };
        let good = a.found[0].path.clone();
        a.load(&good);
        write(&mut a, Field::Port, "29410");
        a.start();
        until(&mut a, |a| a.connected());
        press(&mut a, Hit::ServerVersion);
        assert!(a
            .question()
            .unwrap()
            .1
            .contains("runs on this computer now"));
        press(&mut a, Hit::For(System::Linux));
        assert!(!a.running());
        assert_eq!(a.question().unwrap().0, "The server folder is ready");
        press(&mut a, Hit::No);
        let folder = base.join("servers/warzone-night-linux");
        assert!(folder.join("start.sh").is_file());
        // Something changed here goes into the next folder, if he says so.
        assert!(all_text(&a).contains("if you like: it runs without"));
        write(&mut a, Field::Name, "Changed Night");
        press(&mut a, Hit::ServerVersion);
        press(&mut a, Hit::For(System::Linux));
        press(&mut a, Hit::Settings(true));
        press(&mut a, Hit::No);
        let folder = base.join("servers/changed-night-linux");
        let made = std::fs::read_to_string(folder.join("made.txt")).unwrap();
        assert!(made.contains("settings = yes") && !made.contains("replace"));
        // At home it only starts if he insists.
        press(&mut a, Hit::Start);
        assert_eq!(a.ask, Some(Ask::TwoPlaces));
        press(&mut a, Hit::No);
        let quit = std::sync::Arc::<AtomicBool>::default();
        let server = || {
            let (root, q) = (folder.clone(), quit.clone());
            std::thread::spawn(move || headless::run::run(&root, &q))
        };
        // Not there yet: that is said, and what to look at.
        press(&mut a, Hit::Connect);
        a.typing = None;
        write(&mut a, Field::Server, "127.0.0.1");
        press(&mut a, Hit::Connect);
        until(&mut a, |a| a.ask.is_some());
        assert!(a.question().unwrap().1.contains("status.txt"));
        press(&mut a, Hit::No);
        let s = server();
        let ready = |a: &App| a.connected() && a.there.is_some() && a.far_lines().is_none();
        let end = Instant::now() + Duration::from_secs(20);
        while !ready(&a) {
            assert!(Instant::now() < end);
            if a.there.is_none() {
                a.ask = None;
                press(&mut a, Hit::Connect);
            }
            a.update(Input::default());
            std::thread::sleep(Duration::from_millis(10));
        }
        // It is as if it were here.
        press(&mut a, Hit::Go(Page::Bots));
        press(&mut a, Hit::AddSet(0));
        until(&mut a, |a| {
            !a.remote.as_ref().unwrap().arenas[0].1.as_started
        });
        press(&mut a, Hit::KeepBots);
        press(&mut a, Hit::Who);
        until(&mut a, |a| {
            let k = &a.loaded.as_ref().unwrap().settings.kept;
            k.iter().any(|k| k.start.is_some() && k.rule.is_some())
        });
        press(&mut a, Hit::Go(Page::Zone));
        write(&mut a, Field::Name, "Far Night");
        until(&mut a, |a| all_text(a).contains("Far Night"));
        press(&mut a, Hit::Restart);
        press(&mut a, Hit::Yes);
        until(&mut a, |a| {
            a.remote.as_ref().is_some_and(|r| r.name == "Far Night") && a.connected()
        });
        until(&mut a, ready);
        // A newer beacon.
        let mut b = beacon::read(&std::fs::read(&good).unwrap()).unwrap();
        b.arenas[1].rule.most = 47;
        let newer = beacon::write(&b);
        std::fs::write(base.join("public beacons/Newer.beacon"), &newer).unwrap();
        press(&mut a, Hit::NewerBeacon);
        until(&mut a, |a| a.found.len() == 3);
        let i = a
            .found
            .iter()
            .position(|f| f.path.ends_with("Newer.beacon"));
        press(&mut a, Hit::File(i.unwrap()));
        press(&mut a, Hit::Yes);
        until(&mut a, |a| a.loaded.as_ref().unwrap().bytes == newer);
        until(&mut a, ready);
        press(&mut a, Hit::Disconnect);
        assert!(!s.is_finished(), "it runs on");
        // Another day.
        let mut a = App::new(a.data.clone(), a.places.clone());
        assert!(all_text(&a).contains("Zones on your server"));
        press(&mut a, Hit::Before(0));
        press(&mut a, Hit::Connect);
        until(&mut a, ready);
        assert!(all_text(&a).contains("Far Night"));
        press(&mut a, Hit::Disconnect);
        // Run here too, it doesn't forget the server, and asks which counts.
        write(&mut a, Field::Port, "29414");
        press(&mut a, Hit::Start);
        press(&mut a, Hit::Yes);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        assert!(a.running());
        press(&mut a, Hit::Stop);
        press(&mut a, Hit::Yes);
        assert!(all_text(&a).contains("have records of their own"));
        press(&mut a, Hit::ServerVersion);
        press(&mut a, Hit::For(System::Linux));
        assert!(matches!(a.ask, Some(Ask::Records(_))));
        press(&mut a, Hit::No);
        write(&mut a, Field::Port, "29410");
        press(&mut a, Hit::Connect);
        until(&mut a, ready);
        press(&mut a, Hit::GoHome);
        press(&mut a, Hit::Yes);
        until(&mut a, |a| a.ask.is_some());
        assert!(a.question().unwrap().1.contains("at home again, with all"));
        press(&mut a, Hit::No);
        assert!(s.join().unwrap().unwrap().contains("home again"));
        assert!(all_text(&a).contains("Far Night"));
        press(&mut a, Hit::Start);
        if a.ask == Some(Ask::Firewall) {
            press(&mut a, Hit::Yes);
        }
        assert!(a.running());
        until(&mut a, |a| a.connected());
        press(&mut a, Hit::Go(Page::Bots));
        until(&mut a, |a| !a.lineup().bots.is_empty());
        quit.store(true, Relaxed);
    }

    /// Somebody who stays.
    fn enter(port: u16, key: &net::player::Key, who: net::msg::Who) -> net::quic::QuicLink {
        use net::link::Link;
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        let mut l = net::quic::connect(to, None).unwrap();
        let c = loop {
            match l.connection() {
                Some(c) => break c,
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        };
        let hello = net::msg::ToServer::Hello {
            protocol: net::msg::PROTOCOL,
            version: "x".into(),
            arena: 0,
            who,
            ship: 0,
            host_secret: 0,
            key: key.id(),
            proof: key.prove(&c),
        };
        l.send(true, hello.encode());
        l
    }

    fn end_of(l: &mut net::quic::QuicLink) -> String {
        use net::link::{Link, LinkEvent};
        let began = Instant::now();
        loop {
            assert!(began.elapsed() < Duration::from_secs(10));
            match l.poll() {
                Some(LinkEvent::Closed(why)) => return why,
                Some(_) => {}
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    /// Somebody at the zone's door: what he is let in as, or why not; and
    /// what he is told first.
    fn knock(
        port: u16,
        key: &net::player::Key,
        who: net::msg::Who,
    ) -> Result<(String, String), String> {
        use net::link::{Link, LinkEvent};
        use net::msg::{ChatKind, ToClient, ToServer, PROTOCOL};
        let to = net::quic::Target::read("127.0.0.1", port).unwrap();
        let mut l = net::quic::connect(to, None).unwrap();
        let began = Instant::now();
        let (mut said, mut name, mut told) = (false, None, String::new());
        let mut entered = began;
        loop {
            assert!(began.elapsed() < Duration::from_secs(10));
            if let (false, Some(c)) = (said, l.connection()) {
                said = true;
                let hello = ToServer::Hello {
                    protocol: PROTOCOL,
                    version: "x".into(),
                    arena: 0,
                    who: who.clone(),
                    ship: 0,
                    host_secret: 0,
                    key: key.id(),
                    proof: key.prove(&c),
                };
                l.send(true, hello.encode());
            }
            match l.poll() {
                Some(LinkEvent::Message(m)) => match ToClient::decode(&m) {
                    Some(ToClient::Welcome { name: n, .. }) => {
                        (name, entered) = (Some(n), Instant::now());
                    }
                    Some(ToClient::Chat {
                        kind: ChatKind::Arena,
                        text,
                        ..
                    }) => told += &text,
                    Some(ToClient::Rights(net::msg::BotRights::Some { .. })) => told += "BOTS!",
                    Some(ToClient::Book { .. }) if name.is_some() => {}
                    _ => {}
                },
                Some(LinkEvent::Closed(why)) => return Err(why),
                None if name.is_some() && entered.elapsed() > Duration::from_millis(600) => {
                    l.close("");
                    return Ok((name.unwrap(), told));
                }
                None => std::thread::sleep(Duration::from_millis(2)),
            }
        }
    }

    #[test]
    fn a_zone_knows_its_directorys_pilots() {
        use accounts::pilot::{make, Found, Talk};
        use net::msg::Who;
        accounts::lock::light_work();
        let (mut a, base) = app("app-pilots");
        a.load(&a.found[0].path.clone());
        write(&mut a, Field::Port, "29210");
        let set = directory::Settings {
            port: 29220,
            pilots: directory::Pilots::Here,
            ..Default::default()
        };
        let d = directory::start(&base.join("dir"), &set).unwrap();
        let guest = net::player::Key::at(&base.join("guest.key")).unwrap();
        let g = |n: &str| Who::Guest(n.into());
        write(&mut a, Field::Directory, &format!("127.0.0.1:{}", d.port()));
        a.start();
        until(&mut a, |a| a.connected() && all_text(a).contains("0 known"));
        let to = net::quic::Target::read("127.0.0.1", d.port()).unwrap();
        let talk = || match Talk::begin(Box::new(net::quic::connect(to.clone(), None).unwrap())) {
            Ok(Found::Here(t)) => t,
            _ => panic!(),
        };
        let who = ("Dave", "seven red tigers", "");
        let dave = make(&base.join("home"), &mut talk(), who, "", None).unwrap();
        // The zone hasn't fetched that yet: he brings it along.
        let port = a.port();
        let as_dave = |d: &accounts::pilot::Account| {
            knock(port, &d.key, Who::Pass(d.pass().encode())).map(|k| k.0)
        };
        assert_eq!(as_dave(&dave).unwrap(), "Dave");
        // Nobody else gets the name; and nobody can pass for one who has an
        // account.
        assert_eq!(knock(port, &guest, g("dave")).unwrap().0, "^dave");
        assert_eq!(knock(port, &guest, g("^^ Eve")).unwrap().0, "^Eve");
        // He may change the bots, if he is chosen; whoever only has his name
        // may not, nor may anybody be chosen who isn't known.
        until(&mut a, |a| all_text(a).contains("1 known"));
        press(&mut a, Hit::Go(Page::Bots));
        press(&mut a, Hit::Who);
        write(&mut a, Field::Pilot, "Nobody Known");
        until(&mut a, |a| {
            a.note().is_some_and(|n| n.contains("No pilot"))
                && !all_text(a).contains("Nobody Known")
        });
        write(&mut a, Field::Pilot, "dave");
        until(&mut a, |a| a.rule().pilots.iter().any(|p| p.1.is_some()));
        let may = |k, w| knock(port, k, w).unwrap().1.contains("BOTS!");
        assert!(may(&dave.key, Who::Pass(dave.pass().encode())));
        assert!(!may(&guest, g("dave")));
        press(&mut a, Hit::Unchoose(0));
        until(&mut a, |a| {
            let z = a.zone.as_ref().unwrap().settings();
            z.kept
                .iter()
                .any(|k| k.rule.as_ref().is_some_and(|r| r.pilots.is_empty()))
        });
        assert!(!may(&dave.key, Who::Pass(dave.pass().encode())));
        // Kicked: he knows why, and for how long; then he is let in again.
        press(&mut a, Hit::Go(Page::Players));
        let inside = |a: &mut App, k, w| {
            // (The one from before has to be gone.)
            until(a, |a| !all_text(a).contains("[Kick...]"));
            let l = enter(port, k, w);
            until(a, |a| all_text(a).contains("[Kick...]"));
            l
        };
        let pass = || Who::Pass(dave.pass().encode());
        let mut l = inside(&mut a, &dave.key, pass());
        let id = a.remote.as_ref().unwrap().arenas[0].1.people[0].id;
        press(&mut a, Hit::Kick(0, id));
        write(&mut a, Field::Reason, "bad words");
        assert!(all_text(&a).contains("Kick Dave") && all_text(&a).contains("bad words"));
        press(&mut a, Hit::Minutes(10));
        until(&mut a, |a| {
            all_text(a).contains("9m") && all_text(a).contains("[Let in again]")
        });
        let why = end_of(&mut l);
        assert!(
            why.starts_with("You have been temporarily kicked for bad words."),
            "{why}"
        );
        let no = as_dave(&dave).unwrap_err();
        assert!(no.contains("You may log in again in 9m"), "{no}");
        let n = a.remote.as_ref().unwrap().bans[0].number;
        press(&mut a, Hit::Lift(n));
        until(&mut a, |a| !all_text(a).contains("[Let in again]"));
        assert_eq!(as_dave(&dave).unwrap(), "Dave");
        // One who has left already.
        until(&mut a, |a| {
            let r = a.remote.as_ref().unwrap();
            r.gone.iter().any(|g| g.name == "Dave")
        });
        let r = a.remote.as_ref().unwrap();
        let n = r.gone.iter().find(|g| g.name == "Dave").unwrap().number;
        press(&mut a, Hit::KeepOut(n));
        assert!(!all_text(&a).contains("[Only now]"));
        press(&mut a, Hit::Minutes(net::control::FOR_GOOD));
        until(&mut a, |a| all_text(a).contains("for good"));
        assert_eq!(
            as_dave(&dave).unwrap_err(),
            "You have been banned from this zone."
        );
        let n = a.remote.as_ref().unwrap().bans[0].number;
        press(&mut a, Hit::Lift(n));
        until(&mut a, |a| !all_text(a).contains("[Let in again]"));
        // Without an account nobody is an owner, whatever his key says.
        let r = a.controls().unwrap();
        r.order(&Order::Owner {
            arena: 0,
            player: 0,
            name: "nobody".into(),
            is: true,
        });
        until(&mut a, |a| a.note().is_some_and(|n| n.contains("left")));
        press(&mut a, Hit::Go(Page::Zone));
        // Only pilots, if the owner wants it so.
        press(&mut a, Hit::Guests(false));
        until(&mut a, |a| !a.zone.as_ref().unwrap().settings().guests);
        let no = knock(port, &guest, g("Eve")).unwrap_err();
        assert!(no.contains("only for pilots"), "{no}");
        until(&mut a, |a| all_text(a).contains("1 known"));
        // The directory is gone; and after a restart the zone knows him still.
        drop(d);
        assert_eq!(as_dave(&dave).unwrap(), "Dave");
        a.put_down();
        a.start();
        until(&mut a, |a| a.connected());
        assert_eq!(as_dave(&dave).unwrap(), "Dave");
        // An empty directory at the same place gets its pilots back from the
        // zone.
        std::fs::remove_dir_all(base.join("dir/pilots")).unwrap();
        let d = directory::start(&base.join("dir"), &set).unwrap();
        until(&mut a, |_| d.shown().pilots.is_some_and(|p| p.pilots == 1));
        assert_eq!(as_dave(&dave).unwrap(), "Dave");
        let log = a.log.iter().cloned().collect::<Vec<_>>().join("\n");
        assert!(!log.contains("127.0.0.1"), "{log}");
        drop(d);
    }

    /// A pilot database of its own, and a directory that points to it.
    #[test]
    fn a_zone_asks_for_tickets() {
        use accounts::pilot::{make, Account, Found, Talk};
        use net::link::Link;
        use net::msg::Who;
        accounts::lock::light_work();
        let (mut a, base) = app("app-tickets");
        a.load(&a.found[0].path.clone());
        write(&mut a, Field::Port, "29230");
        let set = directory::Settings {
            port: 29240,
            ..directory::Settings::database()
        };
        let db = directory::start(&base.join("db"), &set).unwrap();
        let to_it = directory::Settings {
            port: 29250,
            pilots: directory::Pilots::At(format!("127.0.0.1:{}", db.port())),
            ..Default::default()
        };
        let d = directory::start(&base.join("dir"), &to_it).unwrap();
        write(&mut a, Field::Directory, &format!("127.0.0.1:{}", d.port()));
        a.start();
        until(&mut a, |a| a.connected() && all_text(a).contains("0 known"));
        let talk = |port: u16| {
            let to = net::quic::Target::read("127.0.0.1", port).unwrap();
            match Talk::begin(Box::new(net::quic::connect(to, None).unwrap())) {
                Ok(Found::Here(t)) => t,
                _ => panic!(),
            }
        };
        let pw = "seven red tigers";
        let mut dave = make(
            &base.join("home"),
            &mut talk(db.port()),
            ("Dave", pw, ""),
            "",
            None,
        )
        .unwrap();
        let port = a.port();
        let zone = {
            let to = net::quic::Target::read("127.0.0.1", port).unwrap();
            let l = net::quic::connect(to, None).unwrap();
            let began = Instant::now();
            loop {
                if let Some(f) = l.server() {
                    break f;
                }
                assert!(began.elapsed() < Duration::from_secs(10));
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let with = |d: &Account, ticket: Option<Vec<u8>>| {
            let pass = accounts::pilot::Pass { ticket, ..d.pass() };
            Who::Pass(pass.encode())
        };
        // (The line to the database has to stand.)
        until(&mut a, |a| {
            all_text(a).contains("in use") || all_text(a).contains("1 known")
        });
        let no = knock(port, &dave.key, with(&dave, None)).unwrap_err();
        assert!(no.contains("got no ticket"), "{no}");
        let t = dave.ticket(&mut talk(db.port()), &zone).unwrap();
        let in_he_is = knock(port, &dave.key, with(&dave, Some(t.clone())));
        assert_eq!(in_he_is.unwrap().0, "Dave");
        let no = knock(port, &dave.key, with(&dave, Some(t))).unwrap_err();
        assert!(no.contains("no longer good"), "{no}");
        let guest = net::player::Key::at(&base.join("guest.key")).unwrap();
        let eve = knock(port, &guest, Who::Guest("Eve".into()));
        assert_eq!(eve.unwrap().0, "^Eve");
        // To another arena: the same connection, and no ticket any more.
        let t = dave.ticket(&mut talk(db.port()), &zone).unwrap();
        let mut l = enter(port, &dave.key, with(&dave, Some(t)));
        until(&mut a, |a| all_text(a).contains("1 known"));
        let c = l.connection().unwrap();
        let again = net::msg::ToServer::Hello {
            protocol: net::msg::PROTOCOL,
            version: "x".into(),
            arena: 0,
            who: with(&dave, None),
            ship: 0,
            host_secret: 0,
            key: dave.key.id(),
            proof: dave.key.prove(&c),
        };
        std::thread::sleep(Duration::from_millis(300));
        l.send(true, again.encode());
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(1) {
            if let Some(net::link::LinkEvent::Closed(why)) = l.poll() {
                panic!("{why}");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        l.close("");
        // The PFRS is away: nobody can say who he is. He may play all the same, with ^.
        let mut ann = make(
            &base.join("pc"),
            &mut talk(db.port()),
            ("Ann", pw, ""),
            "",
            None,
        )
        .unwrap();
        ann.refresh(&mut talk(db.port())).unwrap();
        drop(db);
        until(&mut a, |a| {
            all_text(a).contains("doesn't answer") || all_text(a).contains("shut down")
        });
        for p in [&dave, &ann] {
            let no = knock(port, &p.key, with(p, None)).unwrap_err();
            assert!(no.contains("can't be reached"), "{no}");
        }
        press(&mut a, Hit::Guests(false));
        let eve = knock(port, &guest, Who::Guest("Dave".into()));
        assert_eq!(eve.unwrap().0, "^Dave");
        press(&mut a, Hit::Guests(true));
        // Another one in its place isn't taken before the owner says so.
        std::fs::remove_dir_all(base.join("db")).unwrap();
        let db = directory::start(&base.join("db"), &set).unwrap();
        // (It looks again after half a minute.)
        until_in(&mut a, 70, |a| {
            all_text(a).contains("another PFRS than before")
        });
        let who = ("Carl", pw, "");
        let mut carl = make(&base.join("lap"), &mut talk(db.port()), who, "", None).unwrap();
        let t = carl.ticket(&mut talk(db.port()), &zone).unwrap();
        assert!(knock(port, &carl.key, with(&carl, Some(t))).is_err());
        press(&mut a, Hit::NewDatabase);
        until_in(&mut a, 70, |a| {
            all_text(a).contains("in use")
                || a.remote
                    .as_ref()
                    .is_some_and(|r| r.pilots.state == "in use")
        });
        let t = carl.ticket(&mut talk(db.port()), &zone).unwrap();
        let in_he_is = knock(port, &carl.key, with(&carl, Some(t)));
        assert_eq!(in_he_is.unwrap().0, "Carl");
        // Nothing in the log opens a door, or says where somebody is.
        let log = a.log.iter().cloned().collect::<Vec<_>>().join("\n");
        assert!(!log.contains("eyJ") && !log.contains("127.0.0.1"), "{log}");
        drop((db, d));
    }

    #[test]
    fn a_zone_that_cant_start_says_why() {
        let (mut a, _) = app("app-twice");
        let good = a.found[0].path.clone();
        a.load(&good);
        write(&mut a, Field::Port, "48650");
        a.start();
        assert!(a.running());
        let mut b = App::new(a.data.clone(), a.places.clone());
        b.load(&good);
        b.start();
        assert!(!b.running());
        assert!(b.question().unwrap().1.contains("already running"));
        // A port that is in use: the next, and it is said.
        let taken = std::net::UdpSocket::bind(("0.0.0.0", 48750)).unwrap();
        drop(a);
        b.press(Hit::No);
        write(&mut b, Field::Port, "48750");
        b.start();
        assert!(b.running(), "{:?}", b.question());
        assert_eq!(b.port(), 48751);
        assert!(all_text(&b).contains("48751  (usually"));
        assert!(b.note().unwrap().contains("in use"));
        drop(taken);
    }
}
