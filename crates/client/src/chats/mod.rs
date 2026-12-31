//! Chats between pilots (owner, 2026-12-26): private ones across zones,
//! kept on this computer until deleted, and channels. The window is opened
//! by the button right of "Game mode details". What is typed in the zone's
//! own chat stays as it was; private lines between pilots and channels go
//! over the line to the pilot database.

pub mod store;
pub mod window;

use crate::chat::{Chat, Kind};
use crate::freeze_log::event;
use crate::lan::pilots;
use accounts::line::{Event, Line};
use accounts::pilot::unix;
use accounts::results::{Game, Played, Signed, Vote};
use accounts::talk::{
    channel_name, plain, Fate, Letter, LetterId, MOST_CHANNELS, MOST_TEXT, MOST_WATCHED,
};
use net::cert::Fingerprint;
use net::msg::{R, W};
use net::player::Id;
use net::veil::{self, Lock};
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use store::Store;

/// Lines of a channel that are kept, while the game runs.
const CHANNEL_LINES: usize = 500;
/// Zones we were in lately, for the database.
const BEEN: usize = 50;
/// A private message is shown in the zone's chat too, if it is no older.
const FRESH: u64 = 120;
/// Lines waiting until we know who somebody is.
const ASKED: usize = 20;
/// (`accounts::book::good_name` takes 24.)
const LONGEST_NAME: usize = 24;
/// Matches kept, should a directory lose them; and the longest one.
const OWN_GAMES: usize = 200;
const MOST_GAME: usize = 60_000;
const NO_LINE: &str = "The pilot database can't be reached just now. Try again in a moment.";

/// The pilot we play as online.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Flown {
    /// The folder of online play.
    pub folder: PathBuf,
    pub directories: Vec<String>,
    /// His book, and he.
    pub who: (Id, Id),
    pub zone: Option<Fingerprint>,
}

pub struct Heard {
    pub time: u64,
    pub from: String,
    pub text: String,
}

pub struct Channel {
    pub name: String,
    pub people: u16,
    pub said: Vec<Heard>,
    pub new: usize,
}

impl Channel {
    fn new(name: String) -> Channel {
        Channel {
            name,
            people: 0,
            said: Vec::new(),
            new: 0,
        }
    }

    fn hear(&mut self, from: &str, text: &str, new: bool) {
        self.said.push(Heard {
            time: unix(),
            from: from.to_owned(),
            text: text.to_owned(),
        });
        if self.said.len() > CHANNEL_LINES {
            self.said.remove(0);
        }
        self.new += usize::from(new);
    }
}

enum Wire {
    No,
    Making(JoinHandle<Result<Line, String>>),
    Up(Box<Line>),
}

pub struct Chats {
    flown: Option<Flown>,
    /// Where his chats are.
    dir: Option<(PathBuf, store::Secret)>,
    /// Letters to be acknowledged that were here already.
    again_here: Vec<LetterId>,
    /// Pilots just ignored or no longer, for the zone's chat.
    ignore_news: Vec<(String, bool)>,
    /// What we said, for the zone's chat: in which channel (0: to one
    /// pilot, in the window), and what.
    spoken: Vec<(usize, String)>,
    /// And to which squad.
    to_squad: Vec<(String, String)>,
    /// Who wrote to us, the newest last, for `::` in the zone's chat.
    wrote: Vec<String>,
    pub store: Option<Store>,
    pub channels: Vec<Channel>,
    /// Matches we were in, with our word on them: the directory gets those it
    /// hasn't (the newest last).
    games: Vec<Played>,
    /// Ours, once the directory told of it.
    pub squad: Option<Channel>,
    /// `?squad...` typed, done one after the other.
    orders: VecDeque<Order>,
    /// The one being done now: where its answer goes, too.
    asked_in: Option<(String, window::View)>,
    /// Commands typed in the window, for the zone's chat to do.
    typed: Vec<String>,
    /// Where in the window the last of them was typed.
    typed_in: Option<window::View>,
    doing: Option<JoinHandle<Result<String, String>>>,
    /// Where the others are. Not in it: we don't know.
    pub places: HashMap<Id, Option<String>>,
    wire: Wire,
    /// When it is tried again, and how long after that.
    again: Instant,
    wait: u64,
    /// Lines for people we know by name only.
    asked: Vec<(String, Ask)>,
    /// Old letters that came just now, for one notice.
    late: usize,
    late_at: Instant,
    /// Whom the database watches for us.
    watched: Vec<Id>,
    /// Who keeps the pilots may have changed: our game looks.
    pub keepers: bool,
    pub window: window::Window,
}

/// A command, and where in the window it was typed, if it was.
type Order = (String, Option<window::View>);

/// What is to be done once we know who a name is.
#[derive(Clone, PartialEq, Eq)]
enum Ask {
    Tell(String),
    /// The same, with a word that it was sent (`?message`).
    Message(String),
    Open,
    Ignore(bool),
}

fn random_id() -> [u8; 16] {
    let r = net::player::random().unwrap_or_default();
    r[..16].try_into().expect("16 of 32")
}

fn connect(f: &Flown, been: Vec<Fingerprint>) -> JoinHandle<Result<Line, String>> {
    let f = f.clone();
    std::thread::spawn(move || {
        let a = pilots::open(&f.folder, f.who)?;
        Line::begin(pilots::talk(&f.folder, &f.directories, &f.who.0)?, &a, been)
    })
}

impl Default for Chats {
    fn default() -> Chats {
        Chats {
            flown: None,
            dir: None,
            again_here: Vec::new(),
            ignore_news: Vec::new(),
            spoken: Vec::new(),
            to_squad: Vec::new(),
            wrote: Vec::new(),
            store: None,
            channels: Vec::new(),
            games: Vec::new(),
            squad: None,
            orders: VecDeque::new(),
            asked_in: None,
            typed: Vec::new(),
            typed_in: None,
            doing: None,
            places: HashMap::new(),
            wire: Wire::No,
            again: Instant::now(),
            wait: 0,
            asked: Vec::new(),
            late: 0,
            keepers: false,
            late_at: Instant::now(),
            watched: Vec::new(),
            window: Default::default(),
        }
    }
}

impl Chats {
    /// Where his chats are, and what they are locked with.
    fn folder(&self) -> Option<(PathBuf, store::Secret)> {
        let f = self.flown.as_ref()?;
        let a = pilots::open(&f.folder, f.who).ok()?;
        let lock = a
            .file_lock()
            .map_err(|e| event(format_args!("ERROR chats: {e}")));
        Some((a.chats(), lock.ok()?))
    }

    fn read_own(&self, name: &str) -> Option<Vec<u8>> {
        let (d, lock) = self.dir.as_ref()?;
        veil::read(&d.join(name), Lock(lock)).ok()
    }

    fn write_own(&self, name: &str, b: &[u8]) {
        if let Some((d, lock)) = &self.dir {
            let _ = veil::write(&d.join(name), Lock(lock), b);
        }
    }

    /// The line stands.
    pub fn is_up(&self) -> bool {
        matches!(&self.wire, Wire::Up(l) if l.is_ready())
    }

    fn line(&mut self) -> Option<&mut Line> {
        match &mut self.wire {
            Wire::Up(l) if l.is_ready() => Some(l),
            _ => None,
        }
    }

    fn been(&self) -> Vec<Fingerprint> {
        let b = self.read_own("been").unwrap_or_default();
        R(&b).list(|r| r.take()).unwrap_or_default()
    }

    fn was_in(&self, z: Fingerprint) {
        let mut all = self.been();
        if all.last() == Some(&z) {
            return;
        }
        all.retain(|x| *x != z);
        all.push(z);
        let from = all.len().saturating_sub(BEEN);
        let w = W(Vec::new()).list(&all[from..], |w, z| w.raw(z));
        self.write_own("been", &w.0);
    }

    fn save_channels(&self) {
        let w = W(Vec::new()).list(&self.channels, |w, c| w.text(&c.name));
        self.write_own("channels", &w.0);
    }

    fn hang_up(&mut self) {
        if let Wire::Up(l) = &mut self.wire {
            l.close();
        }
        self.wire = Wire::No;
        self.places.clear();
        self.watched.clear();
        for c in self.channels.iter_mut().chain(&mut self.squad) {
            c.people = 0;
        }
    }

    /// Every frame. `now`: the pilot we are in the zone we are in. (The
    /// line stays when we leave it.)
    /// `shown`: the window can be seen, if it is open.
    pub fn frame(&mut self, now: Option<Flown>, shown: bool, chat: &mut Chat) {
        let zone = now.as_ref().and_then(|f| f.zone);
        if let Some(f) = now {
            if self.flown.as_ref().is_none_or(|o| o.who != f.who) {
                self.hang_up();
                self.asked.clear();
                self.squad = None;
                self.orders.clear();
                self.window = Default::default();
                self.flown = Some(f);
                (self.again, self.wait) = (Instant::now(), 0);
                let who = self.flown.as_ref().map(|f| f.who.1).unwrap_or_default();
                self.dir = self.folder();
                let dir = self.dir.clone();
                self.store = dir.as_ref().map(|d| Store::open(&d.0, who, d.1));
                let chats = self.store.iter().flat_map(|s| &s.chats);
                let theirs = chats.filter(|c| c.said.iter().any(|l| !l.mine));
                self.wrote = theirs.map(|c| c.name.clone()).collect();
                self.wrote.reverse();
                let ignored = self.store.iter().flat_map(|s| &s.ignored);
                self.ignore_news = ignored.map(|i| (i.1.clone(), true)).collect();
                let b = self.read_own("games").unwrap_or_default();
                self.games = R(&b).list(Played::read).unwrap_or_default();
                let b = self.read_own("channels");
                let names = b.and_then(|b| R(&b).list(|r| r.text(64)));
                self.channels.clear();
                self.set_channels(names.unwrap_or_default());
                if let Some(z) = zone {
                    self.was_in(z);
                }
            } else {
                self.flown = Some(f);
            }
        }
        let Some(f) = &mut self.flown else {
            return;
        };
        let moved = f.zone != zone;
        f.zone = zone;
        if moved || self.window.zone != zone {
            self.window.zone = zone;
            if let Some(z) = zone {
                self.was_in(z);
            }
            if let Some(l) = self.line() {
                l.at(zone);
                if let Some(z) = zone {
                    l.been(z);
                }
            }
        }
        match std::mem::replace(&mut self.wire, Wire::No) {
            Wire::No if Instant::now() >= self.again => {
                if let Some(f) = &self.flown {
                    self.wire = Wire::Making(connect(f, self.been()));
                }
            }
            Wire::No => {}
            Wire::Making(j) if j.is_finished() => match j.join() {
                Ok(Ok(l)) => self.wire = Wire::Up(Box::new(l)),
                Ok(Err(e)) => self.lost(&e),
                Err(_) => self.lost("ERROR it crashed"),
            },
            Wire::Making(j) => self.wire = Wire::Making(j),
            Wire::Up(mut l) => {
                let gone = l.poll(unix());
                let events = std::mem::take(&mut l.events);
                self.wire = Wire::Up(l);
                for e in events {
                    self.happened(e, chat);
                }
                if let Some(why) = gone {
                    self.hang_up();
                    self.lost(&why);
                }
            }
        }
        if self.late > 0 && self.late_at.elapsed() > Duration::from_millis(700) {
            let s = if self.late == 1 { "" } else { "s" };
            let t = format!(
                "{} private message{s} came while you were away. Click Chats.",
                self.late
            );
            chat.add(Kind::Arena, "", &t);
            self.late = 0;
        }
        // Ours look like the others' (owner), wherever they were typed.
        for (i, text) in std::mem::take(&mut self.spoken) {
            let me = chat.me.as_deref().unwrap_or("You");
            if i == 0 {
                let me = me.to_owned();
                chat.add_quiet(Kind::Private, &me, &text);
                continue;
            }
            let me = format!("{i}:{me}");
            chat.add_quiet(Kind::Channel, &me, &text);
        }
        for (squad, text) in std::mem::take(&mut self.to_squad) {
            let me = chat.me.as_deref().unwrap_or("You");
            let t = format!("(#{squad})({me})>{text}");
            chat.add_quiet(Kind::Squad, "", &t);
        }
        // (Before the zone's chat is looked through for commands.)
        for t in std::mem::take(&mut self.typed) {
            let me = chat.me.clone();
            chat.say(&t, me.as_deref().unwrap_or("You"));
        }
        self.see_to_orders(chat);
        for n in std::mem::take(&mut self.wrote) {
            chat.wrote(&n);
        }
        self.put_away(chat);
        self.watch();
        if !shown {
            return;
        }
        // What is on the screen is read.
        if let window::View::With(id) = self.window.view {
            if self.window.open {
                if let Some(until) = self.store.as_mut().and_then(|s| s.read(&id)) {
                    if let Some(l) = self.line() {
                        l.read(id, until);
                    }
                }
            }
        }
        if self.window.open {
            if let Some(c) = self.room_mut() {
                c.new = 0;
            }
        }
    }

    /// The channel (or squad) the window shows.
    fn room_mut(&mut self) -> Option<&mut Channel> {
        match &self.window.view {
            window::View::Channel(n) => self.channels.iter_mut().find(|c| c.name == *n),
            window::View::Squad => self.squad.as_mut(),
            _ => None,
        }
    }

    /// `?squad...`: with the directory, beside the game.
    fn see_to_orders(&mut self, chat: &mut Chat) {
        match self.doing.take() {
            Some(j) if !j.is_finished() => {
                self.doing = Some(j);
                return;
            }
            Some(j) => {
                let (kind, t) = match j.join() {
                    Ok(Ok(t)) => (Kind::Arena, t),
                    Ok(Err(e)) => (Kind::Notice, e),
                    Err(_) => (Kind::Notice, "ERROR it crashed".into()),
                };
                event(format_args!("chats: ?squad command done ({kind:?})"));
                chat.add_quiet(kind, "", &t);
                if let Some((word, view)) = self.asked_in.take() {
                    self.answer(&word, &view, &t);
                }
            }
            None => {}
        }
        let (Some(f), Some((line, view))) = (&self.flown, self.orders.pop_front()) else {
            return;
        };
        let f = f.clone();
        self.asked_in = view.map(|v| (crate::commands::word(&line), v));
        self.doing = Some(std::thread::spawn(move || {
            let _one = pilots::one_at_a_time();
            let mut a = pilots::open(&f.folder, f.who)?;
            let mut t = pilots::talk(&f.folder, &f.directories, &f.who.0)?;
            let done = accounts::squads::command(&mut a, &mut t, &line)?;
            if accounts::squads::changes(&line) {
                // (He needn't wait for that.)
                std::thread::spawn(move || {
                    pilots::bring(&f.folder, &f.directories);
                });
            }
            Ok(done)
        }));
    }

    /// What a command typed in the window came to, where it was typed.
    fn answer(&mut self, word: &str, view: &window::View, text: &str) {
        let c = match view {
            window::View::Channel(n) => self.channels.iter_mut().find(|c| c.name == *n),
            window::View::Squad => self.squad.as_mut(),
            _ => None,
        };
        match c {
            Some(c) => c.hear(word, text, false),
            None if self.window.view == *view => self.window.note = Some(text.to_owned()),
            None => {}
        }
    }

    /// A match we were in is over: our word on it goes to the directory, now
    /// or when it can be reached.
    pub fn played(&mut self, g: Signed<Game>, yes: bool) {
        let Some(f) = &self.flown else { return };
        if !g.has(&f.who.1) || g.encode().len() > MOST_GAME {
            return;
        }
        let Ok(a) = pilots::open(&f.folder, f.who) else {
            return;
        };
        let vote = Vote::new(&g, f.who.1, yes, &a.key);
        let key = g.key();
        self.games.retain(|x| x.game.key() != key);
        self.games.push(Played {
            game: g,
            votes: vec![vote],
        });
        let most = self.games.len().saturating_sub(OWN_GAMES);
        self.games.drain(..most);
        let w = W(Vec::new()).list(&self.games, |w, g| g.write(w));
        self.write_own("games", &w.0);
        if let Some(l) = self.line() {
            l.have(&[key]);
        }
    }

    fn lost(&mut self, why: &str) {
        self.wait = (self.wait * 2).clamp(5, 60);
        self.again = Instant::now() + Duration::from_secs(self.wait);
        event(format_args!(
            "chats: no line to the pilot database ({}); again in {} s",
            // (The words may hold an address.)
            match why {
                "" => "cut off",
                w if w.contains("answer") => "no answer",
                w if w.starts_with("ERROR") => "ERROR it crashed",
                _ => "refused or not found",
            },
            self.wait
        ));
    }

    /// Those in the list, and whoever is looked at.
    fn watch(&mut self) {
        let Some(s) = &self.store else {
            return;
        };
        let mut all: Vec<Id> = s.chats.iter().map(|c| c.with).take(MOST_WATCHED).collect();
        all.sort_unstable();
        if all != self.watched && self.is_up() {
            self.watched.clone_from(&all);
            if let Some(l) = self.line() {
                l.watch(all);
            }
        }
    }

    fn happened(&mut self, e: Event, chat: &mut Chat) {
        match e {
            Event::Ready => {
                event("chats: the line to the pilot database stands");
                self.keepers = true;
                self.wait = 0;
                let zone = self.flown.as_ref().and_then(|f| f.zone);
                let been = self.been();
                let games: Vec<Id> = self.games.iter().map(|g| g.game.key()).collect();
                let names: Vec<_> = self.channels.iter().map(|c| c.name.clone()).collect();
                let open = self.store.as_ref().map(Store::open_letters);
                let (here, there) = open.unwrap_or_default();
                let asked: Vec<_> = self.asked.iter().map(|a| a.0.clone()).collect();
                if let Some(l) = self.line() {
                    l.at(zone);
                    been.into_iter().for_each(|z| l.been(z));
                    if !games.is_empty() {
                        l.have(&games);
                    }
                    if !names.is_empty() {
                        l.channels(names);
                    }
                    l.fates(&there);
                    for letter in here {
                        l.send(letter);
                    }
                    for n in asked {
                        l.who(&n);
                    }
                }
            }
            Event::Letter { letter, name } => {
                let Some(s) = &mut self.store else {
                    return;
                };
                let now = unix();
                let ignored = s.is_ignored(&letter.from);
                let new = s.keep(&letter, &name, now);
                if new && letter.from != s.me {
                    if now.saturating_sub(letter.time) < FRESH {
                        chat.add_quiet(Kind::Private, &name, &letter.text);
                    } else {
                        self.late += 1;
                        self.wrote.push(name.clone());
                        self.late_at = Instant::now();
                    }
                }
                // (New ones when they are on the disk.)
                if !new && (ignored || !s.failed) {
                    self.again_here.push(letter.id);
                }
            }
            Event::Fate { id, fate } => {
                let Some(s) = &mut self.store else {
                    return;
                };
                let with = s.fate(&id, &fate);
                match fate {
                    // The database lost it, or is another one.
                    Fate::Again => {
                        let all = s.chats.iter().map(|c| c.with);
                        let l = all.filter_map(|w| s.letter(&w, &id)).next();
                        if let (Some(letter), Some(l)) = (l, self.line()) {
                            l.send(letter);
                        }
                    }
                    Fate::No(why) | Fate::Later(why) => {
                        let name = with.and_then(|w| s.chat(&w)).map(|c| c.name.clone());
                        let to = name.map_or(String::new(), |n| {
                            format!("Your message to {n} isn't sent yet: ")
                        });
                        chat.add_quiet(Kind::Notice, "", &format!("{to}{why}"));
                    }
                    _ => {}
                }
            }
            Event::Is { asked, id, name } => {
                let (now, later) = std::mem::take(&mut self.asked)
                    .into_iter()
                    .partition(|a: &(String, Ask)| a.0.eq_ignore_ascii_case(&asked));
                self.asked = later;
                let now: Vec<(String, Ask)> = now;
                for (_, a) in now {
                    match a {
                        Ask::Message(t) => {
                            let t = match self.tell_him(id, &name, &t) {
                                Ok(()) => format!("Message to {name} sent."),
                                Err(e) => e,
                            };
                            chat.add_quiet(Kind::Notice, "", &t);
                        }
                        Ask::Tell(t) => {
                            if let Err(e) = self.tell_him(id, &name, &t) {
                                chat.add_quiet(Kind::Notice, "", &e);
                            }
                        }
                        Ask::Open => self.open(id, &name),
                        Ask::Ignore(on) => {
                            if let Some(s) = &mut self.store {
                                s.ignore(id, &name, on);
                            }
                        }
                    }
                }
            }
            Event::NoPilot(n) => {
                let to_ignore = |a: &(String, Ask)| matches!(a.1, Ask::Ignore(_));
                let quiet =
                    (self.asked.iter()).any(|a| a.0.eq_ignore_ascii_case(&n) && to_ignore(a));
                self.asked.retain(|a| !a.0.eq_ignore_ascii_case(&n));
                // (Somebody without a pilot may be ignored too.)
                if quiet {
                    return;
                }
                let t = format!("There is no pilot called {n}.");
                if self.window.view == window::View::New {
                    self.window.note = Some(t);
                } else {
                    chat.add_quiet(Kind::Notice, "", &t);
                }
            }
            Event::Read { with, until } => {
                if let Some(s) = &mut self.store {
                    s.read_until(&with, until);
                }
            }
            Event::Channels(all) => {
                for (name, n) in all {
                    if let Some(c) = self.channels.iter_mut().find(|c| c.name == name) {
                        c.people = n;
                    }
                }
            }
            Event::Heard {
                channel,
                from,
                text,
            } => {
                let at = self.channels.iter().position(|c| c.name == channel);
                let ignored = self.is_ignored(&from, chat);
                if let Some(i) = at.filter(|_| !ignored) {
                    // As the original shows it: the channel's number first.
                    chat.add_quiet(Kind::Channel, &format!("{}:{from}", i + 1), &text);
                    self.channels[i].hear(&from, &text, true);
                }
            }
            Event::Lacks(all) => {
                let lacks = |g: &&Played| all.contains(&g.game.key());
                let some: Vec<Played> = self.games.iter().filter(lacks).cloned().collect();
                event(format_args!(
                    "chats: {} matches told to the directory",
                    some.len()
                ));
                if let Some(l) = self.line() {
                    some.into_iter().for_each(|g| l.game(g));
                }
            }
            Event::MySquad(s) => match s {
                Some((name, people)) => {
                    let c = self
                        .squad
                        .get_or_insert_with(|| Channel::new(String::new()));
                    if c.name != name {
                        *c = Channel::new(name);
                    }
                    c.people = people;
                }
                None => self.squad = None,
            },
            Event::Squad { name, from, text } => {
                if self.is_ignored(&from, chat) {
                    return;
                }
                chat.add_quiet(Kind::Squad, "", &format!("(#{name})({from})>{text}"));
                if let Some(c) = self.squad.as_mut().filter(|c| c.name == name) {
                    c.hear(&from, &text, true);
                }
            }
            Event::Say(all) => {
                for t in all {
                    chat.add_quiet(Kind::Arena, "", &t);
                }
            }
            Event::Places(all) => self.places.extend(all),
        }
    }

    fn is_ignored(&self, from: &str, chat: &Chat) -> bool {
        let ours = self.store.iter().flat_map(|s| &s.ignored).map(|i| &i.1);
        let mut all = ours.chain(&chat.ignored);
        all.any(|n| n.eq_ignore_ascii_case(from))
    }

    pub fn open(&mut self, id: Id, name: &str) {
        if let Some(s) = &mut self.store {
            s.begin(id, name);
        }
        self.window.go(window::View::With(id));
    }

    /// To a pilot we know. It is kept, and leaves when the line stands.
    pub fn tell_him(&mut self, to: Id, name: &str, text: &str) -> Result<(), String> {
        let text = plain(text);
        let s = self.store.as_mut().ok_or(NO_LINE)?;
        if text.is_empty() {
            return Ok(());
        }
        if to == s.me {
            return Err("That is you.".into());
        }
        let l = Letter {
            id: random_id(),
            from: s.me,
            to,
            time: unix(),
            text,
        };
        s.keep(&l, name, unix());
        if let Some(line) = self.line() {
            line.send(l);
        }
        Ok(())
    }

    fn ask(&mut self, name: &str, what: Ask) -> Result<(), String> {
        if self.asked.len() >= ASKED {
            return Err(NO_LINE.into());
        }
        let name = name.trim().to_owned();
        if name.len() > LONGEST_NAME {
            return Err("No pilot has such a long name.".into());
        }
        let Some(l) = self.line() else {
            return Err(NO_LINE.into());
        };
        l.who(&name);
        self.asked.push((name, what));
        Ok(())
    }

    /// To the pilot of that name.
    pub fn tell(&mut self, name: &str, text: &str) -> Result<(), String> {
        let s = self.store.as_ref().ok_or(NO_LINE)?;
        let known = s.chats.iter().find(|c| c.name.eq_ignore_ascii_case(name));
        match known.map(|c| (c.with, c.name.clone())) {
            Some((id, name)) => self.tell_him(id, &name, text),
            None => self.ask(name, Ask::Tell(text.to_owned())),
        }
    }

    pub fn begin(&mut self, name: &str) -> Result<(), String> {
        self.ask(name, Ask::Open)
    }

    /// `;text` goes to the first channel, `;2;text` to the second.
    pub fn speak(&mut self, typed: &str) -> Result<(), String> {
        let (n, text) = match typed.split_once(';') {
            Some((n, t)) if !n.is_empty() && n.len() < 3 => match n.parse::<usize>() {
                Ok(n) => (n, t),
                Err(_) => (1, typed),
            },
            _ => (1, typed),
        };
        let name = n.checked_sub(1).and_then(|n| self.channels.get(n));
        let name = name.map(|c| c.name.clone()).ok_or_else(|| {
            if self.channels.is_empty() {
                "You are in no channel. Type ?chat=NAME to join one.".to_owned()
            } else {
                format!("You have no channel {n}.")
            }
        })?;
        self.speak_in(&name, text)
    }

    pub fn speak_in(&mut self, name: &str, text: &str) -> Result<(), String> {
        let text = plain(text);
        if text.is_empty() {
            return Ok(());
        }
        self.line().ok_or(NO_LINE)?.speak(name, &text);
        if let Some(i) = self.channels.iter().position(|c| c.name == name) {
            self.channels[i].hear("", &text, false);
            self.spoken.push((i + 1, text));
        }
        Ok(())
    }

    /// `#text` goes to our squad, `:#name:text` to that one.
    pub fn speak_to_squad(&mut self, to: &str, text: &str) -> Result<(), String> {
        if !self.is_here() {
            return Err(self.window.missing.text().into());
        }
        let text = plain(text);
        let ours = self.squad.as_ref().map(|s| s.name.clone());
        let mine = to.is_empty() || ours.as_ref().is_some_and(|n| n.eq_ignore_ascii_case(to));
        let name = if mine {
            ours.ok_or("You are not on a squad.")?
        } else {
            to.to_owned()
        };
        let l = self.line().ok_or(NO_LINE)?;
        if text.is_empty() {
            return Ok(());
        }
        l.speak_to_squad(if mine { "" } else { to }, &text);
        if let Some(c) = self.squad.as_mut().filter(|_| mine) {
            c.hear("", &text, false);
        }
        self.to_squad.push((name, text));
        Ok(())
    }

    /// `?chat=a,b`: these and no others.
    fn set_channels(&mut self, names: Vec<String>) {
        let mut old = std::mem::take(&mut self.channels);
        for n in names.iter().filter_map(|n| channel_name(n)) {
            if self.channels.len() >= MOST_CHANNELS || self.channels.iter().any(|c| c.name == n) {
                continue;
            }
            let was = old.iter().position(|c| c.name == n);
            self.channels.push(match was {
                Some(i) => old.remove(i),
                None => Channel::new(n),
            });
        }
    }

    pub fn join(&mut self, names: Vec<String>) {
        self.set_channels(names);
        self.save_channels();
        let all = self.channels.iter().map(|c| c.name.clone()).collect();
        if let Some(l) = self.line() {
            l.channels(all);
        }
    }

    /// Whoever has this name is ignored now, or no longer (`?ignore`).
    pub fn ignore(&mut self, name: &str, on: bool) {
        let Some(s) = &mut self.store else {
            return;
        };
        let chat = s.chats.iter().find(|c| c.name.eq_ignore_ascii_case(name));
        let known = s.ignored.iter().find(|i| i.1.eq_ignore_ascii_case(name));
        self.ignore_news.push((name.to_owned(), on));
        let known = known.cloned().or(chat.map(|c| (c.with, c.name.clone())));
        match known {
            Some((id, name)) => s.ignore(id, &name, on),
            None => {
                let _ = self.ask(name, Ask::Ignore(on));
            }
        }
    }

    /// What is on the disk now is acknowledged; the zone's chat ignores the
    /// same people.
    fn put_away(&mut self, chat: &mut Chat) {
        for (name, on) in std::mem::take(&mut self.ignore_news) {
            chat.ignored.retain(|n| !n.eq_ignore_ascii_case(&name));
            if on {
                chat.ignored.push(name);
            }
        }
        let Some(s) = &mut self.store else {
            return;
        };
        let (mut got, wrong) = s.kept();
        got.append(&mut self.again_here);
        if let Some(e) = wrong {
            event(format_args!("ERROR chats: {e}"));
            chat.add(Kind::Notice, "", &format!("ERROR {e}"));
        }
        if !got.is_empty() {
            if let Some(l) = self.line() {
                l.got(got);
            }
        }
    }

    pub fn new_lines(&self) -> usize {
        self.store.as_ref().map_or(0, Store::new_lines)
            + (self.channels.iter().chain(&self.squad))
                .map(|c| c.new)
                .sum::<usize>()
    }

    /// Commands that are ours; `Some`: what to say to them, if anything.
    pub fn command(&mut self, line: &str) -> Option<Vec<String>> {
        let word = crate::commands::word(line);
        let arg = crate::commands::arg(line).unwrap_or_default().trim();
        if !matches!(
            &word[..],
            "?find" | "?usage" | "?chat" | "?message" | "?messages"
        ) && !accounts::squads::is_command(&word)
        {
            return None;
        }
        if !self.is_here() {
            return Some(vec![format!("{word}: {}", self.window.missing.text())]);
        }
        let mut say = Vec::new();
        let view = self.typed_in.take();
        match &word[..] {
            w if w.starts_with("?squad") => {
                if self.orders.len() < ASKED {
                    self.orders.push_back((line.to_owned(), view));
                }
            }
            "?messages" => {
                let n = self.store.as_ref().map_or(0, Store::new_lines);
                self.window.go(window::View::List);
                say.push(match n {
                    0 => "You have no new messages.".into(),
                    1 => "You have 1 new message.".into(),
                    n => format!("You have {n} new messages."),
                });
            }
            "?message" => match arg.split_once(':') {
                Some((name, text)) if !name.trim().is_empty() && !text.trim().is_empty() => {
                    // (Asked for by name each time: names may be mistyped.)
                    let done = self.ask(name, Ask::Message(text.to_owned()));
                    say.extend(done.err());
                }
                _ => say.push("Type ?message NAME:text.".into()),
            },
            "?chat" if !arg.is_empty() => {
                let names: Vec<String> = arg.split(',').map(str::to_owned).collect();
                self.join(names);
                let all: Vec<_> = self.channels.iter().map(|c| &c.name[..]).collect();
                say.push(if all.is_empty() {
                    "You are in no channel now.".into()
                } else {
                    format!("Your channels: {}", all.join(","))
                });
            }
            "?chat" if self.channels.is_empty() => {
                say.push("You are in no channel. Type ?chat=NAME,NAME to join some.".into());
            }
            _ => match (self.line(), &word[..]) {
                (None, _) => say.push(NO_LINE.into()),
                (Some(l), "?chat") => l.members(),
                (Some(l), "?find") if !arg.is_empty() => l.find(arg),
                (_, "?find") => say.push("Type ?find NAME.".into()),
                (Some(l), _) => l.usage(arg),
            },
        }
        Some(say)
    }

    /// The game ends.
    pub fn close(&mut self) {
        self.hang_up();
    }
}

/// Longest line typed in the window.
pub const LONGEST: usize = MOST_TEXT;

#[cfg(test)]
mod tests {
    use super::window::{Hit, View};
    use super::*;
    use macroquad::prelude::Rect;

    struct Seat {
        chats: Chats,
        chat: Chat,
        flown: Flown,
    }

    impl Seat {
        fn new(base: &std::path::Path, at: &str, book: Id, name: &str) -> Seat {
            let folder = base.join(name);
            let mut t = pilots::talk(std::path::Path::new(""), &[at.to_owned()], &book).unwrap();
            let who = (name, "seven red tigers", "");
            let a = accounts::pilot::make(&folder, &mut t, who, "PC", None).unwrap();
            Seat {
                chats: Chats::default(),
                chat: Chat::default(),
                flown: Flown {
                    folder,
                    directories: vec![at.to_owned()],
                    who: (book, a.id),
                    zone: Some([7; 32]),
                },
            }
        }

        fn frame(&mut self) {
            self.chats
                .frame(Some(self.flown.clone()), true, &mut self.chat);
        }

        fn heard(&self, text: &str) -> bool {
            self.chat.messages.iter().any(|m| m.text.contains(text))
        }

        fn shows(&self, text: &str) -> bool {
            let f = Rect::new(500.0, 133.0, 424.0, 500.0);
            let cells = self.chats.cells(f, unix(), false);
            cells.iter().any(|c| c.text.contains(text))
        }
    }

    #[track_caller]
    fn until(all: &mut [&mut Seat], mut f: impl FnMut(&mut [&mut Seat]) -> bool) {
        for _ in 0..4000 {
            for s in all.iter_mut() {
                s.frame();
            }
            if f(all) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        for s in all.iter() {
            let said = s.chat.messages.iter().map(|m| &m.text[..]);
            println!("{:?}", said.collect::<Vec<_>>());
        }
        panic!("that never came");
    }

    #[test]
    fn two_pilots_chat_across_zones() {
        accounts::lock::light_work();
        let base = std::env::temp_dir().join(format!("sse-chatting-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let set = directory::Settings {
            port: 47420,
            pilots: directory::Pilots::Here,
            ..Default::default()
        };
        let d = directory::start(&base.join("dir"), &set).unwrap();
        let at = format!("127.0.0.1:{}", d.port());
        let link = net::quic::connect_to(
            net::quic::Target::read(&at, 1).unwrap(),
            None,
            net::quic::Reach::Anywhere,
        );
        let t = accounts::pilot::Talk::begin(Box::new(link.unwrap())).unwrap();
        let accounts::pilot::Found::Here(t) = t else {
            panic!()
        };
        let book = t.mark;
        let (mut a, mut b) = (
            Seat::new(&base, &at, book, "Dave"),
            Seat::new(&base, &at, book, "Zed"),
        );
        until(&mut [&mut a, &mut b], |s| s.iter().all(|s| s.chats.is_up()));
        // By name, as `:zed:hello` does; it shows in his zone's chat too.
        a.chats.tell("zed", "hello").unwrap();
        until(&mut [&mut a, &mut b], |s| s[1].heard("hello"));
        assert_eq!(b.chats.new_lines(), 1);
        b.chats.window.go(View::List);
        assert!(b.shows("Dave") && b.shows("1 new"));
        b.chats.press(Hit::Go(View::With(a.flown.who.1)));
        b.frame();
        assert!(b.shows("hello") && b.shows("Dave>") && b.chats.new_lines() == 0);
        // Zed goes offline; Dave writes on. It waits.
        // (Closed as the game does it: all is on the disk then.)
        b.chats.close();
        drop(std::mem::take(&mut b.chats));
        let him = b.flown.who.1;
        a.chats.press(Hit::Go(View::With(him)));
        until(&mut [&mut a], |s| s[0].shows("offline"));
        a.chats.tell_him(him, "Zed", "are you there?").unwrap();
        until(&mut [&mut a], |s| s[0].shows("player currently offline"));
        let mut b2 = Seat {
            chats: Chats::default(),
            chat: Chat::default(),
            flown: b.flown.clone(),
        };
        until(&mut [&mut a, &mut b2], |s| {
            s[1].chats.new_lines() == 1 && !s[0].shows("currently offline")
        });
        b2.chats.press(Hit::Go(View::With(a.flown.who.1)));
        assert!(b2.shows("hello"), "what was said before");
        assert!(b2.shows("are you there?"));
        // Somebody nobody knows; a channel; commands.
        a.chats.command("?message Nobody:hi").unwrap();
        until(&mut [&mut a], |s| s[0].heard("no pilot called Nobody"));
        a.chats.command("?chat=Mates,aces").unwrap();
        b2.chats.command("?chat=mates").unwrap();
        a.chats.press(Hit::Go(View::Channel("mates".into())));
        until(&mut [&mut a, &mut b2], |s| s[0].shows("2 here"));
        a.chats.speak("1;hi mates").unwrap();
        until(&mut [&mut a, &mut b2], |s| s[1].heard("hi mates"));
        // What is written to one pilot in the window shows there as well.
        a.chats.press(Hit::Go(View::With(him)));
        a.chats.write("psst");
        a.frame();
        let last = a.chat.messages.last().unwrap();
        let last = (last.kind, &last.sender[..], &last.text[..]);
        assert_eq!(last, (Kind::Private, "You", "psst"));
        // Ours show in the zone's chat too, also from the window.
        a.chats.press(Hit::Go(View::Channel("mates".into())));
        a.chats.speak_in("mates", "from the window").unwrap();
        a.frame();
        let ours: Vec<_> = (a.chat.messages.iter())
            .filter(|m| m.kind == Kind::Channel)
            .map(|m| format!("{}> {}", m.sender, m.text))
            .collect();
        assert_eq!(ours, ["1:You> hi mates", "1:You> from the window"]);
        assert!(a.chats.speak("3;x").is_err());
        a.chats.command("?find zed").unwrap();
        until(&mut [&mut a, &mut b2], |s| s[0].heard("Zed is online"));
        // Squads: `#` before there is one, commands, chat, the window.
        assert!(a.chats.speak_to_squad("", "x").is_err());
        a.chats.press(Hit::Go(View::List));
        assert!(a.shows("?squadjoin="));
        a.chats.command("?squadcreate=The Aces:tiger").unwrap();
        until(&mut [&mut a, &mut b2], |s| s[0].shows("1 online"));
        // (Its answer comes on a line of its own.)
        until(&mut [&mut a, &mut b2], |s| {
            s[0].heard("successfully created") && s[0].shows("#The Aces")
        });
        b2.chats.command("?squadjoin=the aces:lion").unwrap();
        b2.chats.command("?squadjoin=the aces:tiger").unwrap();
        until(&mut [&mut a, &mut b2], |s| s[0].shows("2 online"));
        until(&mut [&mut a, &mut b2], |s| {
            s[1].heard("Invalid password") && s[1].heard("successfully changed")
        });
        until(&mut [&mut a, &mut b2], |s| s[1].chats.squad.is_some());
        let before = b2.chats.new_lines();
        a.chat.send_line("#hi aces");
        for s in std::mem::take(&mut a.chat.sent) {
            assert_eq!((s.kind, s.to), (Kind::Squad, None));
            a.chats.speak_to_squad("", &s.text).unwrap();
        }
        until(&mut [&mut a, &mut b2], |s| {
            s[1].heard("(#The Aces)(Dave)>hi aces")
        });
        assert!(a.heard("(#The Aces)(You)>hi aces"));
        assert_eq!(b2.chats.new_lines(), before + 1);
        b2.chats.press(Hit::Go(View::Squad));
        b2.frame();
        assert!(b2.shows("Dave>") && b2.shows("hi aces") && b2.chats.new_lines() == before);
        b2.chats.write("hello Dave");
        until(&mut [&mut a, &mut b2], |s| {
            s[0].heard("(#The Aces)(Zed)>hello Dave")
        });
        // Commands work in the window as well, and nobody else reads them.
        b2.chats.write("?squadlist");
        until(&mut [&mut a, &mut b2], |s| {
            for l in std::mem::take(&mut s[1].chat.local_commands) {
                s[1].chats.command(&l).unwrap();
            }
            s[1].shows("Members: Dave, Zed")
        });
        assert!(b2.heard("Members: Dave, Zed") && b2.shows("?squadlist>"));
        assert!(!a.shows("?squadlist") && !a.heard("?squadlist"));
        a.chats.command("?squadkick zed").unwrap();
        until(&mut [&mut a, &mut b2], |s| s[1].chats.squad.is_none());
        // A match both were in: each one's word on it reaches the directory.
        let zone = net::cert::Identity::make().unwrap();
        let one = |s: &Seat, name: &str| accounts::results::Entrant {
            pilot: Some(s.flown.who.1),
            name: name.into(),
            ..Default::default()
        };
        let g = Game {
            kind: "Base Duel".into(),
            start: unix(),
            entrants: vec![one(&a, "Dave"), one(&b2, "Zed")],
            ..Default::default()
        };
        let g = Signed::new(g, &zone).unwrap();
        a.chats.played(g.clone(), true);
        b2.chats.played(g.clone(), false);
        let world = crate::world_records::Directories {
            folder: a.flown.folder.clone(),
            addresses: vec![at.clone()],
        };
        until(&mut [&mut a, &mut b2], |_| {
            let t = world.pilot("zed").join().unwrap().unwrap();
            t.games.first().is_some_and(|g| g.sure == (1, 1, 2))
        });
        let p = world.game(g.key()).join().unwrap().unwrap().unwrap();
        let lines = crate::world_records::game_lines(&p, None);
        assert!(lines.iter().any(|l| l.text == "DENIED by: Zed"));
        // Ignored, then deleted; both last.
        b2.chats.press(Hit::Go(View::With(a.flown.who.1)));
        b2.chats.press(Hit::Ignore);
        a.chats.tell("Zed", "pest").unwrap();
        a.chats.tell("Zed", "pest again").unwrap();
        for _ in 0..100 {
            a.frame();
            b2.frame();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!b2.shows("pest") && !b2.heard("pest"));
        b2.chats.press(Hit::Delete);
        b2.chats.press(Hit::Sure);
        assert!(b2.chats.store.as_ref().unwrap().chats.is_empty());
        // The database is gone for a while: what is written then leaves later.
        drop(d);
        until(&mut [&mut a], |s| !s[0].chats.is_up());
        a.chats.press(Hit::Go(View::With(him)));
        a.chats.tell_him(him, "Zed", "later").unwrap();
        assert!(a.shows("(not sent yet)"));
        b2.chats.ignore("Dave", false);
        let _d = directory::start(&base.join("dir"), &set).unwrap();
        a.chats.again = Instant::now();
        b2.chats.again = Instant::now();
        until(&mut [&mut a, &mut b2], |s| s[1].heard("later"));
        a.chats.close();
        b2.chats.close();
        let _ = std::fs::remove_dir_all(&base);
    }

    /// Two directories with the same pilots that aren't linked: the squad is
    /// told to one, and the other, which the zone asks, knows it too.
    #[test]
    fn a_squad_reaches_directories_that_are_not_linked() {
        accounts::lock::light_work();
        let base = std::env::temp_dir().join(format!("sse-unlinked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let start = |dir: &str, port| {
            let set = directory::Settings {
                port,
                pilots: directory::Pilots::Here,
                ..Default::default()
            };
            directory::start(&base.join(dir), &set).unwrap()
        };
        let book = |at: &str| {
            let to = net::quic::Target::read(at, 1).unwrap();
            let link = net::quic::connect_to(to, None, net::quic::Reach::Anywhere).unwrap();
            match accounts::pilot::Talk::begin(Box::new(link)).unwrap() {
                accounts::pilot::Found::Here(t) => t.mark,
                _ => panic!(),
            }
        };
        let one = start("one", 47424);
        let at = format!("127.0.0.1:{}", one.port());
        let mut a = Seat::new(&base, &at, book(&at), "Dave");
        drop(one);
        // The other one got a copy of the pilots, once.
        for f in ["people.bin", "lodges.bin"] {
            std::fs::create_dir_all(base.join("two/pilots")).unwrap();
            let from = base.join("one/pilots").join(f);
            std::fs::copy(from, base.join("two/pilots").join(f)).unwrap();
        }
        let (_one, two) = (start("one", 47424), start("two", 47425));
        let other = format!("127.0.0.1:{}", two.port());
        a.flown.directories.push(other.clone());
        until(&mut [&mut a], |s| s[0].chats.is_up());
        a.chats.press(Hit::Go(View::List));
        a.chats.command("?squadcreate=The Aces:tiger");
        until(&mut [&mut a], |s| s[0].shows("1 online"));
        let began = Instant::now();
        let squad = || {
            let mut t = pilots::talk(
                &base.join("x"),
                std::slice::from_ref(&other),
                &a.flown.who.0,
            )
            .unwrap();
            let mut me = pilots::open(&a.flown.folder, a.flown.who).unwrap();
            accounts::squads::command(&mut me, &mut t, "?squad").unwrap()
        };
        while squad() != "Squad: The Aces" {
            assert!(began.elapsed().as_secs() < 20, "it never heard of it");
            std::thread::sleep(Duration::from_millis(50));
        }
        a.chats.close();
        // Both are gone, and a new one is there that knows nobody: his game
        // brings him along, and his squad.
        drop((_one, two));
        let _three = start("three", 47426);
        let new = ["127.0.0.1:47426".to_owned()];
        let (folder, his) = (&a.flown.folder, &a.flown.who.0);
        assert!(pilots::talk(folder, &new, his).is_err());
        pilots::news(folder, &new);
        let mut t = pilots::talk(folder, &new, his).unwrap();
        let mut me = pilots::open(folder, a.flown.who).unwrap();
        let s = accounts::squads::command(&mut me, &mut t, "?squad").unwrap();
        assert_eq!(s, "Squad: The Aces");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn it_says_what_is_missing() {
        let mut c = Chats::default();
        let f = Rect::new(500.0, 133.0, 424.0, 500.0);
        // (The button is there without a pilot too.)
        assert!(c.click((890.0, 12.0), 1024.0, f, 0) && c.window.open);
        let text = |c: &Chats| {
            let all = c.cells(f, 0, false).into_iter().map(|c| c.text);
            all.collect::<Vec<_>>().join(" ")
        };
        c.window.missing = window::Missing::Database;
        assert!(text(&c).contains("Directory Database Host"), "{}", text(&c));
        assert!(c.command("?find x").unwrap()[0].contains("Directory Database Host"));
        c.window.missing = window::Missing::Pilot;
        assert!(text(&c).contains("Your pilot..."));
    }

    #[test]
    fn the_button_and_the_window_fit() {
        // The owner's screenshot: 1541 wide, from 133 to 688.
        let f = Chats::area(1541.0, 688.0);
        assert_eq!((f.x, f.y, f.w, f.y + f.h), (1113.0, 133.0, 424.0, 688.0));
    }
}
