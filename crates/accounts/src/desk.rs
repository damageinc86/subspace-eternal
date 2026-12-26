//! The database's side: it keeps the book, knows pilots by their password
//! without knowing it, and sends recovery codes.

use crate::book::{good_name, Book, By, Deed, Entry, Signed, NAME_TAKEN};
use crate::lock::worked;
use crate::login::{keep, Asked, Lodge};
use crate::mail::clean_address;
use crate::say::{prove_book, proven_computer, speaks, Computer, Say, Secret, Tell, PAGE, SPEAKS};
use crate::shelf::Shelf;
use net::directory::plain;
use net::files::write_whole;
use net::link::{Link, LinkEvent};
use net::msg::{R, W};
use net::player::{random, Id, Key};
use net::quic::one_home;
use std::collections::{HashMap, HashSet};
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};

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
const TRIES_A_DAY: u32 = 50;
/// New pilots a day, from one home and in all.
const NEW: u32 = 3;
const NEW_IN_ALL: u32 = 500;
/// Emails a day: asked for by one home, to one pilot, and in all.
const MAILS_ASKED: u32 = 5;
const MAILS_TO_ONE: u32 = 3;
const MAILS: u32 = 300;
const CODE_LASTS: u64 = 10 * MINUTE;
const CODE_TRIES: u32 = 5;
/// Requests of one pilot's computers a day, and everything he signs himself.
const ASKS: u32 = 5;
const DEEDS: u32 = 200;
const SLOWLY: &str = "Too many tries. Wait a while and try again.";
const JUNK: &str = "That didn't look like this game.";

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
        let w = W::new(1).u8(u8::from(self.mark.is_some()));
        let w = w.raw(&self.mark.unwrap_or_default());
        let w = w.list(&self.secrets, |w, (m, s)| {
            w.raw(m).bytes(&s.upload).bytes(&s.locked)
        });
        w.list(&self.computers, |w, c| {
            w.raw(&c.key).text(&c.label).u64(c.seen)
        })
        .0
    }

    fn read(b: &[u8]) -> Option<Private> {
        let mut r = R(b);
        if r.u8()? != 1 {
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
struct Tally(HashMap<String, (u64, u64, u32)>);

impl Tally {
    /// Once more; whether it is too often now.
    fn over(&mut self, what: String, within: u64, most: u32, now: u64) -> bool {
        if self.0.len() > 50_000 {
            self.0.retain(|_, (since, w, _)| now < *since + *w);
        }
        let e = self.0.entry(what).or_insert((now, within, 0));
        if now >= e.0 + within {
            *e = (now, within, 0);
        }
        e.2 = e.2.saturating_add(1);
        e.2 > most
    }

    fn forget(&mut self, what: &str) {
        self.0.remove(what);
    }
}

struct Visitor {
    link: Box<dyn Link>,
    from: IpAddr,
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
    /// Scramble this address: the pilot's from now on.
    Mark(Id, String),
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
    Marked(Id, [u8; 32]),
    /// The code is out, or why not.
    Sent(Id, String, Result<(), String>),
    NotHis,
}

fn mark(pilot: &Id, address: &str) -> [u8; 32] {
    // The pilot's id is the salt; the same slowness as for a password.
    match crate::lock::stretch(pilot, "email", address) {
        Ok(s) => *s.login,
        // (Matches nothing.)
        Err(_) => random().unwrap_or_default(),
    }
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
            Job::Mark(pilot, address) => Did::Marked(pilot, mark(&pilot, &address)),
            Job::Check {
                pilot,
                name,
                mark: m,
                address,
                digits,
            } => {
                if mark(&pilot, &address) == m {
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
    pub entries: u32,
    /// Codes sent today, and what the mail server said last if it failed.
    pub mails: u32,
    pub mail_trouble: Option<String>,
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
    pub log: Vec<String>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

impl Desk {
    /// The database in `dir`, or a new one.
    pub fn open(dir: &Path, post: Post) -> Result<Desk, String> {
        let key = Key::at(&dir.join("book.key"))?;
        let at = dir.join("passwords.key");
        let lodge = match std::fs::read(&at) {
            Ok(b) => Lodge::from_bytes(&b)
                .ok_or("The database's file passwords.key can't be read: put back your copy.")?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let new = Lodge::default();
                write_whole(&at, &new.bytes())?;
                new
            }
            Err(e) => return Err(format!("{} can't be read ({e})", at.display())),
        };
        let (shelf, book, all, wrong) = Shelf::open(&dir.join("book.bin"), key.id())?;
        let mut own: HashMap<Id, Vec<u32>> = HashMap::new();
        for e in &all {
            own.entry(e.signed.pilot).or_default().push(e.number);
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
            tally: Tally::default(),
            right: HashSet::new(),
            codes: HashMap::new(),
            jobs,
            done,
            mails: false,
            relay: false,
            shown: Shown::default(),
            mail_day: 0,
            log: wrong.into_iter().collect(),
            book,
        })
    }

    pub fn shown(&self) -> Shown {
        Shown {
            pilots: self.book.pilots(),
            entries: self.book.count(),
            ..self.shown.clone()
        }
    }

    fn file(&self, id: &Id) -> PathBuf {
        self.dir.join("pilots").join(hex(id))
    }

    fn private(&mut self, id: &Id) -> &mut Private {
        if !self.private.contains_key(id) {
            // (Only the lately used ones stay in memory.)
            if self.private.len() > 2000 {
                self.private.clear();
            }
            let p = std::fs::read(self.file(id)).ok();
            let p = p.and_then(|b| Private::read(&b)).unwrap_or_default();
            self.private.insert(*id, p);
        }
        self.private.get_mut(id).expect("just put in")
    }

    fn save(&mut self, id: &Id) -> Result<(), String> {
        let b = self.private(id).bytes();
        write_whole(&self.file(id), &b).inspect_err(|_| {
            self.private.remove(id);
        })
    }

    /// Somebody whose first message was for us.
    pub fn meet(&mut self, link: Box<dyn Link>, from: SocketAddr, first: &[u8], now: u64) {
        let mut v = Visitor {
            link,
            from: one_home(from.ip()),
            heard: now,
            count: (now, 0),
            asked: None,
        };
        if self.hear(&mut v, first, now) {
            self.visitors.push(v);
        }
    }

    /// `now`: seconds since 1970.
    pub fn tick(&mut self, now: u64) {
        while let Ok(d) = self.done.try_recv() {
            self.did(d, now);
        }
        for mut v in std::mem::take(&mut self.visitors) {
            if self.serve(&mut v, now) {
                self.visitors.push(v);
            }
        }
    }

    pub fn shut_down(&mut self, why: &str) {
        for v in &mut self.visitors {
            v.link.close(why);
        }
        self.visitors.clear();
    }

    fn did(&mut self, d: Did, now: u64) {
        match d {
            Did::Marked(pilot, m) => {
                self.private(&pilot).mark = Some(m);
                if let Err(e) = self.save(&pilot) {
                    self.log.push(format!("ERROR {e}"));
                }
            }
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
        if v.count.1 > MOST_MESSAGES {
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
        match say {
            Say::Which => Ok(Tell::Book {
                id: self.key.id(),
                proof: prove_book(&self.key, &v.link.connection().unwrap_or_default()),
                mail: self.mails,
            }),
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
            Say::Own(id) => Ok(Tell::Own(self.own(&id))),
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
                email,
                label,
            } => self.register(v.from, signed, secret, work, &email, &label, now),
            Say::Login { name, request } => {
                let low = name.to_ascii_lowercase();
                let known = self.right.contains(&(low.clone(), v.from));
                if (self.tally).over(format!("try|{low}|{}", v.from), 15 * MINUTE, TRIES, now)
                    || !known && (self.tally).over(format!("try|{low}"), DAY, TRIES_A_DAY, now)
                {
                    return Err(SLOWLY.into());
                }
                let id = self.book.named(&name);
                let p = id.and_then(|id| self.book.pilot(&id, now));
                let kept = p.as_ref().and_then(|p| {
                    let all = &self.private(&p.id).secrets;
                    let s = all.iter().find(|s| s.0 == p.state.master)?;
                    Some(s.1.upload.clone())
                });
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
                let all = &self.private(&id).secrets;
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
                email,
                label,
            } => self.act(signed, secret, &email, &label, now),
            Say::Mail { name, email } => self.mail(v.from, &name, &email, now),
            Say::Code {
                code,
                signed,
                secret,
                label,
            } => {
                let right = matches!(signed.deed, Deed::Ask { by: By::Email, .. });
                let id = signed.pilot;
                let c = self.codes.get_mut(&id).filter(|_| right);
                let wrong = "That code isn't right, or it is too old.";
                let c = c.ok_or(wrong)?;
                c.tries += 1;
                let typed: String = code.chars().filter(char::is_ascii_digit).collect();
                if c.tries > CODE_TRIES || now >= c.made + CODE_LASTS {
                    self.codes.remove(&id);
                    return Err(wrong.into());
                }
                if c.digits != typed {
                    return Err(wrong.into());
                }
                let done = self.write(signed, Some(secret), &label, now)?;
                self.codes.remove(&id);
                Ok(Tell::Done(done))
            }
            Say::Computers { device, proof } => {
                let c = v.link.connection().unwrap_or_default();
                let id = self.book.owner_of(&device).unwrap_or_default();
                let p = self.book.pilot(&id, now);
                let p = p.filter(|p| p.state.devices.contains(&device));
                let p = p.filter(|_| proven_computer(&device, &c, &proof));
                let p = p.ok_or("This computer isn't on that pilot's list.")?;
                let mine = self.private(&id);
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

    fn own(&self, id: &Id) -> Vec<Entry> {
        let mut size = 0;
        let all = self.own.get(id).map_or(&[][..], |v| v);
        // (The newest matter most if they are too many for one message.)
        let mut out: Vec<Entry> = (all.iter().rev())
            .map(|n| self.all[*n as usize].clone())
            .take_while(|e| {
                size += e.write(W(Vec::new())).0.len();
                size <= PAGE
            })
            .collect();
        out.reverse();
        out
    }

    #[allow(clippy::too_many_arguments)]
    fn register(
        &mut self,
        from: IpAddr,
        signed: Signed,
        secret: Secret,
        work: u64,
        email: &str,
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
        if !worked(master, work) {
            return Err(JUNK.into());
        }
        let address = clean_address(email);
        if *recovery && (address.is_none() || !self.mails) {
            return Err("That isn't an email address this database can use.".into());
        }
        if self.book.named(name).is_some() {
            return Err(NAME_TAKEN.into());
        }
        let (id, recovery, line) = (
            signed.pilot,
            *recovery,
            format!("new pilot \"{}\"", plain(name, 40)),
        );
        if self.home_over("new", from, DAY, NEW, now)
            || self.tally.over("new".into(), DAY, NEW_IN_ALL, now)
        {
            return Err("Too many new pilots today. Try again tomorrow.".into());
        }
        let done = self.write(signed, Some(secret), label, now)?;
        self.log.push(line);
        if let Some(a) = address.filter(|_| recovery) {
            let _ = self.jobs.send(Job::Mark(id, a));
        }
        Ok(Tell::Done(done))
    }

    fn act(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        email: &str,
        label: &str,
        now: u64,
    ) -> Result<Tell, String> {
        let id = signed.pilot;
        let address = clean_address(email);
        let (needs, most, what) = match &signed.deed {
            Deed::Register { .. } | Deed::Ask { by: By::Email, .. } => return Err(JUNK.into()),
            Deed::Ask { .. } => (true, ASKS, "ask"),
            Deed::Renew { .. } | Deed::ByWords { .. } => (true, DEEDS, "deed"),
            Deed::Recovery(true) if address.is_none() || !self.mails => {
                return Err("That isn't an email address this database can use.".into());
            }
            _ => (false, DEEDS, "deed"),
        };
        if needs != secret.is_some() {
            return Err(JUNK.into());
        }
        let on = match signed.deed {
            Deed::Recovery(on) => Some(on),
            _ => None,
        };
        // (Looked at first: only what is really his counts for the limit.)
        self.book.check(&signed, now)?;
        if (self.tally).over(format!("{what}|{}", hex(&id)), DAY, most, now) {
            return Err("Too many changes to this pilot today. Try again tomorrow.".into());
        }
        let done = self.write(signed, secret, label, now)?;
        match (on, address) {
            (Some(true), Some(a)) => {
                let _ = self.jobs.send(Job::Mark(id, a));
            }
            (Some(false), _) => {
                self.private(&id).mark = None;
                self.save(&id)?;
            }
            _ => {}
        }
        Ok(Tell::Done(done))
    }

    /// Into the book, on the disk, and what belongs to it.
    fn write(
        &mut self,
        signed: Signed,
        secret: Option<Secret>,
        label: &str,
        now: u64,
    ) -> Result<Entry, String> {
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
            }),
            None => None,
        };
        // His password first: an entry without it would lock him out.
        self.book.check(&signed, now)?;
        let old = self.private(&id).clone();
        let p = self.private(&id);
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
                *self.private(&id) = old;
                self.save(&id)?;
                return Err(why);
            }
        };
        if let Err(why) = self.shelf.add(std::slice::from_ref(&e)) {
            // The book in memory is ahead of the file: nothing more may be
            // written, or the file would have a hole.
            self.log.push(format!("ERROR {why}"));
            panic!("the book of pilots can't be written");
        }
        self.own.entry(id).or_default().push(e.number);
        self.all.push(e.clone());
        // What no password or computer of his needs any more goes.
        if let Some(now) = self.book.pilot(&id, now) {
            let mut masters = vec![now.state.master];
            let mut devices = now.state.devices.clone();
            for o in &now.open {
                if let Deed::Ask { master, device, .. } = o.deed {
                    masters.push(master);
                    devices.push(device);
                }
            }
            let p = self.private(&id);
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
        if self.home_over("mail", from, DAY, MAILS_ASKED, now)
            || self.tally.over("looks".into(), DAY, 10 * MAILS, now)
            || self.shown.mails >= MAILS
        {
            return Err("Too many emails were asked for today. Try again tomorrow.".into());
        }
        let address = clean_address(email).ok_or("That isn't an email address.")?;
        let id = self.book.named(name);
        let p = id.and_then(|id| self.book.pilot(&id, now));
        let Some(p) = p.filter(|p| p.state.recovery) else {
            // The answer is the same, whether there is one or not.
            return Ok(Tell::Sent);
        };
        let Some(mark) = self.private(&p.id).mark else {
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
