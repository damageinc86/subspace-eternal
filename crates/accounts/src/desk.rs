//! The database's side: it keeps the book, knows pilots by their password
//! without knowing it, and sends recovery codes.

use crate::board::{Board, Books};
use crate::book::{good_name, Book, By, Deed, Entry, Signed, NAME_TAKEN};
use crate::lock::mark;
use crate::lock::worked;
use crate::login::{keep, Asked, Lodge};
use crate::mail::clean_address;
use crate::say::{
    prove_book, proven_computer, speaks, Computer, Mark, Say, Secret, Tell, PAGE, SPEAKS,
};
use crate::shelf::Shelf;
use crate::talk::Up;
use net::directory::plain;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{random, Id, Key};
use net::quic::one_home;
use net::veil::{self, Lock};
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

mod keep;
pub use keep::{code_of, prepare_spare, revive, which, Backup, Connect, Offer, State};

const MINUTE: u64 = 60;
const DAY: u64 = 24 * 3600;
/// Seconds without a word; zones ask more often.
const PATIENCE: u64 = 180;
/// Messages of one visitor in ten seconds.
const MOST_MESSAGES: u32 = 400;
/// So many bytes wait for somebody who doesn't take them: he goes.
const STUCK: usize = 1 << 20;
/// Passwords tried for one name from one home in 15 minutes, and in a day
/// from homes that never had it right.
const TRIES: u32 = 5;
const TRIES_A_DAY: u32 = 1000;
/// First steps of proving any password, from one home in 15 minutes.
const LOGINS: u32 = 60;
/// New pilots a day, from one home and in all.
const NEW: u32 = 3;
const NEW_IN_ALL: u32 = 500;
/// Emails a day: asked for by one home, to one pilot, and in all.
const MAILS_ASKED: u32 = 5;
const MAILS_TO_ONE: u32 = 3;
const MAILS: u32 = 300;
const CODE_LASTS: u64 = 10 * MINUTE;
/// Wrong codes: from one home, and from all (of a hundred million codes).
const CODE_TRIES: u32 = 5;
const CODE_TRIES_ALL: u32 = 1000;
/// Requests of one pilot's computers a day, and everything he signs himself.
const ASKS: u32 = 5;
const DEEDS: u32 = 200;
const SLOWLY: &str = "Too many tries. Wait a while and try again.";
const JUNK: &str = "That didn't look like this game.";

const NO_MAILS: &str = "This database sends no recovery emails: leave the address empty.";

/// What the work for a new pilot is done on: no use for another one.
pub fn effort_for(book: &Id, pilot: &Id, name: &str) -> [u8; 32] {
    net::cert::sha256(&[&book[..], pilot, name.as_bytes()].concat())
}

/// Sends a text to an address; waits until it is out.
pub type Post = Box<dyn FnMut(&str, &str, &str) -> Result<(), String> + Send>;

/// What only the database knows of a pilot.
#[derive(Clone, Default, PartialEq, Eq)]
struct Private {
    /// His email address, scrambled.
    mark: Option<[u8; 32]>,
    /// Of his password now, and of those asked for: by master key.
    secrets: Vec<(Id, Secret)>,
    computers: Vec<Computer>,
}

impl Private {
    fn bytes(&self) -> Vec<u8> {
        let w = W::new(2).u8(u8::from(self.mark.is_some()));
        let w = w.raw(&self.mark.unwrap_or_default());
        let w = w.list(&self.secrets, |w, (m, s)| {
            (w.raw(m).bytes(&s.upload).bytes(&s.locked)).u8(u8::from(s.coded))
        });
        w.list(&self.computers, |w, c| {
            w.raw(&c.key).text(&c.label).u64(c.seen)
        })
        .0
    }

    fn read(b: &[u8]) -> Option<Private> {
        let mut r = R(b);
        let kind = r.u8()?;
        if !(1..=2).contains(&kind) {
            return None;
        }
        let has = r.flag()?;
        let mark = r.take()?;
        Some(Private {
            mark: has.then_some(mark),
            secrets: r.list(|r| {
                let s = |r: &mut R| r.bytes(usize::MAX);
                Some((
                    r.take()?,
                    Secret {
                        upload: s(r)?,
                        locked: s(r)?,
                        coded: kind == 2 && r.flag()?,
                    },
                ))
            })?,
            computers: r.list(|r| {
                Some(Computer {
                    key: r.take()?,
                    label: r.text(usize::MAX)?,
                    seen: r.u64()?,
                })
            })?,
        })
    }
}

/// How often something happened lately.
#[derive(Default)]
struct Tally {
    all: HashMap<String, (u64, u64, u32)>,
    /// When what is over was thrown out last.
    swept: u64,
}

impl Tally {
    /// Once more; whether it is too often now.
    fn over(&mut self, what: String, within: u64, most: u32, now: u64) -> bool {
        if self.all.len() > 50_000 && now >= self.swept + MINUTE {
            self.swept = now;
            self.all.retain(|_, (since, w, _)| now < *since + *w);
        }
        if self.all.len() > 500_000 && !self.all.contains_key(&what) {
            // (Whatever strangers do, a pilot can still see to his own.)
            return !(what.starts_with("deed|") || what.starts_with("ask|"));
        }
        let e = self.all.entry(what).or_insert((now, within, 0));
        if now >= e.0 + within {
            *e = (now, within, 0);
        }
        e.2 = e.2.saturating_add(1);
        e.2 > most
    }

    fn forget(&mut self, what: &str) {
        self.all.remove(what);
    }
}

struct Visitor {
    number: u64,
    /// He stays on the line ([`Board`]).
    line: bool,
    /// Somebody who copies the pilots, proven.
    spare: Option<Id>,
    /// The file he is getting in pieces; is it for a backup, all of it?
    file: Option<(String, Vec<u8>, bool)>,
    link: Box<dyn Link>,
    from: IpAddr,
    /// The same, whole.
    at: SocketAddr,
    heard: u64,
    count: (u64, u32),
    /// Is proving the password of this pilot.
    asked: Option<(Id, String, Asked)>,
}

/// A code on its way to a pilot's mailbox.
struct Code {
    digits: String,
    made: u64,
    tries: u32,
}

/// Slow things, done on a thread of their own.
enum Job {
    /// Send the pilot a code if this address is his.
    Check {
        pilot: Id,
        name: String,
        mark: [u8; 32],
        address: String,
        digits: String,
    },
}

enum Did {
    /// The code is out, or why not.
    Sent(Id, String, Result<(), String>),
    NotHis,
}

fn letter(name: &str, digits: &str) -> String {
    format!(
        "Somebody, probably you, wants a new password for the pilot {name} in Subspace \
         Eternal.\n\nThe code is: {} {}\n\nType it in the game within 10 minutes. The new \
         password counts after 7 days.\n\nIf this wasn't you, do nothing. Never give this code \
         to anybody, whoever asks for it.\n",
        &digits[..4],
        &digits[4..]
    )
}

fn work(jobs: &Receiver<Job>, done: &Sender<Did>, mut post: Post) {
    for j in jobs {
        let d = match j {
            Job::Check {
                pilot,
                name,
                mark: m,
                address,
                digits,
            } => {
                if mark(&pilot, &address).is_ok_and(|x| x == m) {
                    let text = letter(&name, &digits);
                    let r = post(&address, "Your Subspace Eternal code", &text);
                    Did::Sent(pilot, digits, r)
                } else {
                    Did::NotHis
                }
            }
        };
        if done.send(d).is_err() {
            return;
        }
    }
}

/// How the database is, for its owner.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    pub pilots: usize,
    /// Of them, online now.
    pub online: usize,
    pub entries: u32,
    /// Codes sent today, and what the mail server said last if it failed.
    pub mails: u32,
    pub mail_trouble: Option<String>,
    /// It can't save anything any more, and why.
    pub trouble: Option<String>,
    /// Whether it keeps the book or waits as a backup.
    pub state: State,
    pub offers: Vec<Offer>,
    pub backups: Vec<Backup>,
    /// Which book it is, for all to see; and this computer's code.
    pub book: Id,
    pub code: String,
    /// Why a backup gets nothing.
    pub why: Option<String>,
    pub address: String,
}

pub struct Desk {
    dir: PathBuf,
    key: Key,
    lodge: Lodge,
    pub book: Book,
    shelf: Shelf,
    all: Vec<Entry>,
    /// Numbers of each pilot's entries.
    own: HashMap<Id, Vec<u32>>,
    private: HashMap<Id, Private>,
    visitors: Vec<Visitor>,
    /// Visitors so far.
    came: u64,
    board: Board,
    tally: Tally,
    /// Homes that proved this name's password.
    right: HashSet<(String, IpAddr)>,
    codes: HashMap<Id, Code>,
    jobs: Sender<Job>,
    done: Receiver<Did>,
    /// It has an account to send codes from.
    pub mails: bool,
    /// Everybody comes by way of a relay: homes can't be told apart.
    pub relay: bool,
    shown: Shown,
    mail_day: u64,
    /// Something couldn't be written: nothing more is, until a new start.
    broken: Option<String>,
    keep: keep::Keep,
    pub log: Vec<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

impl Desk {
    /// The database in `dir`, or a new one.
    pub fn open(dir: &Path, post: Post) -> Result<Desk, String> {
        let at = dir.join("passwords.key");
        // Without its own keys the book is worthless: never make new ones
        // beside it.
        let old = std::fs::metadata(dir.join("book.bin")).is_ok_and(|m| m.len() > 0);
        let gone = |f: &str| {
            format!(
                "The database's file {f} is missing or damaged. Put back your last copy of the \
                 folder {}.",
                dir.display()
            )
        };
        let key = if old {
            Key::read(&dir.join("book.key")).ok_or_else(|| gone("book.key"))?
        } else {
            Key::at(&dir.join("book.key"))?
        };
        let id = keep::which(dir).map_err(|f| gone(&f))?;
        let id = id.unwrap_or(key.id());
        let (shelf, book, all, wrong) = Shelf::open(&dir.join("book.bin"), id, Some(&key))?;
        let keeping = keep::Keep::open(dir, &book, &key);
        let ours = book.keepers.keeper() == key.id();
        let lodge = match veil::read(&at, Lock::default()) {
            Ok(b) => Lodge::from_bytes(&b).ok_or_else(|| gone("passwords.key"))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !old && ours => {
                let new = Lodge::default();
                veil::write(&at, Lock::default(), &new.bytes())?;
                new
            }
            // (It comes from the one that keeps the book.)
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && !ours => Lodge::default(),
            Err(_) => return Err(gone("passwords.key")),
        };
        let mut own: HashMap<Id, Vec<u32>> = HashMap::new();
        for e in &all {
            if !e.signed.deed.is_of_keepers() {
                own.entry(e.signed.pilot).or_default().push(e.number);
            }
        }
        let (jobs, todo) = channel();
        let (tell, done) = channel();
        std::thread::Builder::new()
            .name("mail".into())
            .spawn(move || work(&todo, &tell, post))
            .map_err(|e| e.to_string())?;
        Ok(Desk {
            dir: dir.to_owned(),
            key,
            lodge,
            shelf,
            all,
            own,
            private: HashMap::new(),
            visitors: Vec::new(),
            came: 0,
            board: Board::open(dir),
            tally: Tally::default(),
            right: HashSet::new(),
            codes: HashMap::new(),
            jobs,
            done,
            mails: false,
            relay: false,
            shown: Shown::default(),
            mail_day: 0,
            broken: None,
            keep: keeping,
            // (Its number is public; the owner sends it for `official.txt`.)
            log: std::iter::once(format!("this is the pilot database {}", hex(&book.id)))
                .chain(wrong)
                .collect(),
            book,
        })
    }

    pub fn shown(&self) -> Shown {
        Shown {
            pilots: self.book.pilots(),
            online: self.board.online(),
            entries: self.book.count(),
            state: self.state(),
            offers: self.offers(),
            backups: self.backups(),
            book: self.book.id,
            code: code_of(&self.key.id()),
            why: self.why(),
            address: self.book.keepers.address.clone(),
            ..self.shown.clone()
        }
    }

    fn file(&self, id: &Id) -> PathBuf {
        self.dir.join("pilots").join(hex(id))
    }

    fn private(&mut self, id: &Id) -> Result<&mut Private, String> {
        if !self.private.contains_key(id) {
            // (Only the lately used ones stay in memory.)
            if self.private.len() > 2000 {
                self.private.clear();
            }
            let p = match veil::read(&self.file(id), Lock::default()) {
                Ok(b) => Private::read(&b),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(Private::default()),
                Err(_) => None,
            };
            let Some(p) = p else {
                // (Taken for empty, it would be written over.)
                self.log
                    .push(format!("ERROR the file pilots/{} can't be read", hex(id)));
                return Err("The database can't read your pilot's file just now.".into());
            };
            self.private.insert(*id, p);
        }
        Ok(self.private.get_mut(id).expect("just put in"))
    }

    fn save(&mut self, id: &Id) -> Result<(), String> {
        let b = self.private(id)?.bytes();
        veil::write(&self.file(id), Lock::default(), &b).inspect_err(|_| {
            self.private.remove(id);
        })?;
        self.keep.changes.note(format!("pilots/{}", hex(id)));
        Ok(())
    }

    /// Somebody whose first message was for us.
    pub fn meet(&mut self, link: Box<dyn Link>, from: SocketAddr, first: &[u8], now: u64) {
        if self.is_checking() {
            self.keep.early.push((link, from, first.to_vec()));
            return;
        }
        self.came += 1;
        let mut v = Visitor {
            number: self.came,
            line: false,
            spare: None,
            file: None,
            link,
            from: one_home(from.ip()),
            at: from,
            heard: now,
            count: (now, 0),
            asked: None,
        };
        if self.hear(&mut v, first, now) {
            self.visitors.push(v);
        } else if v.line {
            self.board.gone(v.number, now);
        }
    }

    /// `now`: seconds since 1970.
    pub fn tick(&mut self, now: u64) {
        self.see_to_keeping(now);
        if self.is_checking() {
            // (Whoever comes waits: we may not be the one.)
            return;
        }
        while let Ok(d) = self.done.try_recv() {
            self.did(d, now);
        }
        for mut v in std::mem::take(&mut self.visitors) {
            if self.serve(&mut v, now) {
                self.visitors.push(v);
            } else if v.line {
                self.board.gone(v.number, now);
            }
        }
        self.board.tick(now);
        let out = self.board.take();
        if !out.is_empty() {
            let at: HashMap<u64, usize> = (self.visitors.iter().enumerate())
                .map(|(i, v)| (v.number, i))
                .collect();
            for (l, d) in out {
                if let Some(i) = at.get(&l) {
                    let m = Tell::Line(d.encode()).encode();
                    self.visitors[*i].link.send(true, m);
                }
            }
        }
        self.log.append(&mut self.board.log);
        for f in self.board.written.drain(..) {
            self.keep.changes.note(f);
        }
    }

    pub fn shut_down(&mut self, why: &str) {
        for v in &mut self.visitors {
            v.link.close(why);
        }
        self.visitors.clear();
        self.board.save_all();
    }

    fn did(&mut self, d: Did, now: u64) {
        match d {
            Did::Sent(pilot, digits, Ok(())) => {
                self.shown.mail_trouble = None;
                self.shown.mails += 1;
                self.log.push("a recovery code was sent by email".into());
                let c = Code {
                    digits,
                    made: now,
                    tries: 0,
                };
                self.codes.insert(pilot, c);
            }
            Did::Sent(_, _, Err(e)) => {
                self.log.push("ERROR a recovery code wasn't sent".into());
                self.shown.mail_trouble = Some(e);
            }
            Did::NotHis => self
                .log
                .push("a recovery code was asked for with another address".into()),
        }
    }

    fn serve(&mut self, v: &mut Visitor, now: u64) -> bool {
        for _ in 0..8 {
            if v.link.queued() > STUCK {
                v.link.close("");
                return false;
            }
            match v.link.poll() {
                None if now < v.heard + PATIENCE => return true,
                None => {
                    v.link.close("");
                    return false;
                }
                Some(LinkEvent::Closed(_)) => return false,
                Some(LinkEvent::Message(m)) => {
                    v.heard = now;
                    if !self.hear(v, &m, now) {
                        return false;
                    }
                }
            }
        }
        true
    }

    /// `false`: he goes.
    fn hear(&mut self, v: &mut Visitor, m: &[u8], now: u64) -> bool {
        if now >= v.count.0 + 10 {
            v.count = (now, 0);
        }
        v.count.1 += 1;
        // (Somebody who copies the pilots asks for each file.)
        let most = match &v.spare {
            Some(k) if self.book.keepers.is_spare(k) => MOST_MESSAGES * 20,
            Some(_) => MOST_MESSAGES * 3,
            None => MOST_MESSAGES,
        };
        if v.count.1 > most {
            v.link.close("Too many messages.");
            return false;
        }
        if speaks(m).is_some_and(|n| n != SPEAKS) {
            v.link.close(
                "This directory has another version than you: one of you needs a newer build of \
                 Subspace Eternal.",
            );
            return false;
        }
        let Some(say) = Say::decode(m) else {
            v.link.close(JUNK);
            return false;
        };
        if let Say::Line(b) = &say {
            let connection = v.link.connection().unwrap_or_default();
            if !self.may_write() {
                return self.waits_with_us(v, b, &connection, now);
            }
            let (up, relay, home) = (Up::decode(b), self.relay, v.from);
            let (all, own) = (&self.all, &self.own);
            let own = |id: &Id| {
                let n = own.get(id).into_iter().flatten();
                n.filter_map(|n| all.get(*n as usize).cloned()).collect()
            };
            let books = Books {
                id: self.book.id,
                book: &self.book,
                own: &own,
            };
            if let Some(Up::Zone { .. }) = &up {
                // (Anybody can make up zones.)
                if !relay && (self.tally).over(format!("zone|{home}"), 600, 60, now) {
                    v.link.close("Too many zones from there. Try again later.");
                    return false;
                }
            }
            let done = up.ok_or_else(|| JUNK.to_owned());
            let done = done.and_then(|up| self.board.hear(v.number, up, &connection, &books, now));
            v.line |= done.is_ok();
            if let Err(why) = done {
                v.link.close(&why);
                return false;
            }
            return true;
        }
        let answer = self.answer(v, say, now).unwrap_or_else(Tell::No);
        v.link.send(true, answer.encode());
        true
    }

    /// Too often from one home? (Behind a relay all are one: then only the
    /// other limits hold.)
    fn home_over(&mut self, what: &str, from: IpAddr, within: u64, most: u32, now: u64) -> bool {
        !self.relay && (self.tally).over(format!("{what}|{from}"), within, most, now)
    }

    fn answer(&mut self, v: &mut Visitor, say: Say, now: u64) -> Result<Tell, String> {
        if matches!(say, Say::Which) {
            self.keep.visited(now);
        }
        let reads = matches!(
            say,
            Say::Which | Say::Look | Say::Entries(_) | Say::Own(..) | Say::Changed { .. }
        ) || matches!(
            say,
            Say::File { .. } | Say::GoOn { .. } | Say::Follow(_) | Say::Again { .. }
        );
        if !reads && !self.may_write() {
            return Err(crate::pilot::WAITS.into());
        }
        match say {
            Say::Which | Say::Look => Ok(Tell::Book {
                id: self.book.id,
                key: self.key.id(),
                proof: prove_book(&self.key, &v.link.connection().unwrap_or_default()),
                mail: self.mails,
                spare: self.is_spare(),
                keepers: self.book.keepers.entries().to_vec(),
                count: self.book.count(),
                head: self.book.head(),
            }),
            s @ (Say::Offer { .. }
            | Say::Changed { .. }
            | Say::File { .. }
            | Say::GoOn { .. }
            | Say::Follow(_)
            | Say::Again { .. }) => self.answer_spare(v, s, now),
            Say::Entries(from) => {
                let mut size = 0;
                let rest = self.all.get(from as usize..).unwrap_or_default();
                let all: Vec<Entry> = rest
                    .iter()
                    .take_while(|e| {
                        size += e.write(W(Vec::new())).0.len();
                        size <= PAGE
                    })
                    .cloned()
                    .collect();
                Ok(Tell::Entries {
                    more: all.len() < rest.len(),
                    all,
                })
            }
            Say::Own(id, from) => Ok(self.own(&id, from as usize)),
            Say::Free(name) => {
                good_name(&name)?;
                match self.book.named(&name) {
                    Some(_) => Err(NAME_TAKEN.into()),
                    None => Ok(Tell::Free),
                }
            }
            Say::Who(name) => (self.book.named(&name).map(Tell::Is))
                .ok_or_else(|| "There is no pilot of that name in this database.".into()),
            Say::Set { name, request } => {
                (self.lodge.set(&name, &request).map(Tell::Set)).ok_or_else(|| JUNK.into())
            }
            Say::Register {
                signed,
                secret,
                work,
                mark,
                label,
            } => self.register(v.from, signed, secret, work, mark, &label, now),
            Say::Login { name, request } => {
                let low = name.to_ascii_lowercase();
                // (Before anything is kept by a name he made up.)
                if self.home_over("login", v.from, 15 * MINUTE, LOGINS, now) {
                    return Err(SLOWLY.into());
                }
                // (Of names nobody has, nothing is kept.)
                if self.book.named(&name).is_some() {
                    let known = self.right.contains(&(low.clone(), v.from));
                    // (Behind a relay all are one home.)
                    let most = if self.relay { 10 * TRIES } else { TRIES };
                    if (self.tally).over(format!("try|{low}|{}", v.from), 15 * MINUTE, most, now)
                        || !known && (self.tally).over(format!("try|{low}"), DAY, TRIES_A_DAY, now)
                    {
                        return Err(SLOWLY.into());
                    }
                }
                let id = self.book.named(&name);
                let p = id.and_then(|id| self.book.pilot(&id, now));
                let kept = match &p {
                    Some(p) => {
                        let all = &self.private(&p.id)?.secrets;
                        let s = all.iter().find(|s| s.0 == p.state.master);
                        s.map(|s| s.1.upload.clone())
                    }
                    None => None,
                };
                let (asked, answer) = (self.lodge)
                    .ask(&name, kept.as_deref(), &request)
                    .ok_or(JUNK)?;
                v.asked = Some((id.unwrap_or_default(), low, asked));
                Ok(Tell::Login(answer))
            }
            Say::LoginEnd(last) => {
                let (id, low, asked) = v.asked.take().ok_or(JUNK)?;
                let p = self.book.pilot(&id, now);
                let (true, Some(p)) = (asked.is_right(&last), p) else {
                    return Err("Name and password don't fit.".into());
                };
                self.tally.forget(&format!("try|{low}|{}", v.from));
                if self.right.len() > 100_000 {
                    self.right.clear();
                }
                self.right.insert((low, v.from));
                let all = &self.private(&id)?.secrets;
                let s = all.iter().find(|s| s.0 == p.state.master).ok_or(JUNK)?;
                Ok(Tell::In {
                    pilot: id,
                    locked: s.1.locked.clone(),
                    last: p.last,
                })
            }
            Say::Do {
                signed,
                secret,
                mark,
                label,
            } => self.act(signed, secret, mark, &label, now),
            Say::Mail { name, email } => self.mail(v.from, &name, &email, now),
            Say::Code {
                code,
                signed,
                secret,
                label,
            } => {
                let wrong = "That code isn't right, or it is too old.";
                let id = signed.pilot;
                if !matches!(signed.deed, Deed::Ask { by: By::Email, .. }) {
                    return Err(JUNK.into());
                }
                // (Junk doesn't use up a code.)
                self.book.check(&signed, now)?;
                let over = self.home_over("code", v.from, CODE_LASTS, CODE_TRIES, now);
                if over {
                    return Err(SLOWLY.into());
                }
                let c = self.codes.get_mut(&id).ok_or(wrong)?;
                c.tries += 1;
                let typed: String = code.chars().filter(char::is_ascii_digit).collect();
                if c.tries > CODE_TRIES_ALL || now >= c.made + CODE_LASTS {
                    self.codes.remove(&id);
                    return Err(wrong.into());
                }
                if c.digits != typed {
                    return Err(wrong.into());
                }
                let done = self.write(signed, Some(secret), &label, now)?;
                self.codes.remove(&id);
                self.tally.forget(&format!("code|{}", v.from));
                Ok(Tell::Done(done))
            }
            // (Seen to before.)
            Say::Line(_) => Err(JUNK.into()),
            Say::Computers { device, proof } => {
                let c = v.link.connection().unwrap_or_default();
                let id = self.book.owner_of(&device).unwrap_or_default();
                let p = self.book.pilot(&id, now);
                let p = p.filter(|p| p.state.devices.contains(&device));
                let p = p.filter(|_| proven_computer(&device, &c, &proof));
                let p = p.ok_or("This computer isn't on that pilot's list.")?;
                let mine = self.private(&id)?;
                let mut old = false;
                if let Some(c) = mine.computers.iter_mut().find(|c| c.key == device) {
                    old = now >= c.seen + 3600;
                    if old {
                        c.seen = now;
                    }
                }
                let all = (p.state.devices.iter())
                    .map(|d| {
                        let known = mine.computers.iter().find(|c| c.key == *d);
                        known.cloned().unwrap_or(Computer {
                            key: *d,
                            ..Default::default()
                        })
                    })
                    .collect();
                if old {
                    let _ = self.save(&id);
                }
                Ok(Tell::Computers(all))
            }
        }
    }

    fn own(&self, id: &Id, from: usize) -> Tell {
        let mut size = 0;
        let rest = self.own.get(id).and_then(|v| v.get(from..));
        let rest = rest.unwrap_or_default();
        let all: Vec<Entry> = (rest.iter())
            .map(|n| self.all[*n as usize].clone())
            .take_while(|e| {
                size += e.write(W(Vec::new())).0.len();
                size <= PAGE
            })
            .collect();
        Tell::Own {
            more: all.len() < rest.len(),
            all,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn register(
        &mut self,
        from: IpAddr,
        signed: Signed,
        secret: Secret,
        work: u64,
        mark: Option<Mark>,
        label: &str,
        now: u64,
    ) -> Result<Tell, String> {
        let Deed::Register {
            name,
            master,
            recovery,
        } = &signed.deed
        else {
            return Err(JUNK.into());
        };
        if !worked(&effort_for(&self.book.id, &signed.pilot, name), work)
            || mark.is_some() != *recovery
        {
            return Err(JUNK.into());
        }
        if *recovery && !self.mails {
            return Err(NO_MAILS.into());
        }
        if self.book.named(name).is_some() {
            return Err(NAME_TAKEN.into());
        }
        let _ = master;
        let line = format!("new pilot \"{}\"", plain(name, 40));
        // (Only what is right counts for the limits.)
        self.book.check(&signed, now)?;
        if self.home_over("new", from, DAY, NEW, now)
            || self.tally.over("new".into(), DAY, NEW_IN_ALL, now)
        {
            return Err("Too many new pilots today. Try again tomorrow.".into());
        }
        let done = self.write_marked(signed, Some(secret), mark, label, now)?;
        self.log.push(line);
        Ok(Tell::Done(done))
    }

    fn act(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        mark: Option<Mark>,
        label: &str,
        now: u64,
    ) -> Result<Tell, String> {
        let id = signed.pilot;
        let (needs, most, what) = match &signed.deed {
            Deed::Register { .. } | Deed::Ask { by: By::Email, .. } => return Err(JUNK.into()),
            Deed::Ask { .. } => (true, ASKS, "ask"),
            Deed::Renew { .. } | Deed::ByWords { .. } => (true, DEEDS, "deed"),
            Deed::Recovery(true) if !self.mails => return Err(NO_MAILS.into()),
            _ => (false, DEEDS, "deed"),
        };
        let marks = signed.deed == Deed::Recovery(true);
        if needs != secret.is_some() || marks != mark.is_some() {
            return Err(JUNK.into());
        }
        // (Looked at first: only what is really his counts for the limit.)
        self.book.check(&signed, now)?;
        if (self.tally).over(format!("{what}|{}", hex(&id)), DAY, most, now) {
            return Err("Too many changes to this pilot today. Try again tomorrow.".into());
        }
        let done = self.write_marked(signed, secret, mark, label, now)?;
        Ok(Tell::Done(done))
    }

    fn write(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        label: &str,
        now: u64,
    ) -> Result<Entry, String> {
        self.write_marked(signed, secret, None, label, now)
    }

    /// Into the book, on the disk, and what belongs to it.
    fn write_marked(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        mark: Option<Mark>,
        label: &str,
        now: u64,
    ) -> Result<Entry, String> {
        self.enter(signed, secret, mark, label, true, now)
    }

    /// `tidy`: what he can't use any more goes.
    #[allow(clippy::too_many_arguments)]
    fn enter(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        mark: Option<Mark>,
        label: &str,
        tidy: bool,
        now: u64,
    ) -> Result<Entry, String> {
        if self.broken.is_some() {
            return Err("The pilot database can't save anything just now.".into());
        }
        let off = signed.deed == Deed::Recovery(false);
        let id = signed.pilot;
        let (master, device) = match &signed.deed {
            Deed::Register { master, .. } => (Some(*master), Some(id)),
            Deed::Device(d) => (None, Some(*d)),
            Deed::Renew { master, .. } => (Some(*master), None),
            Deed::Ask { master, device, .. } | Deed::ByWords { master, device } => {
                (Some(*master), Some(*device))
            }
            _ => (None, None),
        };
        let secret = match secret {
            Some(s) => Some(Secret {
                upload: keep(&s.upload).ok_or(JUNK)?,
                locked: s.locked,
                coded: s.coded,
            }),
            None => None,
        };
        // His password first: an entry without it would lock him out.
        self.book.check(&signed, now)?;
        let old = self.private(&id)?.clone();
        let p = self.private(&id)?;
        if off || mark.is_some() {
            p.mark = mark;
        }
        if let (Some(m), Some(s)) = (master, secret) {
            p.secrets.retain(|s| s.0 != m);
            p.secrets.push((m, s));
        }
        if let Some(d) = device {
            let label = plain(label, crate::say::MAX_LABEL);
            match p.computers.iter_mut().find(|c| c.key == d) {
                Some(c) => c.seen = now,
                None => p.computers.push(Computer {
                    key: d,
                    label,
                    seen: now,
                }),
            }
        }
        self.save(&id)?;
        let book = self.book.write(&self.key, signed, now);
        let e = match book {
            Ok(e) => e,
            Err(why) => {
                *self.private(&id)? = old;
                self.save(&id)?;
                return Err(why);
            }
        };
        if let Err(why) = self.shelf.add(std::slice::from_ref(&e)) {
            // The book in memory is ahead of the file: nothing more may be
            // written, or the file would have a hole.
            self.log.push(format!("ERROR {why}"));
            self.shown.trouble = Some(why.clone());
            self.broken = Some(why);
            return Err("The pilot database can't save anything just now.".into());
        }
        self.own.entry(id).or_default().push(e.number);
        self.all.push(e.clone());
        // What no password or computer of his needs any more goes.
        if let Some(now) = self.book.pilot(&id, now).filter(|_| tidy) {
            let mut masters = vec![now.state.master];
            let mut devices = now.state.devices.clone();
            for o in &now.open {
                if let Deed::Ask { master, device, .. } = o.deed {
                    masters.push(master);
                    devices.push(device);
                }
            }
            let p = self.private(&id)?;
            p.secrets.retain(|s| masters.contains(&s.0));
            p.computers.retain(|c| devices.contains(&c.key));
            self.save(&id)?;
        }
        Ok(e)
    }

    fn mail(&mut self, from: IpAddr, name: &str, email: &str, now: u64) -> Result<Tell, String> {
        if !self.mails {
            return Err("This database sends no recovery emails.".into());
        }
        if now / DAY != self.mail_day {
            (self.mail_day, self.shown.mails) = (now / DAY, 0);
        }
        if self.home_over("mail", from, DAY, MAILS_ASKED, now) || self.shown.mails >= MAILS {
            return Err("Too many emails were asked for today. Try again tomorrow.".into());
        }
        let address = clean_address(email).ok_or("That isn't an email address.")?;
        let id = self.book.named(name);
        let p = id.and_then(|id| self.book.pilot(&id, now));
        let Some(p) = p.filter(|p| p.state.recovery) else {
            // The answer is the same, whether there is one or not.
            return Ok(Tell::Sent);
        };
        let Some(mark) = self.private(&p.id)?.mark else {
            return Ok(Tell::Sent);
        };
        if (self.tally).over(
            format!("to|{}|{address}", hex(&p.id)),
            DAY,
            MAILS_TO_ONE,
            now,
        ) {
            return Ok(Tell::Sent);
        }
        if self.tally.over("looks".into(), DAY, 10 * MAILS, now) {
            return Err("Too many emails were asked for today. Try again tomorrow.".into());
        }
        let r = random()?;
        let n = u64::from_le_bytes(r[..8].try_into().expect("8 bytes")) % 100_000_000;
        let _ = self.jobs.send(Job::Check {
            pilot: p.id,
            name: p.name,
            mark,
            address,
            digits: format!("{n:08}"),
        });
        Ok(Tell::Sent)
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod lines;
#[cfg(test)]
mod moves;
