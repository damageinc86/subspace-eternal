//! "Your pilot": the window for everything a player does with his accounts
//! on the internet. What waits for a database or is slow on purpose runs on
//! a thread of its own ([`Window::job`]).
//!
//! A password is only ever typed here. Nothing a zone sends can open this
//! window or change a word in it.

use crate::freeze_log::event;
use accounts::book::{By, Deed, Hash, WAIT};
use accounts::lock::{make_password, make_words};
use accounts::pilot::{self, unix, Account, Found, Open, Talk};
use accounts::say::Computer;
use look::panel::{self, bad, bright, button, grey, head, text, Pages, Question};
use look::widgets::{List, TextField};
use net::directory::PORT;
use net::player::{Id, Key};
use net::quic::{connect_to, Reach, Target};
use net::veil::{self, Lock};
use server::pilots::day;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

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
    /// The password is forgotten, and no computer of his is at hand.
    Forgot(Id),
    /// The code that came by email.
    Code(Id),
    ByWords(Id),
    /// The password is forgotten, on one of his computers.
    Here(Which),
    Change(Which),
    Email(Which),
    Words(Which),
    Remove(Which, Id),
    /// A first pilot code.
    Coded(Which),
    Stop(Which, Hash),
    /// Another name: somebody else has his where he plays.
    Rename(Which),
    /// Off this computer.
    Delete(Which),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Name,
    Password,
    /// The pilot code.
    Pilot,
    New,
    Again,
    Email,
    Code,
    Words,
    Label,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Go(View),
    Type(Field),
    /// Do what this page is for.
    Do,
    MakePassword,
    EmailOff,
    /// Fly this one, or none, where this book is used.
    Fly(Which),
    Without(Id),
    Delete(Which),
    Look,
    Close,
    Ok,
}

/// A pilot database, and the directory it is found by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Db {
    /// The group its new pilots are of, and all it knows.
    pub book: Id,
    pub marks: Vec<Id>,
    pub directory: String,
    pub mail: bool,
}

/// What a job brings back.
enum Done {
    /// To say, and where to go then.
    Said(String, View),
    Computers(Which, Vec<Computer>),
}

struct Known {
    pilot: Option<pilot::Pilot>,
    open: Vec<Open>,
    is_in: bool,
    must_tell: bool,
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
    looking: Option<JoinHandle<(Vec<Db>, Option<String>)>>,
    computers: Option<(Which, Vec<Computer>)>,
    note: Option<String>,
    wrong: Option<String>,
    /// Twelve new words, shown once.
    words: String,
    /// A password we made up: it must be seen.
    made: bool,
    name: String,
    list: List,
    done: bool,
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

/// A computer's name in its owner's list.
fn own_label() -> String {
    let n = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME"));
    let n = net::directory::plain(&n.unwrap_or_default(), accounts::say::MAX_LABEL);
    if n.is_empty() {
        "My computer".into()
    } else {
        n
    }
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
            let link = connect_to(Target::read(&a, PORT)?, None, reach)?;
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
    let good = |t: &Talk| t.marks.contains(book);
    let all: Vec<Talk> = all.into_iter().map(|t| t.1).filter(good).collect();
    if all.is_empty() {
        return Err(why.unwrap_or_else(|| {
            "None of your directories knows these pilots. Ask for the address of the zone's \
             directory, and add it under Zones, \"Add Zone...\" beside Online Zones."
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
            if t.marks.contains(book) {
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
        "None of your directories that answer leads to this zone's pilot database. Ask for the \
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
fn look_up(dir: &Path, directories: &[String]) -> (Vec<Db>, Option<String>) {
    let (all, why) = talks(dir, directories);
    let mut found = Vec::<Db>::new();
    for (directory, t) in all {
        // (Of several with the same pilots one is enough here.)
        if directories.contains(&directory) && !found.iter().any(|f| f.marks.contains(&t.mark)) {
            found.push(Db {
                book: t.mark,
                marks: t.marks.clone(),
                mail: t.mail,
                directory,
            });
        }
    }
    (found, why)
}

pub struct News {
    pub asks: Vec<(Which, String, Open)>,
    /// The database doesn't know yet of something that was stopped.
    pub must: bool,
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
    for (_, mut t) in own.filter(|(d, _)| directories.contains(d)) {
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

/// News about the accounts on this computer: of each the requests that
/// wait. For a thread in the background.
pub fn news(dir: &Path, directories: &[String]) -> News {
    let (mut out, mut must) = (Vec::new(), false);
    forget_others(dir);
    bring(dir, directories);
    for mut a in Account::all(dir) {
        if let Ok(mut t) = talk(dir, directories, &a.book) {
            let _one = one_at_a_time();
            if let Err(e) = a.refresh(&mut t) {
                event(format_args!("ERROR online: news about a pilot: {e}"));
            }
        }
        let own = a.key.id();
        let name = a.name.clone();
        must |= a.must_tell();
        // (Not those of this very computer: he asked himself.)
        let others = a.open_requests(unix()).into_iter().filter(|o| {
            !matches!(&o.deed, Deed::Ask { device, .. } if *device == own)
                && !matches!(o.deed, Deed::Words(_))
        });
        out.extend(others.map(|o| (which(&a), name.clone(), o)));
    }
    News {
        asks: out,
        must,
        places: places(dir),
    }
}

/// A zone told of requests about our pilot. Whether one is news.
pub fn heard(dir: &Path, w: Which, story: &[u8]) -> bool {
    open(dir, w).is_ok_and(|mut a| a.hear(story).unwrap_or(false))
}

/// The account to enter a zone with that uses this book.
pub fn account(dir: &Path, book: &Id) -> Option<Account> {
    let mut all: Vec<Account> = Account::all(dir)
        .into_iter()
        .filter(|a| a.is_in(unix()))
        .collect();
    let last = last(dir, book);
    if last == NONE {
        return None;
    }
    // (A zone takes pilots of any group: they prove themselves.)
    let i = all.iter().position(|a| last == hex(&a.id));
    let i = i.or_else(|| all.iter().position(|a| a.book == *book));
    (!all.is_empty()).then(|| all.swap_remove(i.unwrap_or(0)))
}

/// He wants to play without a pilot.
const NONE: &str = "none";

fn last_file(dir: &Path) -> PathBuf {
    dir.join("pilots").join("last.txt")
}

/// Whom he flew last. (Before, one for each group.)
fn last(dir: &Path, book: &Id) -> String {
    let old = dir
        .join("pilots")
        .join(format!("last-{}.txt", hex(&book[..8])));
    let t = std::fs::read_to_string(last_file(dir)).or_else(|_| std::fs::read_to_string(old));
    t.unwrap_or_default().trim().to_owned()
}

pub fn without(dir: &Path, book: &Id) -> bool {
    last(dir, book) == NONE
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// To be said once.
fn first_code(a: &Account) -> String {
    format!(" Write down your pilot code: {}.", a.code())
}

/// With the pilot code, where this computer doesn't know it.
fn open_with(dir: &Path, w: Which, code: &str) -> Result<Account, String> {
    let mut a = open(dir, w)?;
    a.type_code(code)?;
    Ok(a)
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
            computers: None,
            note: None,
            wrong: None,
            words: String::new(),
            made: false,
            name: server::name::clean(name.trim_start_matches('^')),
            list: List::default(),
            done: false,
            playing: None,
        };
        w.go(view);
        w.press(Hit::Look);
        w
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
        let now = unix();
        let known = self.accounts.iter().map(|a| Known {
            pilot: a.pilot(now),
            open: a.open_requests(now),
            is_in: a.is_in(now),
            must_tell: a.must_tell(),
            flown: account(&self.dir, &a.book).is_some_and(|f| f.id == a.id),
        });
        self.known = known.collect();
    }

    fn go(&mut self, v: View) {
        self.view = v;
        self.list.first = 0;
        self.wrong = None;
        self.made = false;
        self.words.clear();
        self.reload();
        use Field::*;
        let fields: &[Field] = match v {
            View::All | View::One(_) | View::Delete(_) => &[],
            View::Rename(_) => &[Name, Password],
            View::Make(_) => &[Name, New, Again, Email, Label],
            View::Enter(_) => &[Name, Password, Pilot, Label],
            View::Forgot(_) => &[Name, Email],
            View::Code(_) => &[Name, Code, New, Again, Label],
            View::ByWords(_) => &[Name, Words, New, Again, Label],
            View::Here(_) => &[New, Again],
            View::Change(_) => &[Password, New, Again],
            View::Email(_) => &[Password, Email],
            View::Words(_) | View::Remove(..) | View::Stop(..) | View::Coded(_) => &[Password],
        };
        // Where the password was changed on another computer.
        let of = match v {
            View::Change(w)
            | View::Email(w)
            | View::Words(w)
            | View::Coded(w)
            | View::Remove(w, _)
            | View::Rename(w)
            | View::Stop(w, _) => self.accounts.iter().find(|a| which(a) == w),
            _ => None,
        };
        let mut fields = fields.to_vec();
        if of.is_some_and(Account::code_is_unknown) {
            fields.insert(1, Pilot);
        }
        let name = match (self.value(Name), v) {
            // (From one page to the next about the same pilot.)
            (n, View::Code(_) | View::Forgot(_) | View::ByWords(_)) if !n.is_empty() => n,
            _ => self.name.clone(),
        };
        self.fields = (fields.iter())
            .map(|f| {
                let t = match f {
                    Name => TextField::new(&name, accounts::book::LONGEST_NAME),
                    Label => TextField::new(&own_label(), accounts::say::MAX_LABEL),
                    Words => TextField::new("", 140),
                    // (Two codes, if two directories sent one.)
                    Code => TextField::new("", 24),
                    Pilot => TextField::new("", 12),
                    Email => TextField::new("", accounts::say::MAX_EMAIL),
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
        if let View::Words(_) = v {
            match make_words() {
                Ok(w) => self.words = w.to_string(),
                Err(e) => self.wrong = Some(e),
            }
        }
        if let View::One(w) = v {
            self.look_at(w);
        }
    }

    /// His computers, and what is new.
    fn look_at(&mut self, w: Which) {
        self.computers = None;
        let (dir, all) = (self.dir.clone(), self.directories.clone());
        self.job(move || {
            let mut a = open(&dir, w)?;
            let mut t = talk(&dir, &all, &w.0)?;
            a.refresh(&mut t)?;
            let list = if a.is_in(unix()) {
                a.computers(&mut t)?
            } else {
                Vec::new()
            };
            Ok(Done::Computers(w, list))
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

    fn watch(&mut self) {
        if self.looking.as_ref().is_some_and(JoinHandle::is_finished) {
            let found = self.looking.take().map(JoinHandle::join);
            if let Some(Ok((dbs, wrong))) = found {
                // (Not over a page where he is busy.)
                if dbs.is_empty() && self.view == View::All {
                    self.wrong = wrong.filter(|w| w != directory_without());
                }
                self.dbs = dbs;
            }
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
            Ok(Done::Computers(w, all)) => {
                self.computers = Some((w, all));
                self.reload();
            }
            Err(e) => self.wrong = Some(e),
        }
    }

    pub fn press(&mut self, h: Hit) {
        if self.job.is_some() && !matches!(h, Hit::Close | Hit::Type(_) | Hit::Look) {
            return;
        }
        match h {
            Hit::Go(v) => {
                self.note = None;
                self.go(v);
                if v == View::All && self.dbs.is_empty() {
                    self.press(Hit::Look);
                }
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
            Hit::Look => {
                if self.looking.is_none() {
                    let (dir, all) = (self.dir.clone(), self.directories.clone());
                    self.looking = Some(std::thread::spawn(move || look_up(&dir, &all)));
                }
            }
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
            Hit::Close => self.done = true,
            Hit::Ok => self.wrong = None,
            Hit::Do => self.act(false),
            Hit::EmailOff => self.act(true),
        }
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
        if last(&self.dir, &w.0) == hex(&w.1) {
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
        let from = match &self.directory_of(&w.0)[..] {
            "" => "a directory that doesn't answer now, or isn't in your list".to_owned(),
            d => format!("the directory {d}"),
        };
        let mut out = vec![
            Line::from(bright(a.name.clone())).and(grey(format!("   of {from}"))),
            Line::default(),
            Line::from(text(
                "This takes the pilot off this computer, with his private chats that are kept here. \
                 It can't be undone.",
            )),
            Line::default(),
            Line::from(grey(
                "In the pilot database he stays, with his name and record: nobody else can take the \
                 name. To fly him here again you need his password, and his pilot code if he has one.",
            )),
        ];
        let devices = k.pilot.as_ref().map_or(0, |p| p.state.devices.len());
        if devices <= 1 {
            out.push(Line::default());
            out.push(Line::from(bad(
                "No other computer knows him. Without the password only email recovery or the 12 words \
                 bring him back, if you turned them on.",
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

    fn act(&mut self, off: bool) {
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
        let (email, code, words, label) = (get(Email), get(Code), get(Words), get(Label));
        let pilot_code = get(Pilot);
        let new_words = self.words.clone();
        let first = self.first_key(&v);
        self.job(move || {
            let said = |t: &str, v| Ok(Done::Said(t.into(), v));
            let week = "It counts in 7 days.";
            match v {
                View::All | View::One(_) | View::Delete(_) => Err("Nothing to do here.".into()),
                View::Make(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let who = (&name[..], &new[..], &email[..]);
                    let a = pilot::make(&dir, &mut t, who, &label, first.as_deref())?;
                    chosen(&dir, Some(&a.id));
                    said(
                        &format!(
                            "Your pilot is made. Write down your pilot code: {}",
                            a.code()
                        ),
                        View::One(which(&a)),
                    )
                }
                View::Enter(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let who = (&name[..], &password[..], &pilot_code[..]);
                    let mut a = pilot::enter(&dir, &mut t, who, &label)?;
                    chosen(&dir, Some(&a.id));
                    // (From before there were codes: now he has one.)
                    let old = a.code().is_empty() && a.get_code(&mut t, &password).is_ok();
                    let code = if old { first_code(&a) } else { String::new() };
                    let t = format!("This computer knows you from now on.{code}");
                    said(&t, View::One(which(&a)))
                }
                View::Forgot(book) => {
                    let n = pilot::mail(&mut all_talks(&dir, &all, &book)?, &name, &email)?;
                    said(
                        if n > 1 {
                            "If name and address fit, two codes are on their way, one from each of \
                             two directories. Look into spam too, and type both."
                        } else {
                            "If name and address fit, a code is on its way. Look into spam too."
                        },
                        View::Code(book),
                    )
                }
                View::Code(book) => {
                    let mut t = all_talks(&dir, &all, &book)?;
                    let a = pilot::recover(&dir, &mut t, (&name, &code, &new), &label)?;
                    said(
                        &format!("{week} Write down your new pilot code: {}.", a.code()),
                        View::One(which(&a)),
                    )
                }
                View::ByWords(book) => {
                    let mut t = talk(&dir, &all, &book)?;
                    let a = pilot::recover_by_words(&dir, &mut t, (&name, &words, &new), &label)?;
                    chosen(&dir, Some(&a.id));
                    said(
                        &format!(
                            "You have your pilot back. Write down your new pilot code: {}.",
                            a.code()
                        ),
                        View::One(which(&a)),
                    )
                }
                View::Here(w) => {
                    let mut a = open(&dir, w)?;
                    a.ask_here(&mut talk(&dir, &all, &w.0)?, &new)?;
                    let code = a.next_code().map_or(String::new(), |c| {
                        format!(" Write down your new pilot code: {c}.")
                    });
                    said(
                        &format!("{week} You can play all the while.{code}"),
                        View::One(w),
                    )
                }
                View::Change(w) => {
                    let mut a = open_with(&dir, w, &pilot_code)?;
                    let old = a.code().is_empty() && !a.code_is_unknown();
                    a.change(&mut talk(&dir, &all, &w.0)?, &password, &new)?;
                    let code = if old { first_code(&a) } else { String::new() };
                    said(&format!("You have a new password.{code}"), View::One(w))
                }
                View::Coded(w) => {
                    let mut a = open_with(&dir, w, &pilot_code)?;
                    a.get_code(&mut talk(&dir, &all, &w.0)?, &password)?;
                    said(first_code(&a).trim(), View::One(w))
                }
                View::Email(w) => {
                    let to = (!off).then_some(&email[..]);
                    let mut a = open_with(&dir, w, &pilot_code)?;
                    let mut both = all_talks(&dir, &all, &w.0)?;
                    if to.is_some() {
                        // (Those that can send emails.)
                        both.retain(|t| t.mail);
                    }
                    let none = "No directory of yours sends recovery emails.";
                    let mut both = both.iter_mut();
                    let first = both.next().ok_or(none)?;
                    let second = both.next();
                    let two = second.is_some();
                    a.email(first, second, &password, to)?;
                    said(
                        match (off, two) {
                            (true, _) => "Recovery by email is off.",
                            (_, true) => {
                                "Recovery by email is on. Two directories have to confirm it, so \
                                 neither can do it alone."
                            }
                            _ => {
                                "Recovery by email is on. Only one directory confirms it. Do this \
                                 again once you know a second one: then neither can do it alone."
                            }
                        },
                        View::One(w),
                    )
                }
                View::Rename(w) => {
                    let mut a = open_with(&dir, w, &pilot_code)?;
                    a.rename(&mut talk(&dir, &all, &w.0)?, &password, &name)?;
                    said("That is your name from now on.", View::One(w))
                }
                View::Words(w) => {
                    open_with(&dir, w, &pilot_code)?.words(&mut talk(&dir, &all, &w.0)?, &password, &new_words)?;
                    said(&format!("Keep the words safe. {week}"), View::One(w))
                }
                View::Remove(w, device) => {
                    open_with(&dir, w, &pilot_code)?.remove(&mut talk(&dir, &all, &w.0)?, &password, &device)?;
                    said("That computer is off your list.", View::One(w))
                }
                View::Stop(w, ask) => {
                    use accounts::pilot::Stopped::*;
                    let did = open_with(&dir, w, &pilot_code)?.stop(talk(&dir, &all, &w.0), &password, ask)?;
                    let what = match did {
                        Everywhere => {
                            "Stopped. Think about a new password, if somebody could know yours."
                        }
                        NotThereYet => {
                            "Stopped here and in the zones you enter. The database doesn't know yet."
                        }
                        TooLate => {
                            return Err("This came too late: it counts at the database already. Only \
                                        zones that heard of it lately still take you. To get your \
                                        pilot back, use your 12 recovery words or a code by email: \
                                        \"Your pilot\", [Name and password...]."
                                .into())
                        }
                    };
                    said(what, View::One(w))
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
            Field::Name if matches!(self.view, View::Rename(_)) => "New name:",
            Field::Name => "Name:",
            Field::Password => "Password:",
            Field::Pilot => "Pilot code:",
            Field::New if self.fields.iter().any(|x| x.0 == Field::Password) => "New password:",
            Field::New => match self.view {
                View::Make(_) => "Password:",
                _ => "New password:",
            },
            Field::Again => "Again:",
            Field::Email => "Email address:",
            Field::Code => "Code:",
            Field::Words => "The 12 words:",
            Field::Label => "This computer:",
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

    fn directory_of(&self, book: &Id) -> String {
        let d = self.dbs.iter().find(|d| d.marks.contains(book));
        d.map_or(String::new(), |d| d.directory.clone())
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
                "With a pilot your name and your record are yours in every zone of a directory, on \
                 every computer of yours. Without one you can still play, with ^ before your name.",
            )),
            Line::default(),
        ];
        for (a, k) in self.accounts.iter().zip(&self.known) {
            let at = match self.directory_of(&a.book) {
                // (While they are being asked nobody knows.)
                at if at.is_empty() && self.looking.is_none() => {
                    "directory not found right now".into()
                }
                at => at,
            };
            let line = Line::from(text(format!("  {:<25}", a.name))).and(grey(format!("{at:<34}")));
            let line = if k.is_in {
                line
            } else if k.open.is_empty() {
                line.and(bad("not on this computer any more"))
            } else {
                line.and(grey("waiting"))
            };
            out.push(
                line.end(button("[Open]", Hit::Go(View::One(which(a)))))
                    .end(button("[Delete...]", Hit::Go(View::Delete(which(a))))),
            );
        }
        if !self.accounts.is_empty() {
            out.push(Line::default());
        }
        if self.directories.is_empty() {
            out.push(Line::from(grey(
                "First add a directory: Zones, \"Add Zone...\" beside Online Zones, \"Add a directory...\".",
            )));
        } else if self.dbs.is_empty() && self.looking.is_some() {
            out.push(Line::from(grey("Asking your directories...")));
        } else if self.dbs.is_empty() {
            out.push(
                Line::from(grey(
                    "None of your directories has a pilot database, or none answers.",
                ))
                .end(button("[Look again]", Hit::Look)),
            );
        }
        for d in &self.dbs {
            out.push(head(format!(
                "Pilot database of the directory {}",
                d.directory
            )));
            out.push(
                Line::from(grey("  New here?"))
                    .end(button("[Make a pilot...]", Hit::Go(View::Make(d.book)))),
            );
            out.push(
                Line::from(grey("  Your pilot is on another computer?")).end(button(
                    "[Name and password...]",
                    Hit::Go(View::Enter(d.book)),
                )),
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
        let here = p.state.devices.contains(&a.key.id());
        let mut out = Vec::new();
        for o in &k.open {
            let own = matches!(&o.deed, Deed::Ask { device, .. } if *device == a.key.id());
            let since = day(o.due.saturating_sub(WAIT));
            let due = day(o.due);
            let what = match &o.deed {
                Deed::Words(_) => {
                    format!("Recovery words were set on {since}. They count on {due}.")
                }
                _ if own => {
                    format!("You asked for a new password here on {since}. It counts on {due}.")
                }
                Deed::Ask { by: By::Email, .. } => format!(
                    "Somebody asked for a new password by email on {since}. It counts on {due}."
                ),
                _ => format!(
                    "Somebody asked for a new password on one of your computers on {since}. It \
                     counts on {due}."
                ),
            };
            out.push(Line::from(if own { bright(what) } else { bad(what) }));
            out.push(
                Line::from(grey("  Not you, or not wanted any more?"))
                    .end(button("[Stop this...]", Hit::Go(View::Stop(w, o.ask)))),
            );
            out.push(Line::default());
        }
        let flown = k.flown;
        let line = label("Name:").and(text(a.name.clone()));
        out.push(match (here, flown) {
            (true, true) => line
                .and(grey("   you fly this one"))
                .end(button("[Play without a pilot]", Hit::Without(w.0))),
            (true, false) => line.end(button("[Fly this one]", Hit::Fly(w))),
            _ => line,
        });
        if a.clash {
            out.push(Line::from(bad(
                "Another pilot had this name first in your directory. There you are shown with a \
                 number behind it. Take another name: password, record and chats stay.",
            )));
            out.push(Line::from(button(
                "[Take another name...]",
                Hit::Go(View::Rename(w)),
            )));
        }
        if k.must_tell {
            out.push(Line::from(bad(
                "The database doesn't know yet that you stopped a request. Your game tells it as \
                 soon as it answers: let it run within the 7 days.",
            )));
        }
        let at = self.directory_of(&a.book);
        if !at.is_empty() {
            out.push(label("Database:").and(text(at)));
        }
        if !here {
            // (By the database: what only we still doubt helps nobody here.)
            let waits = p
                .open
                .iter()
                .any(|o| matches!(&o.deed, Deed::Ask { device, .. } if *device == a.key.id()));
            out.push(Line::default());
            out.push(Line::from(grey(if waits {
                "This computer can't fly him until then."
            } else {
                "This computer isn't on his list any more."
            })));
            if !waits {
                let b = button("[Name and password...]", Hit::Go(View::Enter(w.0)));
                out.push(Line::from(b));
            }
            return out;
        }
        out.push(
            label("Password:")
                .and(text("set"))
                .end(button("[Change]", Hit::Go(View::Change(w))))
                .end(button("[I forgot it...]", Hit::Go(View::Here(w)))),
        );
        let get = a.code().is_empty() && !a.code_is_unknown() && a.next_code().is_none();
        let line = label("Pilot code:").and(match a.code() {
            "" if a.code_is_unknown() => {
                grey("changed on another computer of yours: it is shown there")
            }
            "" if a.next_code().is_some() => grey("none until your new password counts"),
            "" => bad("none yet: get one, it makes his lock safe"),
            c => bright(c.to_owned()),
        });
        out.push(match get {
            true => line.end(button("[Get one...]", Hit::Go(View::Coded(w)))),
            false => line,
        });
        if !a.code().is_empty() {
            out.push(label("").and(grey(
                "Write it down: a new computer asks for it beside the password.",
            )));
        }
        let on = p.state.recovery;
        let line = label("Email recovery:").and(if on {
            text("on")
        } else {
            grey("off: forget the password and lose your computers, and he is lost")
        });
        out.push(if on || self.mails(&w.0) {
            line.end(button("[Change]", Hit::Go(View::Email(w))))
        } else {
            line
        });
        let line = label("Recovery words:");
        out.push(match p.state.words {
            Some(_) => line.and(text("set")),
            None => line
                .and(grey("none"))
                .end(button("[Write down 12 words...]", Hit::Go(View::Words(w)))),
        });
        out.push(Line::default());
        out.push(head("Computers he is on"));
        let known = self.computers.as_ref().filter(|c| c.0 == w).map(|c| &c.1);
        for d in &p.state.devices {
            let c = known.and_then(|k| k.iter().find(|c| c.key == *d));
            let name = c.map_or("(unknown)", |c| &c.label[..]);
            let line = Line::from(text(format!("  {name:<26}")));
            out.push(if *d == a.key.id() {
                line.and(grey("this one"))
            } else {
                let seen = c.map_or(String::new(), |c| format!("last here on {}", day(c.seen)));
                line.and(grey(seen))
                    .end(button("[Remove...]", Hit::Go(View::Remove(w, *d))))
            });
        }
        out
    }

    /// The pages where something is typed.
    fn form(&self) -> Vec<Line> {
        let (about, label): (&str, &str) = match self.view {
            View::Make(_) => (
                "The name is yours in every zone of this directory, and of all that share its pilots. The password never leaves this \
                 computer, not even to the database; take several words. You also get a pilot code to \
                 write down, for other computers. The email address is only \
                 to get your pilot back, and the database keeps just a scrambled mark of it. You \
                 can leave it empty.",
                "[Make this pilot]",
            ),
            View::Enter(_) => (
                "Name, password and pilot code of your pilot. From then on this computer knows you. The \
                 code stands on the page \"Your pilot\" of a computer that knows you already.",
                "[Enter]",
            ),
            View::Forgot(_) => (
                "If your pilot has an email address, a code is sent there. The new password counts \
                 after 7 days; if you still have one of your computers, play on there meanwhile.",
                "[Send me a code]",
            ),
            View::Code(_) => (
                "Type the code from the email within 10 minutes, and choose a new password. It \
                 counts after 7 days.",
                "[Take the new password]",
            ),
            View::ByWords(_) => (
                "With your 12 recovery words you have your pilot back at once. All other computers \
                 go off his list.",
                "[Give me my pilot back]",
            ),
            View::Here(_) => (
                "Choose a new password. It counts after 7 days, so that nobody who only has your \
                 computer can lock you out. You can play all the while. Your other computers will \
                 have to enter with the new password then.",
                "[Take the new password]",
            ),
            View::Change(_) => (
                "All your computers stay on the list. Requests that still wait are over, also \
                 recovery words set less than 7 days ago.",
                "[Change it]",
            ),
            View::Email(_) => (
                "If you forget your password and lose your computers, a code sent to this address \
                 gives you your pilot back, after 7 days. The database keeps only a scrambled mark \
                 of the address.",
                "[Turn on for this address]",
            ),
            View::Words(_) => (
                "Write these 12 words on paper, in this order, and keep it safe. With them you get \
                 your pilot back even from somebody who knows your password. Whoever has them has \
                 your pilot. They are shown only now, and count after 7 days.",
                "[I wrote them down]",
            ),
            View::Coded(_) => (
                "Your pilot is from before there were pilot codes. A code is mixed into your password, so \
                 nobody can guess his way in, not even the owner of a directory. The password stays \
                 the same. Only a new computer asks for the code.",
                "[Get my pilot code]",
            ),
            View::Remove(..) => (
                "That computer can't fly your pilot any more. If it was stolen, change your \
                 password too.",
                "[Remove it]",
            ),
            View::Stop(..) => (
                "Your password stops it. If you didn't ask for it, somebody has one of your \
                 computers, or can read your email: see to that too.",
                "[Stop this]",
            ),
            View::Rename(_) => (
                "Your old name stays taken, so nobody can pass for you with it.",
                "[Take this name]",
            ),
            View::All | View::One(_) | View::Delete(_) => ("", ""),
        };
        let mut out = vec![Line::from(grey(about)), Line::default()];
        if !self.words.is_empty() {
            let all: Vec<&str> = self.words.split(' ').collect();
            for (i, some) in all.chunks(4).enumerate() {
                let some = some.iter().enumerate();
                let some = some.map(|(j, w)| format!("{:>2}. {w:<12}", 4 * i + j + 1));
                out.push(Line::from(bright(format!(
                    "  {}",
                    some.collect::<String>()
                ))));
            }
            out.push(Line::default());
        }
        for (f, _) in self.fields.iter().filter(|f| self.has(f.0)) {
            out.push(self.row(*f));
        }
        if self.made {
            out.push(Line::from(grey(
                "  Write this password down. Four words that mean nothing are hard to guess.",
            )));
        }
        out.push(Line::default());
        out.push(Line::from(button(label, Hit::Do)));
        match self.view {
            View::Email(_) => out.push(Line::from(button("[Turn it off]", Hit::EmailOff))),
            View::Enter(b) => {
                out.push(Line::default());
                out.push(Line::from(grey(
                    "Password forgotten? On a computer that knows him, open him there. Else:",
                )));
                if self.mails(&b) {
                    out.push(Line::from(button(
                        "[A code by email...]",
                        Hit::Go(View::Forgot(b)),
                    )));
                }
                out.push(Line::from(button(
                    "[My 12 recovery words...]",
                    Hit::Go(View::ByWords(b)),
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

/// What a directory without a database says.
fn directory_without() -> &'static str {
    "This directory has no pilot database."
}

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
            View::Enter(_) => "Your pilot on this computer",
            View::Forgot(_) | View::Code(_) | View::Here(_) => "Password forgotten",
            View::ByWords(_) => "Your 12 recovery words",
            View::Change(_) => "Another password",
            View::Email(_) => "Recovery by email",
            View::Words(_) => "12 recovery words",
            View::Remove(..) => "Remove a computer",
            View::Coded(_) => "Your pilot code",
            View::Stop(..) => "Stop this request",
            View::Delete(_) => "Delete a pilot",
            View::Rename(_) => "Another name",
        }
    }
    fn tabs(&self) -> Vec<(&'static str, Hit, bool)> {
        let back = match self.view {
            View::All => None,
            View::Change(w) | View::Email(w) | View::Words(w) | View::Here(w) => Some(View::One(w)),
            View::Remove(w, _) | View::Stop(w, _) | View::Rename(w) | View::Coded(w) => {
                Some(View::One(w))
            }
            _ => Some(View::All),
        };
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
            _ => return self.form(),
        };
        let not_yet = self.not_yet().into_iter();
        not_yet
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
