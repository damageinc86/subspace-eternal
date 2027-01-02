//! "Your pilot": the window for everything a player does with his accounts
//! on the internet. What waits for a database or is slow on purpose runs on
//! a thread of its own ([`Window::job`]).
//!
//! A password is only ever typed here. Nothing a zone sends can open this
//! window or change a word in it.

use crate::freeze_log::event;
use accounts::lock::make_password;
use accounts::pilot::{self, unix, Account, Found, Talk, COPIED, LOGGED_OUT};
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::{List, TextField};
use net::directory::PORT;
use net::player::{Id, Key};
use net::quic::{connect_to, Reach, Target};
use net::veil::{self, Lock};
use server::pilots::{day, TELLS};
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

type Line = panel::Line<Hit>;
type Piece = panel::Piece<Hit>;
type Input = panel::Input<Hit>;

/// Which account: its book, and the pilot in it.
pub type Which = (Id, Id);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    /// All accounts, and where one can be made.
    All,
    One(Which),
    Make(Id),
    Enter(Id),
    /// The password is forgotten.
    Forgot(Id),
    /// The code that came by email.
    Code(Id),
    Change(Which),
    Email(Which),
    /// The code that came there; and one from the old address, too.
    Linked(Which, bool),
    /// Log out on every computer?
    Out(Which),
    /// The name without a pilot, with ^ in front of it.
    Plain,
    /// Another name: somebody else has his where he plays.
    Rename(Which),
    /// Off this computer.
    Delete(Which),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Password,
    New,
    Again,
    Email,
    Code,
    /// The address he had before, and the code from there.
    Old,
    OldCode,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Go(View),
    Type(Field),
    /// Do what this page is for.
    Do,
    MakePassword,
    /// Whether he stays logged in on this computer: on a page with a password...
    Stay(bool),
    /// ...and now.
    Stays(Which, bool),
    LogOut(Which),
    /// Fly this one, or none, where this book is used.
    Fly(Which),
    Without(Id),
    Delete(Which),
    /// Into the zone that asked who he is.
    EnterZone,
    Close,
    Ok,
}

/// A PFRS.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Db {
    /// The group its new pilots are of, and all it knows.
    pub book: Id,
    pub marks: Vec<Id>,
    /// What its owner calls it. (Not its address: owner, 2027-01-01.)
    pub name: String,
    pub mail: bool,
}

/// What a job brings back.
enum Done {
    /// To say, and where to go then.
    Said(String, View),
    /// He is logged in; the same. Whether there is something he has to read or do yet.
    In(String, View, bool),
    /// What is new about a pilot is here.
    Fresh,
}

struct Known {
    pilot: Option<pilot::Pilot>,
    is_in: bool,
    stays: bool,
    flown: bool,
}

pub struct Window {
    dir: PathBuf,
    /// Addresses of the directories the player knows.
    directories: Vec<String>,
    accounts: Vec<Account>,
    /// How each of them stands: worked out once, for it takes a while.
    known: Vec<Known>,
    dbs: Vec<Db>,
    view: View,
    fields: Vec<(Field, TextField)>,
    typing: Option<Field>,
    job: Option<JoinHandle<Result<Done, String>>>,
    /// Asks the directories; nothing waits for it.
    looking: Option<JoinHandle<Vec<Db>>>,
    /// When it asked them last; and they answered, or not, at least once.
    looked: Option<Instant>,
    knows: bool,
    note: Option<String>,
    wrong: Option<String>,
    /// "Stay logged in on this computer".
    stay: bool,
    /// Another name without a pilot, for the one who opened this window.
    pub new_name: Option<String>,
    /// The name a code was asked for, and when.
    sent: Option<(String, std::time::Instant)>,
    /// A password we made up: it must be seen.
    made: bool,
    name: String,
    list: List,
    done: bool,
    /// A zone asked who he is, and this page came up for it.
    zone: Option<View>,
    /// It is closed now, and he goes into that zone.
    pub enters: bool,
    /// Whom we are in the zone we are in: its book, the pilot (none), and
    /// the name.
    pub playing: Option<(Id, Option<Id>, String)>,
}

/// (Passwords are in it.)
impl std::fmt::Debug for Window {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Window({:?})", self.view)
    }
}

fn which(a: &Account) -> Which {
    (a.book, a.id)
}

/// Commands of the original that open this window. Whatever stands behind
/// them is thrown away: a password has no place in the chat line.
pub fn is_command(line: &str) -> bool {
    let w = crate::commands::word(line);
    ["?password", "?login", "?changepassword"].contains(&&w[..])
}

/// A directory, or the one it sends us to.
fn talk_by(directory: &str, first: Reach) -> Result<Talk, String> {
    talk_at(directory, first).map(|t| t.0)
}

/// And at which address it was in the end.
fn talk_at(directory: &str, first: Reach) -> Result<(Talk, String), String> {
    let to = Target::read(directory, PORT)?;
    // A stranger's word must not lead us into our own home.
    let reach = if super::is_home(&to) {
        Reach::Anywhere
    } else {
        Reach::Outside
    };
    let link = connect_to(to, None, first)?;
    match Talk::begin(Box::new(link))? {
        Found::Here(t) => Ok((t, directory.to_owned())),
        Found::Elsewhere(a) => {
            // (Nobody typed that address: what is wrong with it is for the log.)
            let to = Target::read(&a, PORT).and_then(|to| connect_to(to, None, reach));
            let link = to.map_err(|_| {
                event("online: a directory's PFRS can't be reached");
                "The PFRS of that directory doesn't answer.".to_owned()
            })?;
            match Talk::begin(Box::new(link))? {
                Found::Here(t) => Ok((t, a)),
                Found::Elsewhere(_) => Err("That directory leads nowhere.".into()),
            }
        }
    }
}

/// May an address we were told lead into our home? Only if one of our own
/// directories is there.
fn reach(directories: &[String]) -> Reach {
    let home = |d: &String| Target::read(d, PORT).is_ok_and(|t| super::is_home(&t));
    if directories.iter().any(home) {
        Reach::Anywhere
    } else {
        Reach::Outside
    }
}

fn known_file(dir: &Path) -> PathBuf {
    dir.join("pilots").join("known.txt")
}

/// Other directories that ours know: should ours be gone.
pub fn places(dir: &Path) -> Vec<String> {
    let t = veil::read_text(&known_file(dir), Lock::default()).unwrap_or_default();
    t.lines().map(str::to_owned).collect()
}

/// Every directory we know and that answers, those the player named first;
/// all are asked at the same time.
fn talks(dir: &Path, directories: &[String]) -> (Vec<(String, Talk)>, Option<String>) {
    let more = places(dir);
    let more = more.into_iter().filter(|a| !directories.contains(a));
    let more = more.map(|a| (a, reach(directories)));
    let own = directories.iter().map(|d| (d.clone(), Reach::Anywhere));
    let ask = |(d, reach): (String, Reach)| {
        std::thread::spawn(move || talk_by(&d, reach).map(|t| (d, t)))
    };
    let all: Vec<_> = own.chain(more).map(ask).collect();
    let (mut found, mut why) = (Vec::<(String, Talk)>::new(), None);
    for (i, t) in all.into_iter().enumerate() {
        match t.join() {
            Ok(Ok(t)) if !found.iter().any(|f| f.1.key == t.1.key) => found.push(t),
            Ok(Err(e)) if i < directories.len() => why = Some(e),
            _ => {}
        }
    }
    // (Only what our own directories say counts.)
    let own = found.iter().filter(|f| directories.contains(&f.0));
    note(dir, own.flat_map(|f| f.1.known.clone()).collect());
    (found, why)
}

/// For the day our own directories are gone.
fn note(dir: &Path, mut known: Vec<String>) {
    known.sort();
    known.dedup();
    known.truncate(accounts::say::MOST_KNOWN);
    if !known.is_empty() && known != places(dir) {
        let _ = veil::write(
            &known_file(dir),
            Lock::default(),
            known.join("\n").as_bytes(),
        );
    }
}

/// All directories that have pilots of this group.
fn all_talks(dir: &Path, directories: &[String], book: &Id) -> Result<Vec<Talk>, String> {
    let (all, why) = talks(dir, directories);
    let good = |t: &Talk| t.tickets.is_some() && t.marks.contains(book);
    let all: Vec<Talk> = all.into_iter().map(|t| t.1).filter(good).collect();
    if all.is_empty() {
        return Err(why.unwrap_or_else(|| {
            "None of your directories leads to the Pilot Flight Reporting System (PFRS) of this \
             pilot. Ask for the address of the zone's directory, and add it under Zones, \
             \"Add Zone...\" beside Online Zones."
                .into()
        }));
    }
    Ok(all)
}

/// Whichever of the directories has pilots of this group.
pub fn talk(dir: &Path, directories: &[String], book: &Id) -> Result<Talk, String> {
    // (One after the other, the player's first: mostly it is that one.)
    for d in directories {
        if let Ok(t) = talk_by(d, Reach::Anywhere) {
            if t.tickets.is_some() && t.marks.contains(book) {
                note(dir, t.known.clone());
                return Ok(t);
            }
        }
    }
    all_talks(dir, directories, book).map(|mut all| all.swap_remove(0))
}

/// Where pilot databases were found: a line for each, its key and address.
fn found_file(dir: &Path) -> PathBuf {
    dir.join("pilots").join("databases.txt")
}

/// The pilot database with this key, which gives tickets: wherever one of the
/// player's directories leads to it, or where it was last. All are asked at the
/// same time, and the first that is it will do: one that is off, or has pilots
/// of its own, holds nobody up.
pub fn database(dir: &Path, directories: &[String], key: &Id) -> Result<Talk, String> {
    let key_text: String = key.iter().map(|b| format!("{b:02x}")).collect();
    let text = veil::read_text(&found_file(dir), Lock::default()).unwrap_or_default();
    let before = text.lines().filter_map(|l| l.split_once(' '));
    let before = before.filter(|l| l.0 == key_text).map(|l| l.1.to_owned());
    let own = directories.iter().map(|d| (d.clone(), Reach::Anywhere));
    let mut all: Vec<(String, Reach)> = own.collect();
    for a in before.chain(places(dir)) {
        if !all.iter().any(|(d, _)| *d == a) {
            all.push((a, reach(directories)));
        }
    }
    let (tell, answers) = std::sync::mpsc::channel();
    for (d, reach) in all {
        let tell = tell.clone();
        std::thread::spawn(move || {
            // (Nobody may be listening any more.)
            let _ = tell.send(talk_at(&d, reach));
        });
    }
    drop(tell);
    let (mut why, mut another) = (None, false);
    for answer in answers {
        match answer {
            Ok((t, at)) if t.key == *key && t.tickets.is_some() => {
                let line = format!("{key_text} {at}");
                if !text.lines().any(|l| l == line) {
                    let old = text.lines().filter(|l| !l.starts_with(&key_text));
                    let new: Vec<&str> = std::iter::once(&line[..]).chain(old).take(20).collect();
                    let new = new.join("\n");
                    let _ = veil::write(&found_file(dir), Lock::default(), new.as_bytes());
                }
                return Ok(t);
            }
            Ok(_) => another = true,
            Err(e) => why = Some(e),
        }
    }
    Err(why.filter(|_| !another).unwrap_or_else(|| {
        "None of your directories that answer leads to this zone's PFRS. Ask for the \
         address of the zone's directory, and add it under Zones, \"Add Zone...\" beside \
         Online Zones."
            .into()
    }))
}

/// Whichever directory answers, whatever pilots it has: ours first.
pub fn any(dir: &Path, directories: &[String]) -> Result<Talk, String> {
    for d in directories {
        if let Ok(t) = talk_by(d, Reach::Anywhere) {
            return Ok(t);
        }
    }
    let (mut all, why) = talks(dir, directories);
    if all.is_empty() {
        return Err(why.unwrap_or_else(|| {
            "You have no directory. Add one under Zones, \"Add Zone...\" beside Online Zones."
                .into()
        }));
    }
    Ok(all.swap_remove(0).1)
}

/// The player's directories.
/// `first`: what is wrong goes into the log, once.
fn look_up(dir: &Path, directories: &[String], first: bool) -> Vec<Db> {
    let (all, why) = talks(dir, directories);
    let mut found = Vec::<Db>::new();
    for (directory, t) in all {
        // (Of several with the same pilots one is enough here.)
        let leads = t.tickets.is_some() && directories.contains(&directory);
        if leads && !found.iter().any(|f| f.marks.contains(&t.mark)) {
            found.push(Db {
                book: t.mark,
                marks: t.marks.clone(),
                mail: t.mail,
                name: match t.name.trim() {
                    "" => "PFRS".to_owned(),
                    n => n.to_owned(),
                },
            });
        }
    }
    if let Some(why) = why.filter(|_| first && found.is_empty()) {
        event(format_args!("online: no PFRS found: {why}"));
    }
    found
}

/// How often the open window asks for it.
const LOOK_AGAIN: Duration = Duration::from_secs(10);

pub struct News {
    /// Somebody changed the password of this pilot by email: his group, his name, and
    /// when. Told once.
    pub reset: Option<(Id, String, u64)>,
    /// See [`places`].
    pub places: Vec<String>,
}

/// Our own pilots, and nobody else's, to each of the player's own directories:
/// also to one that never heard of them, because the one before was replaced,
/// and to several that aren't linked with each other (a squad is told to one, but
/// the zone may ask another). Owner, 2026-12-28.
pub fn bring(dir: &Path, directories: &[String]) {
    // (Asked first: one that is gone keeps nobody waiting.)
    let own = talks(dir, directories).0.into_iter();
    let _one = one_at_a_time();
    let mut mine = Account::all(dir);
    let own = own.filter(|(d, t)| t.tickets.is_some() && directories.contains(d));
    for (_, mut t) in own {
        for a in &mut mine {
            let new = !t.marks.contains(&a.book);
            match pilot::bring(dir, a, &mut t) {
                Ok(()) if new => event("online: a pilot of ours brought to a directory"),
                Ok(()) => {}
                Err(e) => event(format_args!(
                    "ERROR online: a pilot of ours, to a directory: {e}"
                )),
            }
        }
    }
}

/// Builds before kept a copy of everybody's pilots in every game: it goes
/// (owner, 2026-12-28).
fn forget_others(dir: &Path) {
    for f in ["bin", "bare", "damaged", "new"] {
        let at = dir.join("pilots").join("people").with_extension(f);
        if at.exists() {
            match std::fs::remove_file(&at) {
                Ok(()) => event("online: the copy of others' pilots is gone from this computer"),
                Err(e) => event(format_args!(
                    "ERROR online: a copy of others' pilots stays: {e}"
                )),
            }
        }
    }
}

/// What changes our pilots' files goes one after the other: Windows lets
/// nobody read a file that is just being put in place.
pub fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    ONE.lock().unwrap_or_else(|e| e.into_inner())
}

/// News about the accounts on this computer. For a thread in the background.
pub fn news(dir: &Path, directories: &[String]) -> News {
    let mut reset = None;
    forget_others(dir);
    bring(dir, directories);
    let told_file = dir.join("pilots").join("told.txt");
    let mut told = veil::read_text(&told_file, Lock::default()).unwrap_or_default();
    for mut a in Account::all(dir) {
        if let Ok(mut t) = talk(dir, directories, &a.book) {
            let _one = one_at_a_time();
            if let Err(e) = a.refresh(&mut t) {
                event(format_args!("ERROR online: news about a pilot: {e}"));
            }
        }
        let last = a.pilot().and_then(|p| p.state.reset);
        let new = last
            .filter(|(step, when)| unix() < when + TELLS && !told.lines().any(|l| l == hex(step)));
        if let Some((step, when)) = new.filter(|_| reset.is_none()) {
            told = format!("{}\n{told}", hex(&step));
            let some: Vec<&str> = told.lines().take(50).collect();
            let _ = veil::write(&told_file, Lock::default(), some.join("\n").as_bytes());
            reset = Some((a.book, a.name.clone(), when));
        }
    }
    News {
        reset,
        places: places(dir),
    }
}

/// The pilot to enter a zone with: whom he flies, if he is logged in, or will be at once
/// with a saved login.
pub fn account(dir: &Path) -> Option<Account> {
    flies(dir).filter(ready)
}

fn ready(a: &Account) -> bool {
    a.is_in() || a.stays()
}

/// The pilot he flies, whether or not he is logged in.
pub fn flies(dir: &Path) -> Option<Account> {
    let mut all = Account::all(dir);
    let last = last(dir);
    if last == NONE {
        return None;
    }
    let i = all.iter().position(|a| last == hex(&a.id));
    // (None was chosen yet.)
    let i = i.or_else(|| all.iter().position(ready));
    (!all.is_empty()).then(|| all.swap_remove(i.unwrap_or(0)))
}

/// How it is with the PFRS.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// One of the player's directories leads to it, and it answers.
    pub answers: bool,
    /// A saved login was used elsewhere, too.
    pub copied: Option<String>,
}

/// Looks for it, and logs in who stays logged in. For a thread in the background.
pub fn standing(dir: &Path, directories: &[String]) -> Standing {
    let mut s = Standing::default();
    let all = talks(dir, directories).0.into_iter().map(|t| t.1);
    for mut t in all.filter(|t| t.tickets.is_some()) {
        s.answers = true;
        for mut a in Account::all(dir) {
            if a.is_logged_in() || !a.stays() || !t.marks.contains(&a.book) {
                continue;
            }
            match a.resume(&mut t) {
                Ok(_) => event("online: logged in again with the saved login"),
                Err(e) if e == COPIED => {
                    event("online: a saved login was used elsewhere, too");
                    s.copied = Some(format!("{}: {COPIED}", a.name));
                }
                Err(e) => event(format_args!("online: not logged in again: {e}")),
            }
        }
    }
    s
}

/// He wants to play without a pilot.
const NONE: &str = "none";

fn last_file(dir: &Path) -> PathBuf {
    dir.join("pilots").join("last.txt")
}

/// Whom he flew last.
fn last(dir: &Path) -> String {
    let t = std::fs::read_to_string(last_file(dir));
    t.unwrap_or_default().trim().to_owned()
}

/// He said that he plays without a pilot.
pub fn without(dir: &Path) -> bool {
    last(dir) == NONE
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

impl Window {
    /// `name`: the player's so far. `view`: what he wants, if we know.
    pub fn new(dir: &Path, directories: Vec<String>, name: &str, view: View) -> Window {
        let mut w = Window {
            dir: dir.to_owned(),
            directories,
            accounts: Vec::new(),
            known: Vec::new(),
            dbs: Vec::new(),
            view: View::All,
            fields: Vec::new(),
            typing: None,
            job: None,
            looking: None,
            looked: None,
            knows: false,
            note: None,
            wrong: None,
            stay: false,
            new_name: None,
            sent: None,
            made: false,
            name: server::name::clean(name.trim_start_matches('^')),
            list: List::default(),
            done: false,
            zone: None,
            enters: false,
            playing: None,
        };
        w.go(view);
        w.look();
        w
    }

    #[cfg(test)]
    pub fn is_warning(&self) -> bool {
        self.wrong.is_some()
    }

    #[cfg(test)]
    pub fn is_busy(&self) -> bool {
        self.job.is_some()
    }

    fn job(&mut self, f: impl FnOnce() -> Result<Done, String> + Send + 'static) {
        if self.job.is_none() {
            (self.note, self.typing) = (None, None);
            self.job = Some(std::thread::spawn(f));
        }
    }

    fn reload(&mut self) {
        self.accounts = Account::all(&self.dir);
        let known = self.accounts.iter().map(|a| Known {
            pilot: a.pilot(),
            is_in: a.is_logged_in(),
            stays: a.stays(),
            flown: flies(&self.dir).is_some_and(|f| f.id == a.id),
        });
        self.known = known.collect();
    }

    fn go(&mut self, v: View) {
        // (From the page of a pilot: him.)
        let whose = match self.view {
            View::One(w) => self.accounts.iter().find(|a| which(a) == w),
            _ => None,
        };
        let whose = whose.map(|a| a.name.clone());
        self.view = v;
        self.list.first = 0;
        self.wrong = None;
        self.made = false;
        self.reload();
        use Field::*;
        let fields: &[Field] = match v {
            View::All | View::One(_) | View::Delete(_) | View::Out(_) => &[],
            View::Plain => &[Name],
            View::Rename(_) => &[Name, Password],
            View::Make(_) => &[Name, New, Again, Email],
            View::Enter(_) => &[Name, Password],
            View::Forgot(_) => &[Name, Email],
            View::Code(_) => &[Name, Code, New, Again],
            View::Linked(_, false) => &[Code],
            View::Linked(_, true) => &[Code, OldCode],
            View::Change(_) => &[Password, New, Again],
            View::Email(w) if self.needs_old(w) => &[Password, Email, Old],
            View::Email(_) => &[Password, Email],
        };
        let name = match (self.value(Name), v) {
            (_, View::Plain) => self.name.clone(),
            // (From one page to the next about the same pilot.)
            (n, View::Code(_) | View::Forgot(_)) if !n.is_empty() => n,
            _ => whose.unwrap_or_else(|| self.name.clone()),
        };
        self.fields = (fields.iter())
            .map(|f| {
                let t = match f {
                    Name => TextField::new(&name, accounts::book::LONGEST_NAME),
                    Code | OldCode => TextField::new("", 12),
                    Email | Old => TextField::new("", accounts::say::MAX_EMAIL),
                    Password | New | Again => TextField::new("", accounts::lock::LONGEST),
                };
                (*f, t)
            })
            .collect();
        self.typing = fields
            .iter()
            .copied()
            .find(|f| self.value(*f).is_empty())
            .or(fields.first().copied());
        if let View::One(w) = v {
            self.look_at(w);
        }
    }

    fn of(&self, w: Which) -> Option<&Account> {
        self.accounts.iter().find(|a| which(a) == w)
    }

    /// Whether his old address has a say in a new one: if there is one.
    fn needs_old(&self, w: Which) -> bool {
        (self.of(w).and_then(Account::pilot)).is_some_and(|p| p.state.recovery)
    }

    /// Opened because a zone asked who he is: once he is logged in he goes there.
    pub fn for_a_zone(&mut self, name: Option<&str>) {
        self.zone = Some(self.view);
        if let Some(n) = name {
            self.log_in_as(n);
        }
    }

    /// On the page for it: whom he wants to be.
    pub fn log_in_as(&mut self, name: &str) {
        if matches!(self.view, View::Enter(_)) {
            self.set(Field::Name, name);
            self.typing = Some(Field::Password);
        }
    }

    /// The pilot he flies is logged in, and a zone waits for him.
    fn may_enter(&self) -> bool {
        self.zone.is_some() && self.known.iter().any(|k| k.flown && k.is_in)
    }

    fn enter_zone(&mut self) {
        if self.may_enter() {
            (self.enters, self.done) = (true, true);
        }
    }

    /// Something he should know, before anything else.
    pub fn warn(&mut self, why: String) {
        self.wrong = Some(why);
    }

    /// What is new about him.
    fn look_at(&mut self, w: Which) {
        let (dir, all) = (self.dir.clone(), self.directories.clone());
        self.job(move || {
            let mut a = open(&dir, w)?;
            let mut t = talk(&dir, &all, &w.0)?;
            a.refresh(&mut t)?;
            if a.is_logged_in() {
                // (Not any more, perhaps: the page shows it.)
                let _ = a.check(&mut t);
            }
            Ok(Done::Fresh)
        });
    }

    fn value(&self, f: Field) -> String {
        let f = self.fields.iter().find(|x| x.0 == f);
        f.map_or(String::new(), |f| f.1.text.clone())
    }

    /// Whether that line is on the page: no email address for a database
    /// that sends no emails.
    fn has(&self, f: Field) -> bool {
        let without = match self.view {
            View::Make(b) => self.dbs.iter().any(|d| d.book == b && !d.mail),
            _ => false,
        };
        self.fields.iter().any(|x| x.0 == f) && !(f == Field::Email && without)
    }

    fn set(&mut self, f: Field, t: &str) {
        if let Some(x) = self.fields.iter_mut().find(|x| x.0 == f) {
            x.1.text = t.to_owned();
        }
    }

    /// Asks the directories for their PFRS, in the background.
    fn look(&mut self) {
        if self.looking.is_none() {
            self.looked = Some(Instant::now());
            let (dir, all) = (self.dir.clone(), self.directories.clone());
            let first = !self.knows;
            self.looking = Some(std::thread::spawn(move || look_up(&dir, &all, first)));
        }
    }

    fn watch(&mut self) {
        if self.looking.as_ref().is_some_and(JoinHandle::is_finished) {
            let found = self.looking.take().map(JoinHandle::join);
            self.knows = true;
            if let Some(Ok(dbs)) = found {
                // (Not away from a page where he is busy with it.)
                let all = self.view == View::All;
                if self.dbs != dbs && (all || !dbs.is_empty()) {
                    self.dbs = dbs;
                    if all {
                        self.reload();
                    }
                }
            }
        }
        // (The page says by itself how it is: owner, 2027-01-01. Nothing pops up, and nobody has to
        // press anything.)
        if (self.looked).is_none_or(|t| t.elapsed() >= LOOK_AGAIN) {
            self.look();
        }
        if !self.job.as_ref().is_some_and(JoinHandle::is_finished) {
            return;
        }
        let done = self.job.take().map(JoinHandle::join);
        let done = done.unwrap_or(Err(Box::new(())));
        match done
            .unwrap_or_else(|_| Err("Something went wrong. The session log says more.".into()))
        {
            Ok(Done::Said(t, v)) => {
                self.fields.retain(|f| f.0 == Field::Name);
                self.go(v);
                self.note = Some(t);
            }
            Ok(Done::In(t, v, more)) => {
                self.fields.retain(|f| f.0 == Field::Name);
                self.go(v);
                self.note = Some(t);
                if !more {
                    self.enter_zone();
                }
            }
            Ok(Done::Fresh) => self.reload(),
            Err(e) => {
                // (Ready for the next try.)
                if matches!(self.view, View::Enter(_)) {
                    self.set(Field::Password, "");
                    self.typing = Some(Field::Password);
                }
                // (Logged out elsewhere: the page says so now.)
                if e == LOGGED_OUT {
                    self.reload();
                }
                self.wrong = Some(e);
            }
        }
    }

    pub fn press(&mut self, h: Hit) {
        if self.job.is_some() && !matches!(h, Hit::Close | Hit::Type(_)) {
            return;
        }
        match h {
            Hit::Go(v) => {
                self.note = None;
                self.go(v);
            }
            Hit::Type(f) => self.typing = Some(f),
            Hit::MakePassword => match make_password() {
                Ok(p) => {
                    self.set(Field::New, &p);
                    self.set(Field::Again, &p);
                    self.made = true;
                }
                Err(e) => self.wrong = Some(e),
            },
            Hit::Fly((_, id)) => {
                chosen(&self.dir, Some(&id));
                self.reload();
                self.note = Some("You fly this pilot now.".into());
            }
            Hit::Without(_) => {
                chosen(&self.dir, None);
                self.reload();
                self.note = Some("You play without a pilot now, with ^ before your name.".into());
            }
            Hit::Delete(w) => self.delete(w),
            Hit::EnterZone => self.enter_zone(),
            Hit::Close => self.done = true,
            Hit::Ok => self.wrong = None,
            Hit::Do => self.act(),
            Hit::Stay(yes) => self.stay = yes,
            Hit::Stays(w, yes) => {
                let (dir, all) = (self.dir.clone(), self.directories.clone());
                self.job(move || {
                    let mut a = open(&dir, w)?;
                    a.stay(&mut talk(&dir, &all, &w.0)?, yes)?;
                    let t = match yes {
                        true => "You stay logged in on this computer.",
                        false => "The next start asks for your password.",
                    };
                    Ok(Done::Said(t.into(), View::One(w)))
                });
            }
            Hit::LogOut(w) => self.log_out(w, false),
        }
    }

    fn log_out(&mut self, w: Which, everywhere: bool) {
        let (dir, all) = (self.dir.clone(), self.directories.clone());
        self.job(move || {
            let mut a = open(&dir, w)?;
            let told = talk(&dir, &all, &w.0).and_then(|mut t| a.log_out(&mut t, everywhere));
            if !everywhere {
                // (Whether or not the PFRS heard of it.)
                a.log_out_here();
            } else {
                told?;
            }
            let t = match everywhere {
                true => "You are logged out everywhere.",
                false => "You are logged out.",
            };
            Ok(Done::Said(t.into(), View::One(w)))
        });
    }

    fn delete(&mut self, w: Which) {
        if (self.playing.as_ref()).is_some_and(|p| p.0 == w.0 && p.1 == Some(w.1)) {
            self.wrong = Some("You are flying this pilot now. Leave the zone first.".into());
            return;
        }
        let Some(a) = self.accounts.iter().position(|a| which(a) == w) else {
            return self.go(View::All);
        };
        let a = self.accounts.remove(a);
        let name = a.name.clone();
        if last(&self.dir) == hex(&w.1) {
            let _ = std::fs::remove_file(last_file(&self.dir));
        }
        let gone = a.forget();
        self.go(View::All);
        match gone {
            Ok(()) => {
                event(format_args!("a pilot was deleted from this computer"));
                self.note = Some(format!("{name} is off this computer."));
            }
            Err(e) => self.wrong = Some(e),
        }
    }

    fn delete_lines(&self, w: Which) -> Vec<Line> {
        let at = self.accounts.iter().position(|a| which(a) == w);
        let Some((a, k)) = at.map(|i| (&self.accounts[i], &self.known[i])) else {
            return vec![Line::from(bad("That pilot isn't on this computer."))];
        };
        let mut out = vec![
            Line::from(bright(a.name.clone())),
            Line::default(),
            Line::from(text(
                "This takes the pilot off this computer, with his private chats that are kept here. \
                 It can't be undone.",
            )),
            Line::default(),
            Line::from(grey(
                "In the PFRS he stays, with his name and record: nobody else can take the \
                 name. To fly him here again you need his password.",
            )),
        ];
        if !k.pilot.as_ref().is_some_and(|p| p.state.recovery) {
            out.push(Line::default());
            out.push(Line::from(bad(
                "He has no email address linked. If you forget the password, he is lost.",
            )));
        }
        out.push(Line::default());
        out.push(Line::from(button(
            "[Delete from this computer]",
            Hit::Delete(w),
        )));
        out.push(Line::from(button("[Keep him]", Hit::Go(View::All))));
        out
    }

    fn act(&mut self) {
        use Field::*;
        let v = self.view;
        let has = |f: Field| self.has(f);
        if has(New) && self.value(New) != self.value(Again) {
            self.wrong = Some("The two new passwords aren't the same.".into());
            return;
        }
        for (f, what) in [(Name, "a name"), (Password, "your password")] {
            if has(f) && self.value(f).is_empty() {
                self.wrong = Some(format!("Type {what} first."));
                return;
            }
        }
        let (dir, all) = (self.dir.clone(), self.directories.clone());
        let get = |f| {
            if self.has(f) {
                self.value(f)
            } else {
                String::new()
            }
        };
        let (name, password, new) = (get(Name).trim().to_owned(), get(Password), get(New));
        let (email, code) = (get(Email), get(Code));
        if let View::Plain = v {
            let name = server::name::clean(&name);
            if name.is_empty() {
                self.wrong = Some("Type a name first.".into());
                return;
            }
            (self.name, self.new_name) = (name.clone(), Some(name.clone()));
            self.go(View::All);
            self.note = Some(format!("Online you are ^{name} now."));
            return;
        }
        if let View::Out(w) = v {
            return self.log_out(w, true);
        }
        let (old, old_code) = (get(Old), get(OldCode));
        let stay = self.stay;
        let needs_old = self.has(Old);
        if let View::Forgot(_) = v {
            self.sent = Some((name.clone(), std::time::Instant::now()));
        }
        let first = self.first_key(&v);
        // (He is logged in, whatever becomes of that.)
        let staying = move |a: &mut Account, t: &mut Talk| match stay.then(|| a.stay(t, true)) {
            Some(Err(e)) => format!(" But you don't stay logged in: {e}"),
            _ => String::new(),
        };
        self.job(move || {
            let said = |t: &str, v| Ok(Done::Said(t.into(), v));
            match v {
                View::All | View::One(_) | View::Delete(_) | View::Out(_) | View::Plain => {
                    Err("Nothing to do here.".into())
                }
                View::Make(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let who = (&name[..], &new[..], &email[..]);
                    let mut a = pilot::make(&dir, &mut t, who, "", first.as_deref())?;
                    chosen(&dir, Some(&a.id));
                    let but = staying(&mut a, &mut t);
                    let one = View::One(which(&a));
                    Ok(match &a.unsent {
                        Some(why) => Done::In(
                            format!(
                                "Your pilot is made, but no email address is linked: {why}{but}"
                            ),
                            one,
                            true,
                        ),
                        None if email.trim().is_empty() => {
                            Done::In(format!("Your pilot is made.{but}"), one, !but.is_empty())
                        }
                        None => Done::In(
                            format!(
                                "Your pilot is made. Now the code that was sent to your \
                                 address.{but}"
                            ),
                            View::Linked(which(&a), false),
                            true,
                        ),
                    })
                }
                View::Enter(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let mut a = pilot::enter(&dir, &mut t, (&name, &password), "")?;
                    chosen(&dir, Some(&a.id));
                    let but = staying(&mut a, &mut t);
                    let t = format!("You are logged in.{but}");
                    Ok(Done::In(t, View::One(which(&a)), !but.is_empty()))
                }
                View::Forgot(book) => {
                    pilot::mail(&mut talk(&dir, &all, &book)?, &name, &email)?;
                    said(ON_ITS_WAY, View::Code(book))
                }
                View::Code(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let who = (&name[..], &code[..], &new[..]);
                    let mut a = pilot::recover(&dir, &mut t, who, false, "")?;
                    chosen(&dir, Some(&a.id));
                    let but = staying(&mut a, &mut t);
                    let t = format!("You have your pilot back, with the new password.{but}");
                    Ok(Done::In(t, View::One(which(&a)), !but.is_empty()))
                }
                View::Change(w) => {
                    let mut a = open(&dir, w)?;
                    a.change(&mut talk(&dir, &all, &w.0)?, &password, &new)?;
                    said(
                        "You have a new password. Everybody else is logged out.",
                        View::One(w),
                    )
                }
                View::Email(w) => {
                    let mut a = open(&dir, w)?;
                    a.link(&mut talk(&dir, &all, &w.0)?, &password, (&email, &old))?;
                    said(
                        if needs_old {
                            "Two codes are on their way, one to each address. Look into spam too."
                        } else {
                            "A code is on its way. Look into spam too."
                        },
                        View::Linked(w, needs_old),
                    )
                }
                View::Linked(w, _) => {
                    let mut a = open(&dir, w)?;
                    a.linked(&mut talk(&dir, &all, &w.0)?, (&code, &old_code))?;
                    let t = "Your email address is linked.".to_owned();
                    Ok(Done::In(t, View::One(w), false))
                }
                View::Rename(w) => {
                    let mut a = open(&dir, w)?;
                    a.rename(&mut talk(&dir, &all, &w.0)?, &password, &name)?;
                    said("That is your name from now on.", View::One(w))
                }
            }
        });
    }

    /// The key public zones knew this computer by so far, for the first
    /// pilot made here.
    /// (Whichever directory that one was made at: they share all pilots.)
    fn first_key(&self, v: &View) -> Option<PathBuf> {
        if !matches!(v, View::Make(_)) {
            return None;
        }
        let f = self.dir.join("player.key");
        let id = f.is_file().then(|| Key::at(&f).ok())??.id();
        let taken = self.accounts.iter().any(|a| a.id == id);
        (!taken).then_some(f)
    }

    /// A line to type into.
    fn row(&self, f: Field) -> Line {
        let label = match f {
            Field::Name if matches!(self.view, View::Rename(_) | View::Plain) => "New name:",
            Field::Name => "Name:",
            Field::Password => "Password:",
            Field::New if self.fields.iter().any(|x| x.0 == Field::Password) => "New password:",
            Field::New => match self.view {
                View::Make(_) => "Password:",
                _ => "New password:",
            },
            Field::Again => "Again:",
            Field::Email => "Email address:",
            Field::Code if self.has(Field::OldCode) => "Code, new one:",
            Field::Code => "Code:",
            Field::Old => "Address before:",
            Field::OldCode => "Code from there:",
        };
        let hidden = matches!(f, Field::Password | Field::New | Field::Again) && !self.made;
        let t = self.value(f);
        let shown = if hidden {
            "*".repeat(t.chars().count())
        } else {
            t
        };
        let empty = shown.is_empty() && self.typing != Some(f);
        let p: Piece = Piece {
            hit: Some(Hit::Type(f)),
            ..if empty {
                grey("(click to type)")
            } else {
                text(shown)
            }
        };
        let l = Line::from(grey(format!("  {label:<18}"))).and(p);
        match f {
            Field::New => l.end(button("[Make one for me]", Hit::MakePassword)),
            _ => l,
        }
    }

    /// What his PFRS is called; empty: it isn't found right now.
    fn pfrs_of(&self, book: &Id) -> String {
        let d = self.dbs.iter().find(|d| d.marks.contains(book));
        d.map_or(String::new(), |d| d.name.clone())
    }

    fn mails(&self, book: &Id) -> bool {
        self.dbs.iter().any(|d| d.marks.contains(book) && d.mail)
    }

    /// Another pilot was chosen than the one we are here.
    fn not_yet(&self) -> Option<Line> {
        let (_, id, name) = self.playing.as_ref()?;
        let next = (self.accounts.iter().zip(&self.known))
            .find(|(_, k)| k.flown)
            .map(|(a, _)| a);
        if next.map(|a| a.id) == *id {
            return None;
        }
        let as_whom = next.map_or("without a pilot".into(), |a| format!("as {}", a.name));
        Some(Line::from(bad(format!(
            "In the zone you are in you are still {name}. Leave it and join again to come in \
             {as_whom}."
        ))))
    }

    fn all_lines(&self) -> Vec<Line> {
        let mut out = vec![
            Line::from(grey(
                "With a pilot your name and your record are yours in every zone, on every computer. \
                 Without one you can still play, with ^ before your name.",
            )),
            Line::default(),
        ];
        let plain = match &self.name[..] {
            "" => grey("none yet"),
            n => text(format!("^{n}")),
        };
        out.push(
            Line::from(grey("  Your name without a pilot: "))
                .and(plain)
                .end(button("[Change]", Hit::Go(View::Plain))),
        );
        out.push(Line::default());
        for (a, k) in self.accounts.iter().zip(&self.known) {
            let line = Line::from(text(format!("  {:<24}", a.name)));
            let line = match (k.is_in, k.stays) {
                (true, _) => line.and(text("logged in")),
                (_, true) => line.and(grey("logged in once the PFRS answers")),
                _ => line.and(bad("not logged in")),
            };
            out.push(
                line.end(button("[Open]", Hit::Go(View::One(which(a)))))
                    .end(button("[Delete...]", Hit::Go(View::Delete(which(a))))),
            );
            // (While they are being asked nobody knows.)
            match self.pfrs_of(&a.book) {
                at if at.is_empty() && self.knows => {
                    out.push(Line::from(grey("    PFRS not found right now")));
                }
                at if self.dbs.len() > 1 => out.push(Line::from(grey(format!("    {at}")))),
                _ => {}
            }
        }
        if !self.accounts.is_empty() {
            out.push(Line::default());
        }
        if self.directories.is_empty() {
            out.push(Line::from(grey(
                "First add a directory: Zones, \"Add Zone...\" beside Online Zones, \"Add a directory...\".",
            )));
        } else if self.dbs.is_empty() && !self.knows {
            out.push(Line::from(grey("Asking your directories...")));
        } else if self.dbs.is_empty() {
            out.push(Line::from(grey(
                "No Pilot Flight Reporting System (PFRS) answers right now. You can play all the \
                 same, with ^ before your name. The game goes on looking for it.",
            )));
        }
        for d in &self.dbs {
            let title = "Pilot Flight Reporting System (PFRS)";
            out.push(head(match self.dbs.len() {
                1 => title.to_owned(),
                _ => format!("{title}: {}", d.name),
            }));
            out.push(
                Line::from(grey("  New here?"))
                    .end(button("[Make a pilot...]", Hit::Go(View::Make(d.book)))),
            );
            out.push(
                Line::from(grey("  You have a pilot?"))
                    .end(button("[Log in...]", Hit::Go(View::Enter(d.book)))),
            );
            out.push(Line::default());
        }
        out
    }

    fn one_lines(&self, w: Which) -> Vec<Line> {
        let at = self.accounts.iter().position(|a| which(a) == w);
        let Some((a, k)) = at.map(|i| (&self.accounts[i], &self.known[i])) else {
            return vec![Line::from(bad("That pilot isn't on this computer."))];
        };
        let Some(p) = &k.pilot else {
            return vec![Line::from(bad(
                "What this computer knows of him can't be read.",
            ))];
        };
        let label = |t: &str| Line::from(grey(format!("{t:<18}")));
        let here = k.is_in;
        let mut out = Vec::new();
        let reset = p.state.reset.filter(|r| unix() < r.1 + TELLS);
        if let Some((_, when)) = reset {
            out.push(Line::from(bad(format!(
                "The password was changed with a code from his email on {}.",
                day(when)
            ))));
            out.push(
                Line::from(grey("  That wasn't you? See to your mailbox first, then:"))
                    .end(button("[New password...]", Hit::Go(View::Forgot(w.0)))),
            );
            out.push(Line::default());
        }
        let flown = k.flown;
        let line = label("Name:").and(text(a.name.clone()));
        out.push(match (here, flown) {
            (_, true) => line
                .and(grey("   in use"))
                .end(button("[Play without a pilot]", Hit::Without(w.0))),
            _ => line.end(button("[Fly this one]", Hit::Fly(w))),
        });
        if a.clash {
            out.push(Line::from(bad(
                "Another pilot had this name first. There you are shown with a \
                 number behind it. Take another name: password, record and chats stay.",
            )));
            out.push(Line::from(button(
                "[Take another name...]",
                Hit::Go(View::Rename(w)),
            )));
        }
        let at = self.pfrs_of(&a.book);
        if !at.is_empty() {
            out.push(label("PFRS:").and(text(at)));
        }
        if !here {
            out.push(Line::default());
            out.push(match k.stays {
                true => Line::from(grey(
                    "You stay logged in on this computer: it goes on once the PFRS answers.",
                )),
                false => Line::from(bad("You aren't logged in.")),
            });
            let b = button("[Log in...]", Hit::Go(View::Enter(w.0)));
            out.push(Line::from(b));
            return out;
        }
        let on = p.state.recovery;
        let line = label("Password:")
            .and(text("set"))
            .end(button("[Change]", Hit::Go(View::Change(w))));
        out.push(match on {
            true => line.end(button("[I forgot it...]", Hit::Go(View::Forgot(w.0)))),
            false => line,
        });
        let line = label("Email address:");
        out.push(match (on, self.mails(&w.0)) {
            (true, _) => line
                .and(text("linked"))
                .end(button("[Change]", Hit::Go(View::Email(w)))),
            (_, true) => line
                .and(bad("none linked"))
                .end(button("[Link one...]", Hit::Go(View::Email(w)))),
            _ => line.and(grey("this PFRS sends no emails")),
        });
        if !on {
            out.push(Line::from(bad(NO_EMAIL)));
        }
        out.push(Line::default());
        let line = label("This computer:");
        out.push(match k.stays {
            true => line
                .and(text("you stay logged in"))
                .end(button("[Ask me at every start]", Hit::Stays(w, false))),
            false => line
                .and(text("your password is asked for at every start"))
                .end(button("[Stay logged in]", Hit::Stays(w, true))),
        });
        out.push(
            Line::default()
                .end(button("[Log out everywhere...]", Hit::Go(View::Out(w))))
                .end(button("[Log out]", Hit::LogOut(w))),
        );
        out
    }

    /// The pages where something is typed.
    fn form(&self) -> Vec<Line> {
        let (about, label): (&str, &str) = match self.view {
            View::Make(_) => (
                "The name is yours in every zone that uses this PFRS. The password never leaves \
                 this computer, not even to the PFRS; take several words. The PFRS keeps \
                 just a scrambled mark of the email address.",
                "[Make this pilot]",
            ),
            View::Enter(_) if self.zone.is_some() => (
                "Name and password of your pilot. Then you go into the zone.",
                "[Log in]",
            ),
            View::Enter(_) => (
                "Name and password of your pilot.",
                "[Log in]",
            ),
            View::Forgot(_) => (
                "A code is sent to the email address linked to this pilot. With it you choose a \
                 new password, and have your pilot back at once.",
                "[Send me a code]",
            ),
            View::Code(_) => (
                "Type the code from the email within 10 minutes, and choose a new password. It \
                 counts at once, and everybody else who is logged in as you is logged out.",
                "[Take the new password]",
            ),
            View::Change(_) => (
                "On your other computers you type the new one from then on. Whoever is in a zone as \
                 you stays there until he leaves.",
                "[Change it]",
            ),
            View::Plain => (
                "Online you have this name, with ^ in front of it, while you have no pilot, or while \
                 the PFRS can't be reached. Your LAN name is another one: Local VS.",
                "[Take this name]",
            ),
            View::Out(_) => (
                "On every computer, this one too, your password is needed again, also where you \
                 chose to stay logged in. Whoever is in a zone as you stays there until he leaves. \
                 If somebody knows your password, change it instead: that logs everybody else out, \
                 too.",
                "[Log out everywhere]",
            ),
            View::Email(w) if self.needs_old(w) => (
                "If you forget your password, a code sent to this address gives you your pilot \
                 back. To change it, a code goes to the address you had before, too.",
                "[Send me the codes]",
            ),
            View::Email(_) => (
                "If you forget your password, a code sent to this address gives you your pilot \
                 back. The PFRS keeps only a scrambled mark of the address. A code goes there \
                 now, so that a slip shows.",
                "[Send me a code]",
            ),
            View::Linked(_, false) => (
                "Type the code from the email within 10 minutes. Then the address is linked.",
                "[Link this address]",
            ),
            View::Linked(_, true) => (
                "Type both codes within 10 minutes: one went to the new address, one to the \
                 address you had before.",
                "[Link the new address]",
            ),
            View::Rename(_) => (
                "Your old name stays taken, so nobody can pass for you with it.",
                "[Take this name]",
            ),
            View::All | View::One(_) | View::Delete(_) => ("", ""),
        };
        let mut out = vec![Line::from(grey(about)), Line::default()];
        for (f, _) in self.fields.iter().filter(|f| self.has(f.0)) {
            let row = self.row(*f);
            out.push(row);
        }
        match self.view {
            View::Make(_) if self.value(Field::Email).trim().is_empty() => {
                out.push(Line::default());
                out.push(Line::from(bad(NO_EMAIL)));
            }
            _ => {}
        }
        if self.made {
            out.push(Line::from(grey(
                "  Write this password down. Four words that mean nothing are hard to guess.",
            )));
        }
        if matches!(self.view, View::Make(_) | View::Enter(_) | View::Code(_)) {
            let t = match self.stay {
                true => "[x] Stay logged in on this computer",
                false => "[ ] Stay logged in on this computer",
            };
            out.push(Line::default());
            out.push(Line::from(grey("  ")).and(button(t, Hit::Stay(!self.stay))));
            if self.stay {
                out.push(Line::from(grey(
                    "  Not on a computer that others use: whoever sits there is you, then.",
                )));
            }
        }
        out.push(Line::default());
        out.push(Line::from(button(label, Hit::Do)));
        match self.view {
            // (On a new computer he may have one all the same.)
            View::Make(b) if self.zone.is_some() => {
                out.push(Line::default());
                out.push(
                    Line::from(grey("You have a pilot?"))
                        .end(button("[Log in...]", Hit::Go(View::Enter(b)))),
                );
            }
            View::Code(b) => {
                let wait = self
                    .sent
                    .as_ref()
                    .map_or(0, |s| SEND_AGAIN.saturating_sub(s.1.elapsed().as_secs()));
                out.push(Line::default());
                let line = Line::from(grey("No email after a minute? Look into spam, or:"));
                out.push(match wait {
                    0 => line.end(button("[Send again...]", Hit::Go(View::Forgot(b)))),
                    s => line.end(grey(format!("Send again in {s} s"))),
                });
            }
            View::Linked(w, _) => {
                out.push(Line::default());
                out.push(
                    Line::from(grey("No email after a minute? Look into spam, or:"))
                        .end(button("[Send again...]", Hit::Go(View::Email(w)))),
                );
            }
            View::Enter(b) if self.mails(&b) => {
                out.push(Line::default());
                out.push(
                    Line::from(grey("Forgot your password?"))
                        .end(button("[A code by email...]", Hit::Go(View::Forgot(b)))),
                );
            }
            // (While they are being asked nobody knows.)
            View::Enter(_) if !self.dbs.is_empty() => {
                out.push(Line::default());
                out.push(Line::from(grey(
                    "This PFRS sends no emails: a forgotten password can't be reset.",
                )));
            }
            _ => {}
        }
        out
    }

    /// One frame of the game's keyboard and mouse. True: it is closed.
    pub fn frame(&mut self, kb: &crate::controls::Keyboard) -> bool {
        use crate::options::{Key, KeyState};
        use macroquad::prelude::KeyCode;
        let key = |k| kb.pressed(Key::Code(k));
        let mut list = std::mem::take(&mut self.list);
        let press = panel::mouse(self, &mut list);
        self.list = list;
        let i = Input {
            letters: std::iter::from_fn(macroquad::prelude::get_char_pressed).collect(),
            back: kb.backspaces(),
            enter: key(KeyCode::Enter) || key(KeyCode::KpEnter) || key(KeyCode::Tab),
            esc: key(KeyCode::Escape),
            press,
            ..Default::default()
        };
        Pages::update(self, i);
        self.done
    }

    pub fn draw(&mut self, font: &look::text::BitmapFont) {
        let mut list = std::mem::take(&mut self.list);
        panel::draw_in_front(self, &mut list, font, None, 0.97, "");
        self.list = list;
    }
}

const ON_ITS_WAY: &str = "If name and address fit, a code is on its way. Look into spam too.";
/// Seconds until he may ask for another code.
const SEND_AGAIN: u64 = 60;
/// (The owner's own words, 2026-12-31.)
const NO_EMAIL: &str = "If you do choose not to link an email address to this pilot account, and \
                        forget/lose your password, you will not be able to receive a password reset \
                        code.";

pub fn open(dir: &Path, w: Which) -> Result<Account, String> {
    let mut all = Account::all(dir).into_iter();
    all.find(|a| which(a) == w)
        .ok_or_else(|| "That pilot isn't on this computer.".into())
}

/// This one is flown from now on; `None`: play without.
fn chosen(dir: &Path, id: Option<&Id>) {
    let t = id.map_or(NONE.to_owned(), |i| hex(i));
    let _ = net::files::write_whole(&last_file(dir), t.as_bytes());
}

impl Pages for Window {
    type Hit = Hit;
    fn title(&self) -> &'static str {
        match self.view {
            View::All | View::One(_) => "Your pilot",
            View::Make(_) => "Make a pilot",
            View::Enter(_) => "Log in",
            View::Out(_) => "Log out everywhere",
            View::Plain => "Your name without a pilot",
            View::Forgot(_) | View::Code(_) => "Password forgotten",
            View::Change(_) => "Another password",
            View::Email(_) | View::Linked(..) => "Your email address",
            View::Delete(_) => "Delete a pilot",
            View::Rename(_) => "Another name",
        }
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let back = match self.view {
            View::All => None,
            View::Change(w) | View::Email(w) | View::Linked(w, _) => Some(View::One(w)),
            View::Out(w) | View::Rename(w) => Some(View::One(w)),
            View::Forgot(b) | View::Code(b) if self.zone == Some(View::Enter(b)) => {
                Some(View::Enter(b))
            }
            View::Delete(_) | View::Plain => Some(View::All),
            v => Some(self.zone.unwrap_or(View::All)).filter(|to| *to != v),
        };
        // (Back to the zones: also from a page that has done its work.)
        let worked = |b: View| b != View::All && self.zone == Some(b) && self.may_enter();
        if self.zone.is_some() && back.is_none_or(worked) {
            return vec![("Back", Hit::Close, false)];
        }
        let mut all = Vec::new();
        if let Some(b) = back {
            all.push(("Back", Hit::Go(b), false));
        }
        all.push(("Close", Hit::Close, false));
        all
    }
    fn lines(&self) -> Vec<Line> {
        let all = match self.view {
            View::All => self.all_lines(),
            View::One(w) => self.one_lines(w),
            View::Delete(w) => return self.delete_lines(w),
            View::Linked(..) if self.may_enter() => {
                let mut all = self.form();
                all.push(Line::default());
                all.push(Line::from(button(
                    "[Do that later, and enter the zone]",
                    Hit::EnterZone,
                )));
                return all;
            }
            _ => return self.form(),
        };
        let enter =
            (self.may_enter()).then(|| Line::from(button("[Enter the zone]", Hit::EnterZone)));
        let first = enter.into_iter().chain(self.not_yet());
        first
            .flat_map(|l| [l, Line::default()])
            .chain(all)
            .collect()
    }
    fn typing(&self) -> Option<Hit> {
        self.typing.map(Hit::Type)
    }
    fn question(&self) -> Option<Question<Hit>> {
        Some(Question {
            title: self.title().into(),
            text: self.wrong.clone()?,
            answers: vec![("[OK]".into(), Hit::Ok)],
        })
    }
    fn note(&self) -> Option<&str> {
        match &self.job {
            Some(_) if matches!(self.view, View::Make(_) | View::Rename(_)) => {
                Some("Your computer earns the name: this takes up to a minute...")
            }
            Some(_) => Some("One moment..."),
            None => self.note.as_deref(),
        }
    }
    fn progress(&self) -> Option<f32> {
        self.job
            .as_ref()
            .and_then(|_| accounts::lock::work_so_far())
    }
    fn follows(&self) -> bool {
        false
    }
    /// (Owner, 2027-01-01: not the whole height of the screen.)
    fn small(&self) -> Option<usize> {
        Some(match self.view {
            View::Enter(_) | View::Forgot(_) | View::Code(_) | View::Linked(..) => 60,
            _ => 76,
        })
    }
    fn update(&mut self, i: Input) {
        self.watch();
        if self.wrong.is_some() {
            if i.enter || i.esc || i.press == Some(Hit::Ok) {
                self.wrong = None;
            }
            return;
        }
        if let Some(f) = self.typing.filter(|_| self.job.is_none()) {
            if let Some(x) = self.fields.iter_mut().find(|x| x.0 == f) {
                x.1.typed(&i.letters, i.back);
            }
            if i.enter {
                // To the next line; after the last it is done.
                let at = self.fields.iter().position(|x| x.0 == f).unwrap_or(0);
                let next = self.fields.iter().skip(at + 1).find(|x| self.has(x.0));
                match next {
                    Some(n) => self.typing = Some(n.0),
                    None => self.press(Hit::Do),
                }
            }
        }
        if i.esc {
            match self.tabs().first() {
                Some((_, h, _)) => self.press(*h),
                None => self.done = true,
            }
        }
        if let Some(h) = i.press {
            self.press(h);
        }
    }
    fn done(&self) -> bool {
        self.done
    }
}
