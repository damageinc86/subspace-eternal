//! A pilot's private chats on this computer: one file for each, kept until
//! he deletes the chat.

use accounts::talk::{plain, Fate, Letter, LetterId};
use net::files::write_private;
use net::msg::{R, W};
use net::player::Id;
use std::collections::HashSet;
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::thread::JoinHandle;

const END: &str = "chat";
/// Lines of a chat that are kept in memory and shown.
const SHOWN: usize = 2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// The database hasn't taken it yet.
    Here,
    Waits,
    Arrived,
    /// It never will.
    No,
}

#[derive(Clone, PartialEq, Eq)]
pub struct Said {
    pub id: LetterId,
    pub mine: bool,
    /// By the writer's clock.
    pub time: u64,
    /// Later than the line before it, whatever clocks say: what was read
    /// is told by this.
    pub order: u64,
    pub text: String,
    pub state: State,
}

/// (Never in a log.)
impl std::fmt::Debug for Said {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Said({:?})", self.state)
    }
}

pub struct Chat {
    pub with: Id,
    pub name: String,
    pub said: Vec<Said>,
    /// Read up to this [`Said::order`].
    pub read: u64,
    /// Ids of lines no longer shown.
    old: HashSet<LetterId>,
}

impl Chat {
    pub fn new_lines(&self) -> usize {
        let new = self.said.iter().filter(|s| !s.mine && s.order > self.read);
        new.count()
    }

    pub fn last(&self) -> u64 {
        self.said.last().map_or(0, |s| s.order)
    }

    fn has(&self, id: &LetterId) -> bool {
        self.old.contains(id) || self.said.iter().any(|s| s.id == *id)
    }

    fn take(&mut self, r: &mut R) -> Option<()> {
        match r.u8()? {
            1 => self.name = r.text(64)?,
            2 => {
                let (id, mine, time) = (r.take()?, r.flag()?, r.u64()?);
                let text = plain(&r.text(400)?);
                if !self.has(&id) {
                    self.said.push(Said {
                        id,
                        mine,
                        time,
                        order: time.max(self.last() + 1),
                        text,
                        state: State::Here,
                    });
                }
            }
            3 => self.read = self.read.max(r.u64()?),
            4 => {
                let (id, state) = (r.take()?, r.u8()?);
                let state = match state {
                    1 => State::Waits,
                    2 => State::Arrived,
                    _ => State::No,
                };
                if let Some(s) = self.said.iter_mut().find(|s| s.id == id) {
                    s.state = state;
                }
            }
            _ => return None,
        }
        r.0.is_empty().then_some(())
    }

    fn trim(&mut self) {
        while self.said.len() > SHOWN {
            self.old.insert(self.said.remove(0).id);
        }
    }
}

enum Job {
    Add {
        file: PathBuf,
        with: Id,
        bytes: Vec<u8>,
        letter: Option<LetterId>,
    },
    Delete(PathBuf),
    Ignored(PathBuf, Vec<u8>),
}

/// Writes on a thread of its own: a hard disk is slow, and he is flying.
struct Disk {
    jobs: Option<Sender<Job>>,
    done: Receiver<Result<Vec<LetterId>, String>>,
    thread: Option<JoinHandle<()>>,
}

/// To the end of the file, on the disk when this returns.
fn append(file: &Path, with: &Id, bytes: &[u8]) -> Result<(), String> {
    let say = |e: std::io::Error| format!("your chats can't be written ({e})");
    if !file.exists() {
        write_private(file, &framed(with))?;
    }
    // (Not "append": Windows couldn't take a half line back then.)
    let f = std::fs::File::options().write(true).open(file);
    let mut f = f.map_err(say)?;
    let before = f.seek(SeekFrom::End(0)).map_err(say)?;
    f.write_all(bytes)
        .and_then(|()| f.sync_data())
        .map_err(|e| {
            let _ = f.set_len(before);
            say(e)
        })
}

impl Disk {
    fn new() -> Disk {
        let (jobs, todo) = channel::<Job>();
        let (tell, done) = channel();
        let work = move || {
            while let Ok(first) = todo.recv() {
                // All of one chat at once: many letters may have waited.
                let all: Vec<Job> = std::iter::once(first).chain(todo.try_iter()).collect();
                let mut i = 0;
                while i < all.len() {
                    let r = match &all[i] {
                        Job::Add { file, with, .. } => {
                            let (mut out, mut ids) = (Vec::new(), Vec::new());
                            while let Some(Job::Add {
                                file: f,
                                bytes,
                                letter,
                                ..
                            }) = all.get(i)
                            {
                                if f != file {
                                    break;
                                }
                                out.extend(bytes);
                                ids.extend(*letter);
                                i += 1;
                            }
                            append(file, with, &out).map(|()| ids)
                        }
                        Job::Delete(f) => {
                            i += 1;
                            match std::fs::remove_file(f) {
                                Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                                    Err(format!("that chat can't be deleted ({e})"))
                                }
                                _ => Ok(Vec::new()),
                            }
                        }
                        Job::Ignored(f, b) => {
                            i += 1;
                            write_private(f, b).map(|()| Vec::new())
                        }
                    };
                    let _ = tell.send(r);
                }
            }
        };
        let thread = std::thread::Builder::new().name("chats".into());
        Disk {
            jobs: Some(jobs),
            done,
            thread: thread.spawn(work).ok(),
        }
    }

    fn job(&self, j: Job) {
        if let Some(s) = &self.jobs {
            let _ = s.send(j);
        }
    }
}

/// Everything is written before the game ends.
impl Drop for Disk {
    fn drop(&mut self) {
        self.jobs = None;
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

pub struct Store {
    dir: PathBuf,
    disk: Disk,
    /// The list of the ignored is there but can't be read: it isn't
    /// written over.
    closed: bool,
    /// Something couldn't be written: what is here isn't all on the disk.
    pub failed: bool,
    pub me: Id,
    pub chats: Vec<Chat>,
    /// Pilots he doesn't want to hear from, and their names.
    pub ignored: Vec<(Id, String)>,
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Entries of a file, each with its length in front.
fn entries(mut b: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    while let Some((n, rest)) = b.split_first_chunk::<2>() {
        let n = usize::from(u16::from_le_bytes(*n));
        let Some((e, rest)) = rest.split_at_checked(n) else {
            break;
        };
        out.push(e);
        b = rest;
    }
    out
}

fn framed(b: &[u8]) -> Vec<u8> {
    [&(b.len() as u16).to_le_bytes()[..], b].concat()
}

impl Store {
    pub fn open(dir: &Path, me: Id) -> Store {
        let mut s = Store {
            dir: dir.to_owned(),
            disk: Disk::new(),
            closed: false,
            failed: false,
            me,
            chats: Vec::new(),
            ignored: Vec::new(),
        };
        for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let f = f.path();
            let Ok(b) = std::fs::read(&f) else {
                continue;
            };
            let all = entries(&b);
            let good: usize = all.iter().map(|e| e.len() + 2).sum();
            if f.extension().is_none_or(|e| e != END) {
                continue;
            }
            // (The power went in the middle of the last line.)
            if good < b.len() {
                if let Ok(f) = std::fs::File::options().write(true).open(&f) {
                    let _ = f.set_len(good as u64);
                }
            }
            // The first says with whom.
            let Some(with) = all.first().and_then(|e| <Id>::try_from(*e).ok()) else {
                continue;
            };
            let mut c = Chat {
                with,
                name: String::new(),
                said: Vec::new(),
                read: 0,
                old: HashSet::new(),
            };
            for e in &all[1..] {
                c.take(&mut R(e));
            }
            c.trim();
            s.chats.push(c);
        }
        match std::fs::read(dir.join("ignored")) {
            Ok(b) => {
                let all = R(&b).list(|r| Some((r.take()?, r.text(64)?)));
                s.ignored = all.unwrap_or_default();
            }
            Err(e) => s.closed = e.kind() != std::io::ErrorKind::NotFound,
        }
        s.sort();
        s
    }

    /// The newest first.
    fn sort(&mut self) {
        self.chats.sort_by_key(|c| std::cmp::Reverse(c.last()));
    }

    fn file(&self, with: &Id) -> PathBuf {
        self.dir.join(hex(with)).with_extension(END)
    }

    /// To the end of his file, by and by ([`Disk`]).
    fn add(&self, with: &Id, all: &[W], letter: Option<LetterId>) {
        self.disk.job(Job::Add {
            file: self.file(with),
            with: *with,
            bytes: all.iter().flat_map(|w| framed(&w.0)).collect(),
            letter,
        });
    }

    /// Letters that are on the disk now, and what went wrong.
    pub fn kept(&mut self) -> (Vec<LetterId>, Option<String>) {
        let (mut all, mut wrong) = (Vec::new(), None);
        for d in self.disk.done.try_iter() {
            match d {
                Ok(l) => all.extend(l),
                Err(e) => {
                    self.failed = true;
                    wrong = Some(e);
                }
            }
        }
        (all, wrong)
    }

    pub fn chat(&self, with: &Id) -> Option<&Chat> {
        self.chats.iter().find(|c| c.with == *with)
    }

    fn chat_mut(&mut self, with: &Id) -> Option<&mut Chat> {
        self.chats.iter_mut().find(|c| c.with == *with)
    }

    /// A chat with him, if there is none yet. (Without a line in it there
    /// is no file.)
    pub fn begin(&mut self, with: Id, name: &str) {
        match self.chat_mut(&with) {
            Some(c) => name.clone_into(&mut c.name),
            None => self.chats.insert(
                0,
                Chat {
                    with,
                    name: name.to_owned(),
                    said: Vec::new(),
                    read: 0,
                    old: HashSet::new(),
                },
            ),
        }
    }

    /// Kept, whoever wrote it. Whether it is news. ([`Store::kept`] tells
    /// when it is on the disk.)
    pub fn keep(&mut self, l: &Letter, name: &str, now: u64) -> bool {
        let mine = l.from == self.me;
        let with = if mine { l.to } else { l.from };
        if !mine && self.ignored.iter().any(|i| i.0 == with) {
            return false;
        }
        if self.chat(&with).is_some_and(|c| c.has(&l.id)) {
            return false;
        }
        // (A clock that is ahead doesn't put him first forever.)
        let time = l.time.min(now);
        let line = W::new(2).raw(&l.id).u8(u8::from(mine));
        let line = line.u64(time).text(&plain(&l.text));
        let named = self.chat(&with).filter(|c| !c.said.is_empty());
        let mut all = Vec::new();
        if named.is_none_or(|c| c.name != name) {
            all.push(W::new(1).text(name));
        }
        all.push(line);
        self.add(&with, &all, Some(l.id));
        self.begin(with, name);
        if let Some(c) = self.chat_mut(&with) {
            for w in &all {
                c.take(&mut R(&w.0));
            }
            c.trim();
        }
        self.sort();
        true
    }

    pub fn fate(&mut self, id: &LetterId, fate: &Fate) -> Option<Id> {
        let state = match fate {
            Fate::Waits => State::Waits,
            Fate::Arrived => State::Arrived,
            Fate::Again | Fate::Later(_) => return None,
            Fate::No(_) => State::No,
        };
        let has = |s: &&mut Said| s.id == *id && s.mine;
        let mut all = self.chats.iter_mut();
        let (with, s) = all.find_map(|c| Some((c.with, c.said.iter_mut().find(has)?)))?;
        // (Its arrival may be told before that it waits.)
        if s.state == state || s.state == State::Arrived {
            return Some(with);
        }
        s.state = state;
        let n = match state {
            State::Waits => 1,
            State::Arrived => 2,
            _ => 3,
        };
        self.add(&with, &[W::new(4).raw(id).u8(n)], None);
        Some(with)
    }

    /// Our letters that aren't known to have arrived: those the database
    /// never had, and those it had.
    pub fn open_letters(&self) -> (Vec<Letter>, Vec<(LetterId, Id)>) {
        let (mut here, mut there) = (Vec::new(), Vec::new());
        for c in &self.chats {
            for s in c.said.iter().filter(|s| s.mine) {
                match s.state {
                    State::Here => here.extend(self.letter(&c.with, &s.id)),
                    State::Waits => there.push((s.id, c.with)),
                    _ => {}
                }
            }
        }
        (here, there)
    }

    /// One of ours, as it was.
    pub fn letter(&self, with: &Id, id: &LetterId) -> Option<Letter> {
        let c = self.chat(with)?;
        let s = c.said.iter().find(|s| s.id == *id && s.mine)?;
        Some(Letter {
            id: *id,
            from: self.me,
            to: *with,
            time: s.time,
            text: s.text.clone(),
        })
    }

    /// Everything in it was seen. `Some`: up to there, if that is news.
    pub fn read(&mut self, with: &Id) -> Option<u64> {
        let c = self.chat(with).filter(|c| c.new_lines() > 0)?;
        let until = c.last();
        self.read_until(with, until);
        Some(until)
    }

    /// (Also when another computer of his says so.)
    pub fn read_until(&mut self, with: &Id, until: u64) {
        // (Never more than there is.)
        let last = self.chat(with).map_or(0, Chat::last);
        let until = until.min(last);
        let Some(c) = self.chat_mut(with).filter(|c| c.read < until) else {
            return;
        };
        c.read = until;
        if !c.said.is_empty() {
            self.add(with, &[W::new(3).u64(until)], None);
        }
    }

    pub fn delete(&mut self, with: &Id) {
        self.disk.job(Job::Delete(self.file(with)));
        self.chats.retain(|c| c.with != *with);
    }

    pub fn is_ignored(&self, who: &Id) -> bool {
        self.ignored.iter().any(|i| i.0 == *who)
    }

    pub fn ignore(&mut self, who: Id, name: &str, on: bool) {
        self.ignored.retain(|i| i.0 != who);
        if on {
            self.ignored.push((who, name.to_owned()));
        }
        let w = W(Vec::new()).list(&self.ignored, |w, i| w.raw(&i.0).text(&i.1));
        if !self.closed {
            let f = self.dir.join("ignored");
            self.disk.job(Job::Ignored(f, w.0));
        }
    }

    pub fn new_lines(&self) -> usize {
        self.chats.iter().map(Chat::new_lines).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn letter(n: u8, from: u8, to: u8, time: u64) -> Letter {
        Letter {
            id: [n; 16],
            from: [from; 32],
            to: [to; 32],
            time,
            text: format!("line {n}"),
        }
    }

    #[test]
    fn chats_are_kept_until_deleted() {
        let dir = std::env::temp_dir().join(format!("sse-chats-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let me = [1; 32];
        let mut s = Store::open(&dir, me);
        assert!(s.keep(&letter(1, 2, 1, 100), "Dave", 1000));
        // The same once more (it came again because we were cut off).
        assert!(!s.keep(&letter(1, 2, 1, 100), "Dave", 1000));
        assert!(s.keep(&letter(2, 1, 2, 101), "Dave", 1000));
        assert!(s.keep(&letter(3, 3, 1, 5000), "Zed", 1000));
        assert_eq!((s.new_lines(), &s.chats[0].name[..]), (2, "Zed"));
        assert_eq!(s.read(&[2; 32]), Some(101));
        assert_eq!(s.read(&[2; 32]), None);
        // Written before what was read already, but came later: it is new.
        s.keep(&letter(4, 2, 1, 90), "Dave", 1000);
        assert_eq!(s.chat(&[2; 32]).unwrap().new_lines(), 1);
        assert_eq!(s.open_letters().0.len(), 1);
        s.fate(&[2; 16], &Fate::Waits);
        // The power goes while a line is written.
        let f = s.file(&[2; 32]);
        drop(s);
        let b = std::fs::read(&f).unwrap();
        std::fs::write(&f, [&b[..], &[200, 0, 2, 9]].concat()).unwrap();
        let mut s = Store::open(&dir, me);
        let c = s.chat(&[2; 32]).unwrap();
        let t: Vec<_> = c.said.iter().map(|s| (&s.text[..], s.mine)).collect();
        assert_eq!(t, [("line 1", false), ("line 2", true), ("line 4", false)]);
        assert_eq!((c.new_lines(), &c.name[..]), (1, "Dave"));
        // (A clock four thousand seconds ahead.)
        assert_eq!(s.chat(&[3; 32]).unwrap().said[0].time, 1000);
        assert_eq!(s.open_letters().1, [([2; 16], [2; 32])]);
        s.fate(&[2; 16], &Fate::Arrived);
        s.fate(&[2; 16], &Fate::Waits);
        assert!(s.open_letters().1.is_empty());
        // A new name, on another chat than the last.
        s.keep(&letter(5, 3, 1, 1001), "Zedd", 2000);
        s.delete(&[2; 32]);
        s.ignore([4; 32], "Pest", true);
        drop(s);
        let mut s = Store::open(&dir, me);
        assert_eq!((s.chats.len(), &s.chats[0].name[..]), (1, "Zedd"));
        assert!(!s.keep(&letter(6, 4, 1, 1001), "Pest", 2000));
        s.ignore([4; 32], "Pest", false);
        assert!(s.keep(&letter(6, 4, 1, 1001), "Pest", 2000));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
