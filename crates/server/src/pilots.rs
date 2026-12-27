//! The pilots a public zone knows: its own copy of the book its directory
//! uses. It is fetched here, checked, and asked at the door ([`Roll`]).

use crate::arena::House;
use crate::played::Played;
use accounts::board::zone_line;
use accounts::book::{Against, Copy, Deed, Entry, Keepers, Who, WAIT};
use accounts::pilot::{believed, unix, Pass, Wanted};
use accounts::say::{proven_book, Say, Tell};
use accounts::shelf::Shelf;
use accounts::talk::{Down, Up};
use net::cert::Identity;
use net::directory::PORT;
use net::link::{Link, LinkEvent};
use net::player::Id;
use net::quic::{connect_to, is_home, Reach, Target};
use net::veil::{self, Lock};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard};

/// The book is asked for news this often.
const EVERY: u32 = 1500;
/// A directory without an answer is tried again.
const AGAIN: u32 = 3000;
/// For one answer.
const PATIENCE: u32 = 1500;

/// So long a backup that waits is told of us, before the next is tried.
const HELLO: u32 = 1000;
/// Between two addresses of the same book.
const NEXT: u32 = 200;

/// How often the zone is looked at for who is in it.
const LOOK: u32 = 100;
/// Lines of time played sent at once.
const AT_ONCE: usize = accounts::board::SESSIONS;

const WAITS: &str = "The pilot database is away. Its backup takes over soon.";

pub use net::control::PilotsNow;

struct Inner {
    copy: Option<Copy>,
    /// Requests seen or stopped since it was saved.
    changed: bool,
    now: PilotsNow,
    /// Another database than ours answers there.
    other: Option<Id>,
    /// Since when nobody who keeps the book is found.
    missing: Option<u64>,
}

pub struct Roll {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// The book's file. (Apart: a slow disk must not hold up the arenas.)
    shelf: Mutex<Option<Shelf>>,
    /// Who has no account may come in.
    guests: AtomicBool,
    /// The owner changed something: don't wait until the next try.
    now: AtomicBool,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_id(t: &str) -> Option<Id> {
    let t = t.trim();
    let mut id = [0; 32];
    if t.len() != 64 || !t.is_ascii() {
        return None;
    }
    for (i, b) in id.iter_mut().enumerate() {
        *b = u8::from_str_radix(&t[2 * i..2 * i + 2], 16).ok()?;
    }
    Some(id)
}

/// Somebody at the door, as the zone takes him.
#[derive(Debug, PartialEq, Eq)]
pub enum Taken {
    /// The zone knows no pilots: names are as they are typed.
    AsTyped(String),
    /// Without an account.
    Guest(String),
    /// What he must know at once, in words.
    Pilot {
        id: Id,
        name: String,
        warnings: Vec<String>,
        /// The requests themselves: the database may not tell him.
        asks: Vec<Entry>,
    },
}

/// "2 January"
pub fn day(unix: u64) -> String {
    let months = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    // (Howard Hinnant's days-to-date.)
    let z = (unix / 86_400) as i64 + 719_468;
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let d = doy - (153 * mp + 2) / 5 + 1;
    format!("{d} {}", months[(m - 1) as usize])
}

/// A request in words, for the pilot it is about.
pub fn warning(name: &str, deed: &Deed, due: u64) -> String {
    let what = match deed {
        Deed::Words(_) => "Recovery words were set",
        _ => "Somebody asked for a new password",
    };
    format!(
        "WARNING: {what} for {name} on {}. It counts on {}. If this wasn't you, type ?password, open \
         your pilot and press [Stop this].",
        day(due.saturating_sub(WAIT)),
        day(due)
    )
}

/// (Who is in it is nobody's business.)
impl std::fmt::Debug for Roll {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Roll(..)")
    }
}

impl Roll {
    pub fn open(dir: &Path, guests: bool) -> (Roll, Vec<String>) {
        let mut log = Vec::new();
        let id = veil::read_text(&dir.join("database.txt"), Lock::default());
        let (mut mended, mut file) = (false, None);
        let copy = id.ok().and_then(|t| read_id(&t)).and_then(|id| {
            let (shelf, book, all, wrong) = match Shelf::open(&dir.join("pilots.bin"), id, None) {
                Ok(s) => s,
                Err(e) => {
                    log.push(format!("ERROR {e}"));
                    return None;
                }
            };
            log.extend(wrong);
            let memory = veil::read(&dir.join("requests.bin"), Lock::default()).unwrap_or_default();
            let (c, m) = Copy::load(book, &all, &memory, unix());
            if m && !all.is_empty() {
                log.push("pilots: it wasn't kept when some requests were seen: from now".into());
            }
            (mended, file) = (m, Some(shelf));
            Some(c)
        });
        let now = PilotsNow {
            guests,
            knows: copy.is_some(),
            pilots: copy.as_ref().map_or(0, |c| c.book.pilots() as u32),
            ..Default::default()
        };
        let missing = veil::read_text(&dir.join("missing.txt"), Lock::default());
        let missing = missing.ok().and_then(|t| t.trim().parse().ok());
        let roll = Roll {
            dir: dir.to_owned(),
            inner: Mutex::new(Inner {
                copy,
                changed: mended,
                now,
                other: None,
                missing,
            }),
            shelf: Mutex::new(file),
            guests: AtomicBool::new(guests),
            now: AtomicBool::new(false),
        };
        (roll, log)
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Which book, if any, and whether guests may come in: for the games.
    pub fn about(&self) -> (Option<Id>, bool) {
        let id = self.inner().copy.as_ref().map(|c| c.book.id);
        (id, id.is_none() || self.guests.load(Relaxed))
    }

    pub fn now(&self) -> PilotsNow {
        self.inner().now.clone()
    }

    pub fn set_guests(&self, may: bool) {
        self.guests.store(may, Relaxed);
        self.inner().now.guests = may;
    }

    /// Who has this key (proven already) and brings this pass along. `Err`:
    /// he doesn't get in, and why.
    pub fn take(&self, key: &Id, name: &str, pass: Option<&Pass>) -> Result<Taken, String> {
        // ("^" in front is the zone's to give.)
        let typed = crate::name::clean(name.trim_start_matches(['^', ' ']));
        let now = unix();
        let mut i = self.inner();
        let Some(c) = &mut i.copy else {
            return Ok(Taken::AsTyped(typed));
        };
        let mut stopped = false;
        if let Some(p) = pass {
            if let Some(k) = Keepers::read(&c.book.id, &p.keepers) {
                c.bring(&p.entries, &k, now);
            }
            // (The game sends no more.)
            for s in p.stops.iter().take(8) {
                stopped |= c.stop(s, now);
            }
        }
        let who = c.who(key, now);
        let taken = match who {
            Who::Pilot { id, name } => Ok(Taken::Pilot {
                warnings: (c.open(&id, now).iter())
                    .map(|o| warning(&name, &o.deed, o.due))
                    .collect(),
                asks: c.signed_asks(&id, now),
                id,
                name,
            }),
            // His own request, but younger here than at the database.
            Who::Not {
                name,
                from: Some(t),
            } => Err(format!(
                "This zone heard of {name}'s new password only lately, so it counts here from {} on. \
                 Until then it takes his old computers.",
                day(t)
            )),
            Who::Not { name, .. } => Err(format!(
                "This computer isn't on {name}'s list of computers. In the hangar open Zones, \
                 \"Directories...\", \"Your pilot\", and enter name and password again."
            )),
            Who::Guest if !self.guests.load(Relaxed) => Err(
                "This zone is only for pilots with an account. In the hangar open Zones, \"Directories...\", \"Your pilot\", to make one."
                    .into(),
            ),
            Who::Guest => {
                let mut n = format!("^{}", if typed.is_empty() { "Player" } else { &typed });
                n.truncate(crate::name::LONGEST);
                Ok(Taken::Guest(n))
            }
        };
        i.changed |= stopped || pass.is_some_and(|p| !p.entries.is_empty());
        taken
    }

    /// The pilot of that name.
    pub fn named(&self, name: &str) -> Option<Id> {
        self.inner().copy.as_ref()?.book.named(name)
    }

    /// A rule with names of pilots (`zones::rights`: "pilot = - Dave"): who
    /// they are is put in. Also the first name nobody has.
    pub fn who_is_who(&self, rule: &str) -> (String, Option<String>) {
        let mut unknown = None;
        let line = |l: &str| {
            let Some(name) = l.strip_prefix("pilot = - ") else {
                return format!("{l}\n");
            };
            match self.named(name) {
                Some(id) => format!("pilot = {} {name}\n", hex(&id)),
                None => {
                    unknown.get_or_insert(name.to_owned());
                    format!("{l}\n")
                }
            }
        };
        let all = rule.lines().map(line).collect();
        // (Before the first copy came nobody can say.)
        (all, unknown.filter(|_| self.inner().copy.is_some()))
    }

    /// What it knows beside the book, on the disk.
    pub fn save(&self) -> Result<(), String> {
        let mut i = self.inner();
        if !i.changed {
            return Ok(());
        }
        i.changed = false;
        let Some(c) = &i.copy else {
            return Ok(());
        };
        let m = c.memory();
        drop(i);
        veil::write(&self.dir.join("requests.bin"), Lock::default(), &m).inspect_err(|_| {
            self.inner().changed = true;
        })
    }

    fn shelf(&self) -> MutexGuard<'_, Option<Shelf>> {
        self.shelf.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The first database, or another in its place (the owner says so).
    fn follow(&self, id: Id) -> Result<(), String> {
        let mut i = self.inner();
        i.copy = None;
        *self.shelf() = None;
        // (The old one is kept beside it.)
        for f in ["pilots.bin", "requests.bin"] {
            let f = self.dir.join(f);
            let _ = std::fs::rename(&f, f.with_extension("old"));
        }
        veil::write(
            &self.dir.join("database.txt"),
            Lock::default(),
            hex(&id).as_bytes(),
        )?;
        let (shelf, _, _, _) = Shelf::open(&self.dir.join("pilots.bin"), id, None)?;
        *self.shelf() = Some(shelf);
        let c = Copy::new(id);
        // (So that a crash before we have it all is told from later ones.)
        veil::write(&self.dir.join("requests.bin"), Lock::default(), &c.memory())?;
        i.copy = Some(c);
        i.other = None;
        i.now.changed = false;
        i.now.pilots = 0;
        i.now.state = "being fetched".into();
        self.now.store(true, Relaxed);
        Ok(())
    }

    /// Whoever keeps the book was heard just now; or he was looked for in
    /// vain everywhere.
    fn hears(&self, there: bool) {
        let mut i = self.inner();
        match (there, i.missing) {
            (true, Some(_)) => i.missing = None,
            (false, None) => i.missing = Some(unix()),
            _ => return,
        }
        let t = i.missing;
        drop(i);
        let at = self.dir.join("missing.txt");
        match t {
            Some(t) => {
                let _ = veil::write(&at, Lock::default(), t.to_string().as_bytes());
            }
            None => {
                let _ = std::fs::remove_file(&at);
            }
        }
    }

    /// Another goes on with the book from this entry: ours after it go.
    fn cut(&self, line: &Keepers, from: u32) -> Result<(), String> {
        let mut i = self.inner();
        let Some(c) = &mut i.copy else {
            return Ok(());
        };
        if from >= c.book.count() {
            return Ok(());
        }
        let (id, whole, memory) = (c.book.id, c.caught_up, c.memory());
        let mut file = self.shelf();
        *file = None;
        let at = self.dir.join("pilots.bin");
        let (_, _, all, _) = Shelf::open(&at, id, None)?;
        Shelf::rewrite(&at, &all[..line.cut_of(&all, from)])?;
        let (shelf, book, all, _) = Shelf::open(&at, id, None)?;
        *file = Some(shelf);
        let (mut new, _) = Copy::load(book, &all, &memory, unix());
        new.caught_up = whole;
        *c = new;
        i.changed = true;
        Ok(())
    }

    /// The database that answers now is the right one.
    pub fn accept_other(&self) -> Result<(), String> {
        let other = self.inner().other;
        other.map_or(Ok(()), |id| self.follow(id))
    }
}

enum Step {
    Which,
    /// A backup answered: it knows of us until then.
    Hello(u32),
    Entries,
    /// Until then nothing is asked.
    Rest(u32),
}

/// Fetches the book.
pub struct Clerk {
    pub roll: std::sync::Arc<Roll>,
    link: Option<Box<dyn Link>>,
    /// Whom the link leads to: the directory, or the one it sent us to.
    to: String,
    sent: Option<String>,
    /// The zone's directory, and which of the addresses is tried.
    directory: String,
    turn: usize,
    step: Step,
    since: u32,
    again: Option<u32>,
    played: Option<Played>,
    house: std::sync::Arc<House>,
    id: Identity,
    name: String,
    /// The database knows this zone, and who is in it.
    known: bool,
    greeted: bool,
    /// Time played it has, up to this number; `None` while more is on its way.
    has: Option<u64>,
    /// Why stays can't be written.
    unkept: Option<String>,
    pub log: Vec<String>,
}

impl Clerk {
    /// `zone`: who it is, and its name.
    pub fn new(
        roll: std::sync::Arc<Roll>,
        house: std::sync::Arc<House>,
        zone: (&Identity, &str),
    ) -> Clerk {
        let mut log = Vec::new();
        let played = Played::open(&roll.dir, zone.0.clone());
        let played = played.map_err(|e| log.push(format!("ERROR {e}"))).ok();
        Clerk {
            played,
            house,
            id: zone.0.clone(),
            name: zone.1.to_owned(),
            known: false,
            greeted: false,
            has: None,
            unkept: None,
            roll,
            link: None,
            to: String::new(),
            sent: None,
            directory: String::new(),
            turn: 0,
            step: Step::Which,
            since: 0,
            again: None,
            log,
        }
    }

    /// `directory`: the zone's first one.
    pub fn tick(&mut self, now: u32, directory: Option<&str>) {
        if now.is_multiple_of(500) {
            if let Err(e) = self.roll.save() {
                self.log.push(format!("ERROR {e}"));
            }
        }
        if now.is_multiple_of(LOOK) {
            self.look();
        }
        let Some(directory) = directory else {
            self.hang_up();
            self.sent = None;
            self.roll.inner().now.state = String::new();
            return;
        };
        if self.directory != directory {
            self.hang_up();
            (self.sent, self.turn) = (None, 0);
            directory.clone_into(&mut self.directory);
        }
        if self.roll.now.swap(false, Relaxed) {
            self.again = None;
        }
        if self.link.is_none() {
            if self.again.is_some_and(|t| (now.wrapping_sub(t) as i32) < 0) {
                return;
            }
            let all = self.places();
            self.begin(&all[self.turn % all.len()], now);
            return;
        }
        if let Err(why) = self.hear(now) {
            self.hang_up();
            self.sent = None;
            let wait = self.next();
            self.again = Some(now.wrapping_add(wait));
            self.tell(&why);
        }
    }

    /// An address in the book must not lead a zone out there into its home.
    pub fn reach(&self) -> Reach {
        match Target::read(&self.directory, PORT) {
            Ok(Target::At(a)) if is_home(a.ip()) => Reach::Anywhere,
            _ => Reach::Outside,
        }
    }

    /// Where the book may be: the zone's directory first, then whoever keeps
    /// it or waits to, as the book says.
    pub fn places(&self) -> Vec<String> {
        let mut all = vec![self.directory.clone()];
        let i = self.roll.inner();
        let more = i.copy.iter().flat_map(|c| c.book.keepers.addresses());
        all.extend(more.filter(|a| *a != self.directory));
        all
    }

    /// The next one; how long until then.
    fn next(&mut self) -> u32 {
        let n = self.places().len();
        self.turn = (self.turn + 1) % n;
        if self.turn == 0 {
            self.roll.hears(false);
            AGAIN
        } else {
            NEXT
        }
    }

    fn tell(&mut self, state: &str) {
        let mut i = self.roll.inner();
        if i.now.state != state {
            state.clone_into(&mut i.now.state);
            // (Not where: that may be somebody's home.)
            self.log.push(format!("pilots: {state}"));
        }
    }

    /// Who is in the zone, for `?find` and time played.
    fn look(&mut self) {
        let Some(p) = &mut self.played else {
            return;
        };
        let mut all = self.house.keys();
        {
            // (Guests aren't pilots.)
            let i = self.roll.inner();
            let book = i.copy.as_ref().map(|c| &c.book);
            all.retain(|id| book.is_some_and(|b| b.has(id)));
        }
        let (here, gone) = p.here(&all, unix());
        if let Err(e) = p.save() {
            let line = format!("ERROR {e}");
            // (Every second otherwise.)
            if self.unkept.as_ref() != Some(&line) {
                self.log.push(line.clone());
            }
            self.unkept = Some(line);
        }
        if !self.known {
            return;
        }
        if !here.is_empty() || !gone.is_empty() {
            self.say(&Up::People {
                all: false,
                here,
                gone,
            });
        }
        self.send_played();
    }

    fn send_played(&mut self) {
        let (Some(p), Some(has)) = (&mut self.played, self.has) else {
            return;
        };
        let all = p.after(has, AT_ONCE);
        if !all.is_empty() {
            self.has = None;
            self.say(&Up::Sessions(all));
        }
    }

    fn say(&mut self, u: &Up) {
        if let Some(l) = &mut self.link {
            l.send(true, Say::Line(u.encode()).encode());
        }
    }

    /// The zone stops.
    pub fn shut_down(&mut self) -> Result<(), String> {
        self.roll.save()?;
        self.played.as_mut().map_or(Ok(()), |p| p.close(unix()))?;
        self.send_played();
        Ok(())
    }

    fn hang_up(&mut self) {
        (self.known, self.greeted, self.has) = (false, false, None);
        if let Some(mut l) = self.link.take() {
            l.close("");
        }
        self.again = None;
    }

    fn begin(&mut self, directory: &str, now: u32) {
        let reach = |d: &Target| match d {
            Target::At(a) if is_home(a.ip()) => Reach::Anywhere,
            _ => Reach::Outside,
        };
        let made = Target::read(directory, PORT).and_then(|d| match &self.sent {
            // A stranger's word must not lead us into our own home.
            Some(other) => connect_to(Target::read(other, PORT)?, None, reach(&d)),
            None if directory == self.directory => connect_to(d, None, Reach::Anywhere),
            None => connect_to(d, None, self.reach()),
        });
        match made {
            Ok(mut l) => {
                l.send(true, Say::Which.encode());
                directory.clone_into(&mut self.to);
                self.link = Some(Box::new(l));
                (self.step, self.since) = (Step::Which, now);
            }
            Err(e) => {
                self.sent = None;
                let wait = self.next();
                self.again = Some(now.wrapping_add(wait));
                self.tell(&e);
            }
        }
    }

    fn hear(&mut self, now: u32) -> Result<(), String> {
        let Some(l) = &mut self.link else {
            return Ok(());
        };
        let silent = "The pilot database doesn't answer. Trying again.";
        let m = match l.poll() {
            Some(LinkEvent::Message(m)) => m,
            Some(LinkEvent::Closed(why)) if why.is_empty() || why.starts_with("No answer") => {
                return Err(silent.into())
            }
            Some(LinkEvent::Closed(why)) => return Err(net::directory::plain(&why, 200)),
            None => {
                match self.step {
                    Step::Rest(until) if now.wrapping_sub(until) as i32 >= 0 => {
                        let n = self.count();
                        self.ask(&Say::Entries(n), Step::Entries, now);
                    }
                    Step::Hello(until) if now.wrapping_sub(until) as i32 >= 0 => {
                        return Err(WAITS.into());
                    }
                    Step::Rest(_) | Step::Hello(_) => {}
                    _ if now.wrapping_sub(self.since) >= PATIENCE => return Err(silent.into()),
                    _ => {}
                }
                return Ok(());
            }
        };
        let m = Tell::decode(&m);
        if let Some(Tell::Line(b)) = &m {
            match Down::decode(b) {
                Some(Down::Welcome) => {
                    let here = self.played.as_ref().map(Played::all);
                    self.known = true;
                    self.say(&Up::People {
                        all: true,
                        here: here.unwrap_or_default(),
                        gone: Vec::new(),
                    });
                }
                Some(Down::GotSessions(n)) => {
                    self.has = Some(n);
                    self.send_played();
                }
                _ => {}
            }
            return Ok(());
        }
        match (m, &self.step) {
            (
                Some(Tell::Book {
                    id,
                    key,
                    proof,
                    spare,
                    keepers,
                    ..
                }),
                Step::Which,
            ) => {
                let c = l.connection().unwrap_or_default();
                let line = Keepers::read(&id, &keepers);
                let line = line.filter(|k| spare || k.keeper() == key);
                let Some(line) = line.filter(|_| proven_book(&key, &c, &proof)) else {
                    return Err("The pilot database couldn't prove which one it is.".into());
                };
                if !accounts::official::is_good(&id) {
                    return Err(accounts::pilot::STRANGE.into());
                }
                let known = self.roll.about().0;
                match known {
                    Some(k) if k != id => {
                        let mut i = self.roll.inner();
                        (i.other, i.now.changed) = (Some(id), true);
                        return Err(
                            "Another pilot database answers there than the one this zone knows. \
                             The zone goes on with the pilots it knows."
                                .into(),
                        );
                    }
                    Some(_) => {
                        let mut i = self.roll.inner();
                        (i.other, i.now.changed) = (None, false);
                    }
                    None if spare => {}
                    None => {
                        self.roll.follow(id)?;
                        self.log
                            .push("pilots: this zone has a pilot database".into());
                    }
                }
                if spare {
                    let hello = zone_line(&self.id, &c, &self.name)?;
                    self.say(&hello);
                    self.step = Step::Hello(now.wrapping_add(HELLO));
                    return Ok(());
                }
                self.goes_on(&line)?;
                let n = self.count();
                self.ask(&Say::Entries(n), Step::Entries, now);
            }
            (Some(Tell::Elsewhere(a)), Step::Which) if self.sent.is_none() => {
                self.hang_up();
                self.sent = Some(a);
            }
            (Some(Tell::Entries { all, more }), Step::Entries) => {
                let step = if more && !all.is_empty() {
                    Step::Entries
                } else {
                    Step::Rest(now.wrapping_add(EVERY))
                };
                self.put(&all, !more)?;
                self.roll.hears(true);
                if matches!(step, Step::Entries) {
                    let n = self.count();
                    self.ask(&Say::Entries(n), Step::Entries, now);
                } else {
                    self.step = step;
                    self.tell("in use");
                    if !std::mem::replace(&mut self.greeted, true) {
                        let c = self.link.as_ref().and_then(|l| l.connection());
                        let hello = zone_line(&self.id, &c.unwrap_or_default(), &self.name)?;
                        self.say(&hello);
                    }
                }
            }
            (Some(Tell::No(why)), _) => return Err(why),
            _ => return Err("The pilot database answered something this zone can't read.".into()),
        }
        Ok(())
    }

    /// May this one keep the book? Then we follow.
    fn goes_on(&mut self, line: &Keepers) -> Result<(), String> {
        let i = self.roll.inner();
        let Some(c) = &i.copy else {
            return Ok(());
        };
        let ours = Wanted {
            keepers: c.book.keepers.clone(),
            missing: i.missing,
        };
        drop(i);
        believed(&ours, line, unix())?;
        if let Against::Newer(cut) | Against::Revived(cut) = ours.keepers.against(line) {
            if ours.keepers.takes() < line.takes() {
                self.log
                    .push("pilots: another computer keeps the pilot database now".into());
            }
            self.roll.cut(line, cut)?;
        }
        Ok(())
    }

    fn ask(&mut self, s: &Say, step: Step, now: u32) {
        if let Some(l) = &mut self.link {
            l.send(true, s.encode());
        }
        (self.step, self.since) = (step, now);
    }

    fn count(&self) -> u32 {
        let i = self.roll.inner();
        i.copy.as_ref().map_or(0, |c| c.book.count())
    }

    fn put(&mut self, all: &[Entry], end: bool) -> Result<(), String> {
        let now = unix();
        let mut good = 0;
        let mut wrong = None;
        for e in all {
            // (One at a time: somebody may be at a door meanwhile.)
            let mut i = self.roll.inner();
            let Some(c) = &mut i.copy else {
                return Ok(());
            };
            if let Err(why) = c.add(e, now) {
                wrong = Some(why);
                break;
            }
            good += 1;
        }
        if let Some(f) = self.roll.shelf().as_mut().filter(|_| good > 0) {
            f.add(&all[..good])?;
        }
        let i = &mut *self.roll.inner();
        let Some(c) = &mut i.copy else {
            return Ok(());
        };
        i.changed |= good > 0 || end && !c.caught_up;
        c.caught_up |= end && wrong.is_none();
        i.now.knows = true;
        i.now.pilots = c.book.pilots() as u32;
        match wrong {
            // Its word counts for nothing more; what we know stays.
            Some(why) => Err(format!(
                "ERROR The pilot database contradicts what this zone knows: {why} The zone goes on \
                 with the pilots it knows."
            )),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_right() {
        assert_eq!(day(0), "1 January");
        assert_eq!(day(1_798_270_000), "26 December");
        assert_eq!(day(951_782_400), "29 February");
    }
}
