//! The pilots a public zone knows: its own copy of those of its directory.
//! It is fetched here, checked, and asked at the door ([`Roll`]).

use crate::arena::House;
use crate::book::Book;
use crate::gate::{Gate, Knock, Time, ANOTHER, NO_TICKETS};
use crate::played::Played;
use accounts::board::zone_line;
use accounts::people::{Parcel, People, Word};
use accounts::pilot::{unix, Pass};
use accounts::say::{proven_directory, ticket_words, Say, Tell};
use accounts::swap::{Kind, Mate};
use accounts::talk::{Down, Up, MOST_OFFERED};
use net::cert::Identity;
use net::directory::PORT;
use net::link::{Link, LinkEvent};
use net::msg::{ToServer, Who, PROTOCOL};
use net::player::{proven, signed_words, Id, NOBODY};
use net::quic::{connect_to, is_home, Reach, Target};
use net::veil::{self, Lock};
use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, TryLockError, Weak};

/// A directory without an answer is tried again.
const AGAIN: u32 = 3000;
/// For its first answer, and for any sign of life.
const PATIENCE: u32 = 1500;
const SILENT: u32 = 40_000;
/// Between two directories.
const NEXT: u32 = 200;
/// How often the database is asked what time it is: somebody may set its clock.
const CLOCK: u32 = 6000;
/// How often it is written down that we are on.
const STAMP: u32 = 6000;

/// How often the zone is looked at for who is in it.
const LOOK: u32 = 100;
/// Records are looked through for news so often (seconds); of who is here
/// they are told no sooner than after so long; and so many each second.
const OFFER: u64 = 5;
const HERE: u64 = 300;
const SOON: u64 = 20;
const SHEETS: usize = 20;
/// All of them again: a pilot may have said only now that he was here.
const ALL: u64 = 6 * 3600;
/// Lines of time played sent at once.
const AT_ONCE: usize = accounts::board::SESSIONS;

pub use net::control::PilotsNow;

struct Inner {
    people: People,
    /// The group of our directory's new pilots; none: it never had any.
    mark: Option<Id>,
    now: PilotsNow,
    /// Who has a ticket, or needs none.
    gate: Gate,
    /// The line to the database stands.
    there: bool,
    /// Guests who are in, by their connection, while it lasts.
    admitted: HashMap<[u8; 32], Weak<()>>,
}

pub struct Roll {
    dir: PathBuf,
    inner: Mutex<Inner>,
    /// When we were on last, before this start; and the start.
    off: (u64, u64),
    /// Who has no account may come in.
    guests: AtomicBool,
    /// The owner changed something: don't wait until the next try.
    now: AtomicBool,
    /// What [`Roll::receive`] found out about who is on his way to an arena.
    received: Mutex<HashMap<[u8; 32], Received>>,
    /// Since when those who came are known.
    came: Mutex<HashMap<Id, u64>>,
}

/// Looked at already: an arena never waits for the disk or a signature, as all
/// who fly there would (owner, 2027-01-01).
struct Received {
    key: Id,
    life: Weak<()>,
    said: Result<Taken, String>,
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

/// What everybody may know of them.
#[derive(Clone, Copy, Debug)]
pub struct AboutPilots {
    /// Which group, if any.
    pub pilots: Option<Id>,
    /// Whether guests may come in.
    pub guests: bool,
    /// Pilots need tickets ([`crate::gate`]) of the database with this key.
    pub tickets: Option<Id>,
}

/// Somebody at the door, as the zone takes him.
#[derive(Clone, Debug, PartialEq, Eq)]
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

/// So long a pilot is told that his password was changed by email.
pub const TELLS: u64 = 7 * 24 * 3600;

/// That, in words.
pub fn warning(name: &str, when: u64) -> String {
    format!(
        "The password of {name} was changed with a code from his email on {}.",
        day(when)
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
        let (mut log, now) = (Vec::new(), unix());
        let id = |f: &str| {
            let t = veil::read_text(&dir.join(f), Lock::default()).ok();
            t.and_then(|t| read_id(&t))
        };
        let at = dir.join("people.bin");
        let people = People::open_copy(&at).map(|(p, wrong)| {
            log.extend(wrong);
            p
        });
        let mut people = people.unwrap_or_else(|e| {
            log.push(format!("ERROR {e}"));
            People::new()
        });
        let mark = id("mark.txt");
        people.home = mark;
        let last = veil::read_text(&dir.join("on.txt"), Lock::default());
        // (Unknown: then nobody's word counts for the time before.)
        let last = last.ok().and_then(|t| t.trim().parse().ok()).unwrap_or(now);
        let state = PilotsNow {
            guests,
            knows: mark.is_some(),
            pilots: people.len() as u32,
            ..Default::default()
        };
        let mut gate = Gate::open(dir);
        log.extend(gate.wrong.take().map(|w| format!("ERROR {w}")));
        let roll = Roll {
            dir: dir.to_owned(),
            inner: Mutex::new(Inner {
                people,
                mark,
                now: state,
                gate,
                there: false,
                admitted: HashMap::new(),
            }),
            off: (last, now),
            guests: AtomicBool::new(guests),
            now: AtomicBool::new(false),
            received: Mutex::default(),
            came: Mutex::default(),
        };
        (roll, log)
    }

    fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// For the games.
    pub fn about(&self) -> AboutPilots {
        let i = self.inner();
        AboutPilots {
            pilots: i.mark,
            guests: i.mark.is_none() || self.guests.load(Relaxed) || !i.there,
            tickets: i.gate.database(),
        }
    }

    pub fn now(&self) -> PilotsNow {
        self.inner().now.clone()
    }

    pub fn set_guests(&self, may: bool) {
        self.guests.store(may, Relaxed);
        self.inner().now.guests = may;
    }

    /// The owner's word: the pilot database that is there now is the right one.
    pub fn take_new_database(&self) {
        let mut i = self.inner();
        i.gate.take_new_one();
        i.now.other = false;
        self.now.store(true, Relaxed);
    }

    /// (Written down now and then, and at the end.)
    fn keep_gate(&self) -> Result<(), String> {
        // (Written without the lock: the next at the door needn't wait.)
        let Some((at, b)) = self.inner().gate.to_save() else {
            return Ok(());
        };
        veil::write(&at, Lock::default(), &b).inspect_err(|_| self.inner().gate.not_saved())
    }

    /// Before an arena lets him in, on a thread that may take its time.
    pub fn receive(&self, hello: &[u8], link: &dyn Link) {
        let Some(ToServer::Hello {
            protocol: PROTOCOL,
            who,
            key,
            proof,
            ..
        }) = ToServer::decode(hello)
        else {
            return;
        };
        let Some(c) = link.connection() else {
            return;
        };
        // (What was found out for the arena before counts no more.)
        self.received
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(&c);
        let (name, pass) = match who {
            Who::Guest(n) => (n, None),
            Who::Pass(b) => match Pass::decode(&b) {
                Some(p) => (p.name.clone(), Some(p)),
                None => return,
            },
        };
        if key != NOBODY && !proven(&key, &c, &proof) {
            return;
        }
        let said = self.look(&key, &name, pass.as_ref(), (c, link.life()));
        if let Ok(Taken::Pilot { id, .. }) = &said {
            let since = self.known_since(id);
            let mut came = self.came.lock().unwrap_or_else(|e| e.into_inner());
            came.insert(*id, since);
        }
        let mut all = self.received.lock().unwrap_or_else(|e| e.into_inner());
        all.retain(|_, r| r.life.strong_count() > 0);
        let life = link.life();
        all.insert(c, Received { key, life, said });
    }

    /// Who has this key (proven already, for this connection) and brings this
    /// pass along. `Err`: he doesn't get in, and why.
    pub fn take(
        &self,
        key: &Id,
        name: &str,
        pass: Option<&Pass>,
        (connection, life): ([u8; 32], Weak<()>),
    ) -> Result<Taken, String> {
        {
            let all = self.received.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(r) = all.get(&connection).filter(|r| r.key == *key) {
                return r.said.clone();
            }
        }
        self.look(key, name, pass, (connection, life))
    }

    fn look(
        &self,
        key: &Id,
        name: &str,
        pass: Option<&Pass>,
        (connection, life): ([u8; 32], Weak<()>),
    ) -> Result<Taken, String> {
        // ("^" in front is the zone's to give.)
        let typed = crate::name::clean(name.trim_start_matches(['^', ' ']));
        let now = unix();
        let mut i = self.inner();
        if i.mark.is_none() {
            return Ok(Taken::AsTyped(typed));
        }
        let told = pass.and_then(|p| p.told.clone());
        // Why we don't take his word for who he is.
        let mut unknown = None;
        let mut his = None;
        if let Some(told) = told {
            // (It proves itself: also a pilot our directory never heard of.)
            let p = Parcel::only(told);
            his = p.id();
            // Where tickets are asked for, only one says which story is the right
            // one: an old password makes another end of it, too.
            let word = match his.filter(|_| i.gate.asks()) {
                Some(id) => {
                    let ticket = pass.and_then(|p| p.ticket.as_deref());
                    let t = i.gate.reads(ticket, (&id, key), i.there, Time::now());
                    let last = p.told.steps.last().map(accounts::story::Step::link);
                    match t {
                        Ok(t) if Some(t.last) == last => Some(Word::Sure),
                        Ok(_) => None,
                        Err(why) => {
                            unknown = Some(why);
                            None
                        }
                    }
                }
                None => Some(Word::None),
            };
            if let Some(word) = word {
                let _ = i.people.take(&p, word, now);
            }
            i.now.pilots = i.people.len() as u32;
        }
        let p = &i.people;
        let has = |id: &Id| {
            let f = p.view(id);
            f.is_some_and(|f| f.devices.contains(key))
        };
        let his = his.filter(|id| p.story(id).is_some());
        let who = match his {
            Some(id) => Some((id, has(&id))),
            None => p.whose(key),
        };
        let name = |id: &Id| p.shown(id).unwrap_or_default();
        match who {
            Some((id, true)) => {
                let s = p.story(&id).ok_or("?")?;
                let knock = Knock {
                    pilot: id,
                    device: *key,
                    last: s.face().last,
                    ticket: pass.and_then(|p| p.ticket.as_deref()),
                    connection,
                    life,
                    there: i.there,
                };
                i.gate.lets_in(&knock, Time::now())?;
                let p = &i.people;
                let s = p.story(&id).ok_or("?")?;
                // (Not to the computer that did it.)
                let reset = s.reset().filter(|r| r.1 != *key && now < r.2 + TELLS);
                let name = p.shown(&id).unwrap_or_default();
                Ok(Taken::Pilot {
                    warnings: (reset.iter())
                        .map(|r| {
                            let what = warning(&name, r.2);
                            format!(
                                "WARNING: {what} If that wasn't you: ?password, and then \
                                 [I forgot it...]."
                            )
                        })
                        .collect(),
                    id,
                    name,
                })
            }
            Some((_, false)) | None if unknown.is_some() => Err(unknown.unwrap_or_default().into()),
            Some((id, false)) => {
                let name = name(&id);
                Err(format!(
                    "This computer isn't on {name}'s list of computers. In the hangar open Zones, \
                     \"Add Zone...\" beside Online Zones, \"Your pilot\", and enter name and password again."
                ))
            }
            None if pass.is_some_and(|p| p.told.is_some()) => Err(
                "Your pilot isn't known here yet. His directory is told while your game runs: try \
                 again in a minute."
                    .into(),
            ),
            // (While the database is away nobody can show his account: the owner's word waits.)
            // (Who is in already stays, in whichever arena.)
            None if !self.guests.load(Relaxed)
                && i.there
                && !i.admitted.contains_key(&connection) =>
            {
                Err(
                    "This zone is only for pilots with an account. In the hangar click \
                     \"Pilot:\" at the top to make one."
                        .into(),
                )
            }
            None => {
                let mut n = format!("^{}", if typed.is_empty() { "Player" } else { &typed });
                n.truncate(crate::name::LONGEST);
                if connection != [0; 32] {
                    i.admitted.retain(|_, l| l.strong_count() > 0);
                    i.admitted.insert(connection, life);
                }
                Ok(Taken::Guest(n))
            }
        }
    }

    /// Since when this pilot is known here; 0: he isn't, or hasn't come in since the
    /// zone began. (Asked by arenas: it waits for nothing.)
    pub fn since(&self, id: &Id) -> u64 {
        let came = self.came.lock().unwrap_or_else(|e| e.into_inner());
        came.get(id).copied().unwrap_or(0)
    }

    /// The same of anybody the zone knows.
    fn known_since(&self, id: &Id) -> u64 {
        let i = self.inner();
        let s = i.people.story(id);
        s.and_then(|s| s.seen().first().copied()).unwrap_or(0)
    }

    /// The squads of these pilots; empty: none. `None`: ask again later, as
    /// somebody is writing (an arena doesn't wait for that).
    pub fn squads(&self, all: &[Id]) -> Option<Vec<String>> {
        let i = match self.inner.try_lock() {
            Ok(i) => i,
            Err(TryLockError::Poisoned(e)) => e.into_inner(),
            Err(TryLockError::WouldBlock) => return None,
        };
        let one = |id| i.people.squad_name(id).unwrap_or_default();
        Some(all.iter().map(one).collect())
    }

    /// The pilot of that name.
    pub fn named(&self, name: &str) -> Option<Id> {
        self.inner().people.named(name)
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
        (all, unknown.filter(|_| !self.inner().people.is_empty()))
    }

    /// The database at the other end, as it proved: is it ours? `own`: one of
    /// the zone's own directories led there; nobody else's brings a new one.
    fn meet(&self, own: bool, key: &Id, tickets: Option<&Id>, its: u64) -> Result<(), String> {
        let mut i = self.inner();
        if !own && !i.gate.has_met() {
            return match (tickets.is_some(), i.gate.asks()) {
                (true, _) => Err(ANOTHER.into()),
                (false, true) => Err(NO_TICKETS.into()),
                (false, false) => Ok(()),
            };
        }
        i.gate.met(key, tickets, its, Time::now())?;
        i.now.other = false;
        Ok(())
    }

    fn stamp(&self) {
        let at = self.dir.join("on.txt");
        let _ = veil::write(&at, Lock::default(), unix().to_string().as_bytes());
    }

    /// Our directory's new pilots are of this group.
    fn follow(&self, mark: Id) -> Result<(), String> {
        let mut i = self.inner();
        if i.mark == Some(mark) {
            return Ok(());
        }
        veil::write(
            &self.dir.join("mark.txt"),
            Lock::default(),
            hex(&mark).as_bytes(),
        )?;
        i.mark = Some(mark);
        i.people.home = Some(mark);
        i.now.knows = true;
        Ok(())
    }
}

enum Step {
    Which,
    /// Both tell what they know.
    Swap(Box<Mate>),
}

/// Keeps the copy up to date.
pub struct Clerk {
    pub roll: std::sync::Arc<Roll>,
    link: Option<Box<dyn Link>>,
    /// The directory sent us to another one.
    sent: Option<String>,
    /// The zone's directories, others that one of them knows, and which is
    /// tried.
    directories: Vec<String>,
    known: Vec<String>,
    turn: usize,
    step: Step,
    since: u32,
    again: Option<u32>,
    played: Option<Played>,
    house: std::sync::Arc<House>,
    id: Identity,
    name: String,
    /// The directory knows this zone, and who is in it.
    welcome: bool,
    /// Time played it has, up to this number; `None` while more is on its way.
    has: Option<u64>,
    /// The most any directory had.
    counted: u64,
    /// The zone's records; whose the directory was offered, when, how new,
    /// and whether it wanted them; and which it wants now.
    pub book: Option<std::sync::Arc<Book>>,
    offered: HashMap<(Id, usize), (u64, u64, bool)>,
    wanted: VecDeque<(Id, usize)>,
    looked: u64,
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
        roll.inner().gate.zone = zone.0.fingerprint();
        let played = Played::open(&roll.dir, zone.0.clone());
        let played = played.map_err(|e| log.push(format!("ERROR {e}"))).ok();
        let known = veil::read_text(&roll.dir.join("known.txt"), Lock::default());
        let known = known.unwrap_or_default();
        let counted = veil::read_text(&roll.dir.join("counted.txt"), Lock::default());
        Clerk {
            played,
            house,
            id: zone.0.clone(),
            name: zone.1.to_owned(),
            welcome: false,
            has: None,
            counted: counted
                .ok()
                .and_then(|t| t.trim().parse().ok())
                .unwrap_or(0),
            unkept: None,
            book: None,
            offered: HashMap::new(),
            wanted: VecDeque::new(),
            looked: 0,
            known: known.lines().map(str::to_owned).collect(),
            roll,
            link: None,
            sent: None,
            directories: Vec::new(),
            turn: 0,
            step: Step::Which,
            since: 0,
            again: None,
            log,
        }
    }

    /// `directories`: the zone's own ones. Any of them will do.
    pub fn tick(&mut self, now: u32, directories: &[String]) {
        if now.is_multiple_of(STAMP) {
            self.roll.stamp();
            if let Err(e) = self.roll.keep_gate() {
                self.log.push(format!("ERROR {e}"));
            }
        }
        if now.is_multiple_of(LOOK) {
            self.look();
        }
        if directories.is_empty() {
            self.hang_up();
            self.sent = None;
            self.roll.inner().now.state = String::new();
            return;
        }
        if self.directories != directories {
            self.hang_up();
            (self.sent, self.turn) = (None, 0);
            self.directories = directories.to_vec();
        }
        if self.roll.now.swap(false, Relaxed) {
            self.again = None;
        }
        if self.link.is_none() {
            if self.again.is_some_and(|t| (now.wrapping_sub(t) as i32) < 0) {
                return;
            }
            self.begin(now);
            return;
        }
        if now.is_multiple_of(CLOCK) && matches!(self.step, Step::Swap(_)) {
            if let Some(l) = &mut self.link {
                l.send(true, Say::Which.encode());
            }
        }
        if let Err(why) = self.hear(now) {
            self.hang_up();
            self.sent = None;
            self.fail(&why, now);
        }
    }

    /// Our own directories first, then those they know.
    fn places(&self) -> Vec<String> {
        let mut all = self.directories.clone();
        let more = self.known.iter().filter(|a| !self.directories.contains(a));
        all.extend(more.cloned());
        all
    }

    /// Other directories the zone's own ones know: it is listed there too.
    pub fn others(&self) -> Vec<String> {
        let n = self.directories.len();
        self.places()
            .split_off(if n == 0 { 0 } else { n })
            .into_iter()
            .filter(|_| n > 0)
            .collect()
    }

    /// An address we were told must not lead a zone out there into its home.
    pub fn reach(&self) -> Reach {
        let home =
            |a: &String| matches!(Target::read(a, PORT), Ok(Target::At(a)) if is_home(a.ip()));
        match self.directories.iter().any(home) {
            true => Reach::Anywhere,
            false => Reach::Outside,
        }
    }

    /// The next one.
    fn fail(&mut self, why: &str, now: u32) {
        self.turn = (self.turn + 1) % self.places().len().max(1);
        let wait = if self.turn == 0 { AGAIN } else { NEXT };
        self.again = Some(now.wrapping_add(wait));
        self.tell(why);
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
            all.retain(|id| i.people.story(id).is_some());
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
        if !self.welcome {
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
        self.offer();
    }

    /// Records that changed: those of somebody who is here only now and then,
    /// the others at once. They go when the directory wants them.
    fn offer(&mut self) {
        let Some(book) = self.book.clone() else {
            return;
        };
        let now = unix();
        for _ in 0..SHEETS {
            let Some((who, place)) = self.wanted.pop_front() else {
                break;
            };
            if let Some(s) = book.sheet(&who, place, (&self.id, &self.name)) {
                self.say(&Up::Sheet(Box::new(s)));
            }
        }
        if (self.looked..self.looked + OFFER).contains(&now) || !self.wanted.is_empty() {
            return;
        }
        self.looked = now;
        let here = self.house.keys();
        let mut all = Vec::new();
        for (who, place, time) in book.known() {
            let old = self.offered.get(&(who, place));
            let due = old.is_none_or(|(at, was, wanted)| {
                let new = *was != time && (!here.contains(&who) || now >= at + HERE);
                // (His game may not have said yet that he is here.)
                let early = !wanted && here.contains(&who) && now >= at + SOON;
                new || early || !(*at..at + ALL).contains(&now)
            });
            if !due || self.roll.known_since(&who) == 0 {
                continue;
            }
            let Some(arena) = book.head(place).map(|h| h.0) else {
                continue;
            };
            self.offered.insert((who, place), (now, time, false));
            all.push((who, arena, time));
        }
        for some in all.chunks(MOST_OFFERED) {
            self.say(&Up::Offer(some.to_vec()));
        }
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
        self.roll.stamp();
        self.roll.keep_gate()?;
        self.played.as_mut().map_or(Ok(()), |p| p.close(unix()))?;
        self.send_played();
        Ok(())
    }

    fn hang_up(&mut self) {
        (self.welcome, self.has) = (false, None);
        self.roll.inner().there = false;
        if let Some(mut l) = self.link.take() {
            l.close("");
        }
        (self.again, self.step) = (None, Step::Which);
    }

    fn begin(&mut self, now: u32) {
        let all = self.places();
        let at = all[self.turn % all.len()].clone();
        let home = |a: &str| match Target::read(a, PORT) {
            Ok(Target::At(a)) => is_home(a.ip()),
            _ => false,
        };
        let own = self.directories.contains(&at);
        // (A stranger's word must not lead us into our own home.)
        let (to, reach) = match &self.sent {
            Some(a) if home(&at) => (a, Reach::Anywhere),
            Some(a) => (a, Reach::Outside),
            None if own => (&at, Reach::Anywhere),
            None => (&at, self.reach()),
        };
        let made = Target::read(to, PORT).and_then(|a| connect_to(a, None, reach));
        match made {
            Ok(mut l) => {
                l.send(true, Say::Which.encode());
                self.link = Some(Box::new(l));
                (self.step, self.since) = (Step::Which, now);
            }
            Err(e) => {
                self.sent = None;
                self.fail(&e, now);
            }
        }
    }

    fn hear(&mut self, now: u32) -> Result<(), String> {
        for _ in 0..16 {
            let Some(l) = &mut self.link else {
                return Ok(());
            };
            let silent = "The directory doesn't answer about pilots. Trying again.";
            let m = match l.poll() {
                Some(LinkEvent::Message(m)) => m,
                Some(LinkEvent::Closed(why)) if why.is_empty() || why.starts_with("No answer") => {
                    return Err(silent.into())
                }
                Some(LinkEvent::Closed(why)) => return Err(net::directory::plain(&why, 200)),
                None => {
                    let most = match self.step {
                        Step::Which => PATIENCE,
                        Step::Swap(_) => SILENT,
                    };
                    if now.wrapping_sub(self.since) >= most {
                        return Err(silent.into());
                    }
                    break;
                }
            };
            self.since = now;
            self.heard(&m)?;
        }
        self.swap()
    }

    /// Other directories, as the one at the other end says. Only our own ones'
    /// word counts.
    fn learn_places(&mut self, known: Vec<String>) {
        let all = self.places();
        let at = all[self.turn % all.len()].clone();
        // (A directory that just began knows nobody yet: what we know stays.)
        if known.is_empty() || self.known == known || !self.directories.contains(&at) {
            return;
        }
        self.known = known;
        // (Places are counted by their number: ours don't move.)
        let to = self.roll.dir.join("known.txt");
        let _ = veil::write(&to, Lock::default(), self.known.join("\n").as_bytes());
    }

    /// What we have to say about pilots.
    fn swap(&mut self) -> Result<(), String> {
        let (Some(l), Step::Swap(m)) = (&mut self.link, &mut self.step) else {
            return Ok(());
        };
        for _ in 0..16 {
            if l.queued() > 1 << 17 {
                break;
            }
            let i = self.roll.inner();
            let Some(b) = m.next(&i.people, unix()) else {
                break;
            };
            l.send(true, Say::Swap(b).encode());
        }
        Ok(())
    }

    fn heard(&mut self, m: &[u8]) -> Result<(), String> {
        let Some(l) = &mut self.link else {
            return Ok(());
        };
        match (Tell::decode(m), &mut self.step) {
            (Some(Tell::Line(b)), _) => match Down::decode(&b) {
                Some(Down::Welcome) => {
                    let here = self.played.as_ref().map(Played::all);
                    self.welcome = true;
                    self.roll.inner().there = true;
                    // (Perhaps another directory than before.)
                    self.offered.clear();
                    self.wanted.clear();
                    self.looked = 0;
                    self.say(&Up::People {
                        all: true,
                        here: here.unwrap_or_default(),
                        gone: Vec::new(),
                    });
                }
                Some(Down::Wants(all)) => {
                    if let Some(b) = &self.book {
                        let at: HashMap<Id, usize> = (0..b.arenas())
                            .filter_map(|i| Some((b.head(i)?.0, i)))
                            .collect();
                        let all = all.iter().filter_map(|(w, a)| Some((*w, *at.get(a)?)));
                        for w in all {
                            if let Some(o) = self.offered.get_mut(&w) {
                                o.2 = true;
                            }
                            self.wanted.push_back(w);
                        }
                        self.wanted.truncate(100_000);
                    }
                }
                Some(Down::Released(all)) => self.roll.inner().people.released = all,
                Some(Down::GotSessions(n)) => {
                    // (What one directory counted another must not count
                    // again: they tell each other.)
                    if n > self.counted {
                        self.counted = n;
                        let at = self.roll.dir.join("counted.txt");
                        let _ = veil::write(&at, Lock::default(), n.to_string().as_bytes());
                    }
                    self.has = Some(self.counted);
                    self.send_played();
                }
                _ => {}
            },
            (Some(Tell::Swap(b)), Step::Swap(m)) => {
                let mut i = self.roll.inner();
                m.hear(&b, &mut i.people, unix())?;
                i.now.pilots = i.people.len() as u32;
                let done = m.heard_all() && !m.busy();
                drop(i);
                let places = m.places.take();
                if !m.lodges.is_empty() {
                    accounts::desk::keep_lodges(&self.roll.dir, std::mem::take(&mut m.lodges));
                }
                if done {
                    self.tell("in use");
                }
                if let Some(all) = places {
                    self.learn_places(all);
                }
            }
            (
                Some(Tell::Here {
                    key,
                    proof,
                    mark,
                    marks,
                    known,
                    now,
                    tickets,
                    tickets_sig,
                    ..
                }),
                Step::Which,
            ) => {
                let c = l.connection().unwrap_or_default();
                if !proven_directory(&key, &c, &proof) {
                    return Err("The directory couldn't prove which one it is.".into());
                }
                if self.roll.about().pilots.is_none() {
                    self.log.push("pilots: this zone knows pilots now".into());
                }
                let all = self.places();
                let own = self.directories.contains(&all[self.turn % all.len()]);
                let gives = tickets != NOBODY;
                if gives && !signed_words(&key, &ticket_words(&tickets), &tickets_sig) {
                    return Err("The directory couldn't prove which one it is.".into());
                }
                self.roll
                    .meet(own, &key, gives.then_some(&tickets), now)
                    .inspect_err(|e| self.roll.inner().now.other = e == ANOTHER)?;
                // (Another group's directory changes nothing for the games
                // while one of our own is only away.)
                if own || self.roll.about().pilots.is_none() {
                    self.roll.follow(mark)?;
                }
                self.learn_places(known);
                let word = match own {
                    true if gives => Word::Sure,
                    true => Word::Good {
                        from: self.roll.off.0,
                        to: self.roll.off.1,
                    },
                    false => Word::None,
                };
                let mut mate = Mate::new(word, Kind::Copy);
                // (A new directory can take our pilots in only with these.)
                for (mark, bytes, sig) in accounts::desk::kept_lodges(&self.roll.dir) {
                    if !marks.contains(&mark) {
                        mate.lodge(mark, bytes, sig);
                    }
                }
                self.step = Step::Swap(Box::new(mate));
                let hello = zone_line(&self.id, &c, &self.name)?;
                self.say(&hello);
            }
            // (What time it is there now.)
            (
                Some(Tell::Here {
                    key,
                    proof,
                    now,
                    tickets,
                    tickets_sig,
                    ..
                }),
                Step::Swap(_),
            ) => {
                let c = l.connection().unwrap_or_default();
                let gives = tickets != NOBODY;
                if !proven_directory(&key, &c, &proof)
                    || gives && !signed_words(&key, &ticket_words(&tickets), &tickets_sig)
                {
                    return Err("The directory couldn't prove which one it is.".into());
                }
                let all = self.places();
                let own = self.directories.contains(&all[self.turn % all.len()]);
                self.roll.meet(own, &key, gives.then_some(&tickets), now)?;
            }
            (Some(Tell::Elsewhere(a)), Step::Which) if self.sent.is_none() => {
                self.hang_up();
                self.sent = Some(a);
            }
            (Some(Tell::No(why)), _) => return Err(why),
            _ => return Err("The directory answered something this zone can't read.".into()),
        }
        Ok(())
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

    /// A database at the other end, whose clock says `now`.
    struct Base {
        line: [u8; 32],
        key: net::player::Key,
        now: std::sync::Arc<Mutex<u64>>,
        out: VecDeque<Vec<u8>>,
        life: std::sync::Arc<()>,
    }

    const LINE: [u8; 32] = [5; 32];

    impl Link for Base {
        fn send(&mut self, _: bool, m: Vec<u8>) {
            if let Some(Say::Which) = Say::decode(&m) {
                let tickets = accounts::ticket::public_of(&[7; 32]);
                let here = Tell::Here {
                    name: String::new(),
                    key: self.key.id(),
                    proof: accounts::say::prove_directory(&self.key, &LINE),
                    mark: [1; 32],
                    marks: vec![[1; 32]],
                    mail: false,
                    pilots: 0,
                    known: Vec::new(),
                    now: *self.now.lock().unwrap(),
                    tickets,
                    tickets_sig: self.key.sign_words(&ticket_words(&tickets)),
                };
                self.out.push_back(here.encode());
            }
        }
        fn poll(&mut self) -> Option<LinkEvent> {
            self.out.pop_front().map(LinkEvent::Message)
        }
        fn close(&mut self, _: &str) {}
        fn connection(&self) -> Option<[u8; 32]> {
            Some(self.line)
        }
        fn life(&self) -> Weak<()> {
            std::sync::Arc::downgrade(&self.life)
        }
    }

    /// Somebody sets the database's clock while the line stands.
    #[test]
    fn it_asks_again_what_time_it_is() {
        let dir = std::env::temp_dir().join(format!("sse-clerk-clock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let roll = std::sync::Arc::new(Roll::open(&dir, true).0);
        let me = Identity::make().unwrap();
        let mut c = Clerk::new(roll.clone(), Default::default(), (&me, "Night"));
        let all = ["127.0.0.1:9".to_owned()];
        c.directories = all.to_vec();
        let clock = std::sync::Arc::new(Mutex::new(1000));
        let mut base = Base {
            line: LINE,
            key: net::player::Key::from_seed(&[3; 32]),
            now: clock.clone(),
            out: VecDeque::new(),
            life: Default::default(),
        };
        base.send(true, Say::Which.encode());
        c.link = Some(Box::new(base));
        c.tick(1, &all);
        let its = || roll.inner().gate.its_time(Time::now());
        assert!((1000..1100).contains(&its()), "{}", its());
        *clock.lock().unwrap() = 900_000;
        c.tick(CLOCK - 1, &all);
        assert!(its() < 1100);
        c.tick(CLOCK, &all);
        assert!((900_000..900_100).contains(&its()), "{}", its());
        assert!(c.link.is_some(), "{:?}", c.log);
    }

    /// Somebody writes to a slow disk, and holds the pilots meanwhile: an arena
    /// goes on, also when somebody comes in who was looked at before.
    #[test]
    fn an_arena_waits_for_nobody() {
        let dir = std::env::temp_dir().join(format!("sse-roll-slow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let roll = Roll::open(&dir, true).0;
        roll.follow([1; 32]).unwrap();
        let me = net::player::Key::from_seed(&[4; 32]);
        let link = Base {
            line: LINE,
            key: net::player::Key::from_seed(&[3; 32]),
            now: Default::default(),
            out: VecDeque::new(),
            life: Default::default(),
        };
        let pass = Pass {
            name: "Dave".into(),
            ..Default::default()
        };
        let hello = ToServer::Hello {
            protocol: PROTOCOL,
            version: "x".into(),
            arena: 0,
            who: Who::Pass(pass.encode()),
            ship: 0,
            host_secret: 0,
            key: me.id(),
            proof: me.prove(&LINE),
        };
        roll.receive(&hello.encode(), &link);
        // And one without a pilot, as most who come for the first time.
        let guest = Base {
            line: [6; 32],
            key: net::player::Key::from_seed(&[3; 32]),
            now: Default::default(),
            out: VecDeque::new(),
            life: Default::default(),
        };
        let hello = ToServer::Hello {
            protocol: PROTOCOL,
            version: "x".into(),
            arena: 0,
            who: Who::Guest("Zoe".into()),
            ship: 0,
            host_secret: 0,
            key: NOBODY,
            proof: [0; 64],
        };
        roll.receive(&hello.encode(), &guest);
        let zoe = || roll.take(&NOBODY, "Zoe", None, ([6; 32], guest.life()));
        let came = || roll.take(&me.id(), "Dave", Some(&pass), (LINE, link.life()));
        let held = roll.inner();
        let (tell, told) = std::sync::mpsc::channel();
        std::thread::scope(|s| {
            s.spawn(|| {
                let since = roll.since(&[8; 32]);
                let _ = tell.send((came(), zoe(), since, roll.squads(&[me.id()])));
            });
            let r = told.recv_timeout(std::time::Duration::from_secs(5));
            drop(held);
            let guest = |n: &str| Ok(Taken::Guest(n.into()));
            assert_eq!(r, Ok((guest("^Dave"), guest("^Zoe"), 0, None)));
        });
        assert_eq!(roll.squads(&[me.id()]), Some(vec![String::new()]));
        // Another key at that connection isn't him.
        let r = roll.take(&[9; 32], "Eve", None, (LINE, link.life()));
        assert_eq!(r, Ok(Taken::Guest("^Eve".into())));
    }

    /// Somebody with an old password shows a story of his own making: the zone's copy
    /// stays as the pilot database's tickets say.
    #[test]
    fn a_story_counts_only_with_a_ticket() {
        use accounts::book::Deed;
        use accounts::lock::work;
        use accounts::story::{Step, Story};
        use accounts::ticket::{public_of, Ticket};
        accounts::lock::light_work();
        let dir = std::env::temp_dir().join(format!("sse-roll-fork-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let roll = Roll::open(&dir, true).0;
        let (mark, seed, db, zone) = ([1; 32], [7; 32], [2; 32], [3; 32]);
        roll.follow(mark).unwrap();
        roll.inner().gate.zone = zone;
        roll.meet(true, &db, Some(&public_of(&seed)), unix())
            .unwrap();
        roll.inner().there = true;
        let key = |n| net::player::Key::from_seed(&[n; 32]);
        let (pc, master, new, evil) = (key(10), key(11), key(12), key(13));
        let begin = Deed::Register {
            name: "Dave".into(),
            master: master.id(),
        };
        let begin = Step::new(&mark, pc.id(), [0; 32], begin, &[&master, &pc], None);
        let n = work(&accounts::desk::effort_for(&mark, &pc.id(), "Dave"));
        let old = Story::new(mark, n, &[begin], None, unix()).unwrap().0;
        let renew = |to: &net::player::Key| {
            let deed = Deed::Renew {
                master: to.id(),
                keep: vec![pc.id()],
            };
            let last = old.face().last;
            let s = Step::new(&mark, pc.id(), last, deed, &[&master, to], Some(&pc));
            let mut story = old.clone();
            story.add(&s, unix()).unwrap();
            story
        };
        let (real, his) = (renew(&new), renew(&evil));
        let mut number = 0;
        let mut comes = |s: &Story, ticket: bool, line: u8| {
            number += 1;
            let now = unix();
            let t = Ticket {
                database: db,
                pilot: pc.id(),
                zone,
                device: pc.id(),
                from: now,
                until: now + 300,
                number: [number; 16],
                name: "Dave".into(),
                squad: String::new(),
                last: real.face().last,
            };
            let pass = Pass {
                name: "Dave".into(),
                told: Some(s.told()),
                ticket: ticket.then(|| t.sign(&seed).unwrap()),
            };
            let life = std::sync::Weak::new();
            roll.take(&pc.id(), "Dave", Some(&pass), ([line; 32], life))
        };
        let knows = || {
            let i = roll.inner();
            i.people.story(&pc.id()).map(|s| s.face().last)
        };
        assert!(comes(&his, false, 1).is_err());
        assert_eq!(knows(), None, "nobody vouched for it");
        assert!(comes(&old, true, 2).is_err() && knows().is_none());
        assert!(matches!(comes(&real, true, 3), Ok(Taken::Pilot { .. })));
        for (i, s) in [&his, &old].into_iter().enumerate() {
            let _ = comes(s, i == 1, 4 + i as u8);
            assert_eq!(knows(), Some(real.face().last));
        }
        assert!(matches!(comes(&real, true, 6), Ok(Taken::Pilot { .. })));
    }

    /// The owner lets nobody in without an account; but without the database nobody can
    /// show that he has one (owner, 2027-01-01).
    #[test]
    fn nobody_is_locked_out_while_the_database_is_away() {
        let dir = std::env::temp_dir().join(format!("sse-roll-away-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let roll = Roll::open(&dir, false).0;
        roll.follow([1; 32]).unwrap();
        let life = std::sync::Arc::new(());
        let zoe = |l| {
            roll.take(
                &[5; 32],
                "Zoe",
                None,
                ([l; 32], std::sync::Arc::downgrade(&life)),
            )
        };
        assert!(!roll.inner().there);
        assert_eq!(zoe(1), Ok(Taken::Guest("^Zoe".into())));
        assert!(roll.about().guests);
        roll.inner().there = true;
        assert!(zoe(2).unwrap_err().contains("only for pilots"));
        assert!(zoe(1).is_ok(), "to another arena");
        assert!(!roll.about().guests);
    }
}
