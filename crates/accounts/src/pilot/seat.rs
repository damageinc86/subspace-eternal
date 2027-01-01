//! Logged in, without anything on this computer that somebody could copy and then be
//! that pilot (owner, 2027-01-01).
//!
//! The password opens the pilot's master key, and from that comes his *hand*: what signs
//! for him, as a computer's own key did before. It is in memory only. Another password is
//! another hand. Beside it the database gives a token, without which the hand gets
//! nothing there. [`Account::stay`] is for who doesn't want to type his password at
//! every start.

use super::{good_password, mark_of, unix, Account, Talk, ANSWER, LATE, ODD, SAVED, WRONG};
use crate::book::{Deed, NAME_TAKEN};
use crate::desk::effort_for;
use crate::desk::sessions::LOGGED_OUT;
use crate::lock::{new_seed, work, Seed};
use crate::people::Sealed;
use crate::say::{Named, Say, Tell};
use crate::story::{Step, Story};
use net::cert::sha256;
use net::msg::{R, W};
use net::player::{random, Id, Key};
use net::veil::{self, Lock};
use ring::aead::{Aad, LessSafeKey, Nonce, UnboundKey, AES_256_GCM};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use zeroize::Zeroizing;

/// What one pilot who is logged in here works with.
pub(super) struct Seat {
    hand: Seed,
    /// His letters are locked with this.
    letters: Seed,
    token: Zeroizing<[u8; 32]>,
    /// The saved login it belongs to.
    saved: Option<[u8; 16]>,
}

/// By the account's files: every part of the game opens those anew.
static SEATS: Mutex<Vec<(PathBuf, Arc<Seat>)>> = Mutex::new(Vec::new());

fn seats() -> std::sync::MutexGuard<'static, Vec<(PathBuf, Arc<Seat>)>> {
    SEATS.lock().unwrap_or_else(|e| e.into_inner())
}

pub(super) fn of(file: &Path) -> Option<Arc<Seat>> {
    seats().iter().find(|s| s.0 == file).map(|s| s.1.clone())
}

fn sit(file: &Path, s: Seat) -> Arc<Seat> {
    let s = Arc::new(s);
    let mut all = seats();
    all.retain(|x| x.0 != file);
    all.push((file.to_owned(), s.clone()));
    s
}

pub(super) fn leave(file: &Path) {
    seats().retain(|x| x.0 != file);
}

/// The game ended: for tests, which don't.
#[doc(hidden)]
pub fn close_game(dir: &Path) {
    seats().retain(|x| !x.0.starts_with(dir));
}

fn from(what: &[u8], seed: &[u8; 32]) -> Seed {
    let words = Zeroizing::new([b"subspace-eternal: ", what, b"\0", &seed[..]].concat());
    Zeroizing::new(sha256(&words))
}

impl Seat {
    pub(super) fn key(&self) -> Key {
        Key::from_seed(&self.hand)
    }

    pub(super) fn letters(&self) -> x25519_dalek::StaticSecret {
        (*self.letters).into()
    }

    /// (Before the database gave a token.)
    fn new(master: &Seed) -> Seat {
        Seat {
            hand: from(b"my hand", master),
            letters: from(b"my letters", master),
            token: Zeroizing::new([0; 32]),
            saved: None,
        }
    }
}

/// A saved login, as its file has it.
struct Saved {
    number: [u8; 16],
    /// The newest last: whether the database heard of it isn't always known.
    secrets: Vec<[u8; 32]>,
    /// Hand and letters, locked with the database's half.
    locked: Vec<u8>,
}

fn lock_of(share: &[u8; 32]) -> LessSafeKey {
    let k = from(b"saved login", share);
    LessSafeKey::new(UnboundKey::new(&AES_256_GCM, &k[..]).expect("32 bytes are a key"))
}

impl Saved {
    fn lock_up(pilot: &Id, share: &[u8; 32], s: &Seat) -> Result<Vec<u8>, String> {
        let nonce: [u8; 12] = random()?[..12].try_into().expect("12 of 32");
        let mut b = [&s.hand[..], &s.letters[..]].concat();
        let once = Nonce::assume_unique_for_key(nonce);
        (lock_of(share).seal_in_place_append_tag(once, Aad::from(pilot), &mut b))
            .map_err(|_| "The login couldn't be saved.")?;
        Ok([&nonce[..], &b].concat())
    }

    fn open(&self, pilot: &Id, share: &[u8; 32]) -> Option<(Seed, Seed)> {
        let (nonce, rest) = self.locked.split_first_chunk::<12>()?;
        let mut b = Zeroizing::new(rest.to_vec());
        let once = Nonce::assume_unique_for_key(*nonce);
        let plain = (lock_of(share).open_in_place(once, Aad::from(pilot), &mut b)).ok()?;
        let (hand, letters) = plain.split_first_chunk::<32>()?;
        Some((
            Zeroizing::new(*hand),
            Zeroizing::new(letters.try_into().ok()?),
        ))
    }

    fn write(&self, at: &Path) -> Result<(), String> {
        let w = W::new(1).raw(&self.number);
        let w = w.list(&self.secrets, |w, s| w.raw(s)).bytes(&self.locked);
        veil::write(at, Lock::default(), &w.0)
    }

    fn read(at: &Path) -> Option<Saved> {
        let b = veil::read(at, Lock::default()).ok()?;
        let mut r = R(&b);
        if r.u8()? != 1 {
            return None;
        }
        Some(Saved {
            number: r.take()?,
            secrets: r.list(|r| r.take())?,
            locked: r.bytes(1024)?,
        })
    }
}

/// Only one game at a time uses a saved login: two at once would look like a copy.
fn alone(at: &Path) -> Result<std::fs::File, String> {
    let f = at.with_extension("busy");
    let f = std::fs::File::create(&f).map_err(|e| format!("{} ({e})", f.display()))?;
    let began = Instant::now();
    while f.try_lock().is_err() {
        if began.elapsed() > ANSWER {
            return Err(LATE.into());
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    Ok(f)
}

impl Account {
    /// He is logged in with this.
    fn take_seat(&mut self, s: Seat) {
        self.key = s.key();
        self.seat = Some(sit(&self.file, s));
    }

    /// His hand isn't one of his any more.
    pub(super) fn leave_seat(&mut self) {
        let same = |s: &Arc<Seat>| self.seat.as_ref().is_some_and(|m| m.hand == s.hand);
        if of(&self.file).as_ref().is_some_and(same) {
            leave(&self.file);
        }
        self.seat = None;
    }

    /// The database knows pilots by their password: no computer has a key of its own.
    pub fn is_by_password(&self) -> bool {
        self.by_password
    }

    /// Logged in, as far as this game knows.
    pub fn is_logged_in(&self) -> bool {
        self.by_password && self.seat.is_some()
    }

    /// This connection is his.
    pub(super) fn show(&mut self, t: &mut Talk) -> Result<(), String> {
        if t.tickets.is_none() {
            return Ok(());
        }
        self.by_password = true;
        // (Another part of the game may have logged in again, or out.)
        self.seat = of(&self.file);
        if let Some(s) = &self.seat {
            self.key = s.key();
        }
        let r = self.show_him(t);
        if r.as_ref().is_err_and(|e| e == LOGGED_OUT) {
            self.seat = None;
        }
        r
    }

    /// The same, as this game knows him.
    pub(crate) fn show_him(&self, t: &mut Talk) -> Result<(), String> {
        if t.tickets.is_none() || t.shown == Some(self.id) {
            return Ok(());
        }
        let s = self.seat.as_ref().ok_or(LOGGED_OUT)?;
        let say = Say::Session {
            pilot: self.id,
            token: *s.token,
        };
        let r = t.done(&say);
        match &r {
            Ok(()) => t.shown = Some(self.id),
            Err(e) if e == LOGGED_OUT => {
                if of(&self.file).is_some_and(|x| x.token == s.token) {
                    leave(&self.file);
                }
            }
            Err(_) => {}
        }
        r
    }

    /// Whether he still is logged in, as the database says.
    pub fn check(&mut self, t: &mut Talk) -> Result<(), String> {
        self.show(t)
    }

    /// The token, after the password (or a code) was right on this connection.
    fn log_in(&mut self, t: &mut Talk, mut s: Seat) -> Result<(), String> {
        let Tell::Session(token) = t.ask(&Say::Open)? else {
            return Err(ODD.into());
        };
        s.token = Zeroizing::new(token);
        t.shown = Some(self.id);
        self.take_seat(s);
        Ok(())
    }

    /// Whether the next start logs him in by itself.
    pub fn stays(&self) -> bool {
        self.file.with_extension(SAVED).is_file()
    }

    /// Stay logged in on this computer, or not any more.
    pub fn stay(&mut self, t: &mut Talk, yes: bool) -> Result<(), String> {
        self.show(t)?;
        let at = self.file.with_extension(SAVED);
        let _one = alone(&at)?;
        if let Some(s) = Saved::read(&at) {
            t.done(&Say::Forget(s.number))?;
            std::fs::remove_file(&at).map_err(|e| format!("{} ({e})", at.display()))?;
        }
        if !yes {
            return Ok(());
        }
        let seat = self.seat.clone().ok_or(LOGGED_OUT)?;
        let secret = random()?;
        let Tell::Kept { number, share } = t.ask(&Say::Keep(sha256(&secret)))? else {
            return Err(ODD.into());
        };
        let s = Saved {
            number,
            secrets: vec![secret],
            locked: Saved::lock_up(&self.id, &share, &seat)?,
        };
        s.write(&at)?;
        sit(
            &self.file,
            Seat {
                hand: seat.hand.clone(),
                letters: seat.letters.clone(),
                token: seat.token.clone(),
                saved: Some(number),
            },
        );
        Ok(())
    }

    /// The game started: logged in again with the saved login. `Ok(false)`: there is none.
    pub fn resume(&mut self, t: &mut Talk) -> Result<bool, String> {
        let at = self.file.with_extension(SAVED);
        if t.tickets.is_none() || !at.is_file() {
            return Ok(false);
        }
        let _one = alone(&at)?;
        // (Another part of the game was quicker.)
        if let Some(s) = of(&self.file) {
            (self.key, self.seat) = (s.key(), Some(s));
            return Ok(true);
        }
        let Some(mut s) = Saved::read(&at) else {
            let _ = std::fs::remove_file(&at);
            return Ok(false);
        };
        // (The newest first: then none is shown twice, whichever answer got lost. One that
        // is refused never got there before, and can come next.)
        let mut new = true;
        for secret in s.secrets.clone().into_iter().rev() {
            if std::mem::take(&mut new) {
                s.secrets.push(random()?);
                s.write(&at)?;
            }
            let next = *s.secrets.last().ok_or(ODD)?;
            let say = Say::Resume {
                pilot: self.id,
                number: s.number,
                secret,
                next: sha256(&next),
            };
            match t.ask(&say) {
                Ok(Tell::Resumed { share, token }) => {
                    let (hand, letters) = s.open(&self.id, &share).ok_or(ODD)?;
                    s.secrets = vec![next];
                    s.write(&at)?;
                    t.shown = Some(self.id);
                    self.take_seat(Seat {
                        hand,
                        letters,
                        token: Zeroizing::new(token),
                        saved: Some(s.number),
                    });
                    return Ok(true);
                }
                Ok(_) => return Err(ODD.into()),
                Err(e) if e == LOGGED_OUT => {
                    if s.secrets.len() > 1 && s.secrets[s.secrets.len() - 2] == secret {
                        s.secrets.pop();
                        s.write(&at)?;
                    }
                }
                Err(e) => {
                    if e == crate::desk::sessions::COPIED {
                        let _ = std::fs::remove_file(&at);
                    }
                    return Err(e);
                }
            }
        }
        let _ = std::fs::remove_file(&at);
        Err(LOGGED_OUT.into())
    }

    /// Here, or everywhere: then every saved login is over, too.
    pub fn log_out(&mut self, t: &mut Talk, everywhere: bool) -> Result<(), String> {
        if !everywhere {
            let at = self.file.with_extension(SAVED);
            let saved = Saved::read(&at);
            let shown = self.show(t);
            self.log_out_here();
            shown?;
            if let Some(s) = saved {
                t.done(&Say::Forget(s.number))?;
            }
            t.done(&Say::LogOut { everywhere })?;
        } else {
            self.show(t)?;
            t.done(&Say::LogOut { everywhere })?;
            self.log_out_here();
        }
        t.shown = None;
        Ok(())
    }

    /// Nothing here is logged in any more, whether or not the database hears of it.
    pub fn log_out_here(&mut self) {
        let _ = std::fs::remove_file(self.file.with_extension(SAVED));
        leave(&self.file);
        self.seat = None;
    }

    /// Another password: another hand. Everybody else is logged out.
    pub(super) fn change_by_password(
        &mut self,
        t: &mut Talk,
        old: &str,
        new: &str,
    ) -> Result<(), String> {
        self.show(t)?;
        let (m, _) = self.prove(t, old)?;
        let m = Key::from_seed(&m);
        let who = (&self.book.clone(), &self.root()[..], &self.id.clone());
        let (k, seed, sealed) = t.new_secret(who, new)?;
        let mut seat = Seat::new(&seed);
        let hand = seat.key();
        let mut s = self.story.clone().ok_or(ODD)?;
        let mut steps = Vec::new();
        let both: [(Deed, [&Key; 2]); 2] = [
            (Deed::Device(hand.id()), [&m, &hand]),
            (
                Deed::Renew {
                    master: k.id(),
                    keep: vec![hand.id()],
                },
                [&m, &k],
            ),
        ];
        for (deed, keys) in both {
            let last = s.face().last;
            let step = Step::new(&s.mark, self.id, last, deed, &keys, Some(&self.key));
            s.add(&step, unix())?;
            steps.push(step);
        }
        let was = self.seat.clone().ok_or(LOGGED_OUT)?;
        if let Err(e) = self.act(t, steps, Some(sealed), "") {
            // (Perhaps it was done, and only the answer got lost.)
            self.sure = true;
            if self.refresh(t).is_err() || self.master_now() != Some(k.id()) {
                return Err(e);
            }
        }
        seat.token = was.token.clone();
        self.take_seat(seat);
        if was.saved.is_some() || self.stays() {
            let _ = std::fs::remove_file(self.file.with_extension(SAVED));
            self.stay(t, true)?;
        }
        Ok(())
    }

    /// The master key, from the database: nothing here opens it.
    pub(super) fn prove(&mut self, t: &mut Talk, password: &str) -> Result<(Seed, Sealed), String> {
        self.refresh(t)?;
        let who = Named {
            id: self.id,
            mark: self.book,
            root: self.root(),
            name: self.name.clone(),
        };
        let (sealed, seed) = t.log_in(&who, password).map_err(|e| match &e[..] {
            WRONG => "That password isn't right.".to_owned(),
            _ => e,
        })?;
        if self.master_now() != Some(Key::from_seed(&seed).id()) {
            return Err(ODD.into());
        }
        Ok((seed, sealed))
    }

    /// The password was right: in, with the hand that goes with it.
    fn sit_down(&mut self, t: &mut Talk, master: &Seed, sealed: Sealed) -> Result<(), String> {
        let (seat, m) = (Seat::new(master), Key::from_seed(master));
        self.key = seat.key();
        let hand = self.key.id();
        let mut s = self.story.clone().ok_or(ODD)?;
        // (A pilot of an earlier build, whose computers had keys: they go. There may be as
        // many as he can have, so first.)
        if s.face().devices != [hand] {
            let mut steps = Vec::new();
            let was = s.face().devices.clone();
            let keep: Vec<Id> = was.iter().copied().filter(|d| *d == hand).collect();
            if was != keep {
                let (master, last) = (m.id(), s.face().last);
                let deed = Deed::Renew { master, keep };
                let mut one = Step::new(&self.book, self.id, last, deed, &[&m, &m], None);
                if !s.face().vouch.is_empty() {
                    one.signed.sigs.push(t.vouched("", &one)?);
                }
                s.add(&one, unix())?;
                steps.push(one);
            }
            if !s.face().devices.contains(&hand) {
                let (deed, last) = (Deed::Device(hand), s.face().last);
                let two = Step::new(&self.book, self.id, last, deed, &[&m, &self.key], None);
                s.add(&two, unix())?;
                steps.push(two);
            }
            self.act(t, steps, Some(sealed), "")?;
        }
        self.log_in(t, seat)
    }

    /// No key of this computer's: an earlier build made one.
    fn by_password_now(&mut self) -> Result<(), String> {
        self.by_password = true;
        (self.locked, self.sealed) = (Vec::new(), Vec::new());
        self.save()?;
        let _ = std::fs::remove_file(self.file.with_extension("key"));
        Ok(())
    }
}

#[cfg(test)]
impl Account {
    pub(crate) fn test_seat(&self) -> (Seed, Seed, [u8; 32]) {
        let s = self.seat.as_ref().unwrap();
        (s.hand.clone(), s.letters.clone(), *s.token)
    }

    pub(crate) fn test_seat_back(&mut self, (hand, letters, token): (Seed, Seed, [u8; 32])) {
        self.take_seat(Seat {
            hand,
            letters,
            token: Zeroizing::new(token),
            saved: None,
        });
    }

    /// What was in memory is gone.
    pub fn test_close(&self) {
        leave(&self.file);
    }

    /// The master key, as who knows the password gets it.
    pub fn test_master(&mut self, t: &mut Talk, password: &str) -> Key {
        Key::from_seed(&self.prove(t, password).unwrap().0)
    }

    /// The database heard the newest secret, and its answer got lost.
    pub fn test_resume_without_answer(&self, t: &mut Talk) {
        let at = self.file.with_extension(SAVED);
        let mut s = Saved::read(&at).unwrap();
        let (secret, next) = (*s.secrets.last().unwrap(), random().unwrap());
        s.secrets.push(next);
        s.write(&at).unwrap();
        let (pilot, number, next) = (self.id, s.number, sha256(&next));
        t.ask(&Say::Resume {
            pilot,
            number,
            secret,
            next,
        })
        .unwrap();
    }

    /// It never heard of this one.
    pub fn test_resume_without_question(&self) {
        let at = self.file.with_extension(SAVED);
        let mut s = Saved::read(&at).unwrap();
        s.secrets.push(random().unwrap());
        s.write(&at).unwrap();
    }
}

/// His files here, or new ones.
fn at_hand(dir: &Path, t: &mut Talk, who: &Named) -> Result<Account, String> {
    if let Some(mut a) = Account::all(dir).into_iter().find(|a| a.id == who.id) {
        a.refresh(t)?;
        return Ok(a);
    }
    let p = t.story(&who.id)?.ok_or(ODD)?;
    let (s, _) = p.told.story(unix())?;
    let nobody = Key::from_seed(&*new_seed()?);
    let mut a = Account::new(dir, s.mark, who.id, &s.face().name, nobody);
    (a.story, a.sure) = (Some(s), true);
    Ok(a)
}

/// He is in: his files are in their place.
fn settle(a: &mut Account, dir: &Path) -> Result<(), String> {
    a.by_password_now()?;
    // (A guest here would pass for him.)
    let number = dir.join("player.key");
    if Key::read(&number).is_some_and(|k| k.id() == a.id) {
        let _ = std::fs::remove_file(&number);
    }
    if a.is_new() {
        let s = of(&a.file);
        leave(&a.file);
        a.move_in()?;
        if let Some(s) = s {
            seats().push((a.file.clone(), s));
        }
    }
    Ok(())
}

pub(super) fn enter(
    dir: &Path,
    t: &mut Talk,
    (name, password): (&str, &str),
) -> Result<Account, String> {
    let all = t.who(name)?;
    let mut found = Err(WRONG.to_owned());
    for who in &all {
        match t.log_in(who, password) {
            Ok(l) => {
                found = Ok((who, l));
                break;
            }
            Err(e) => found = Err(e),
        }
    }
    let (who, (sealed, seed)) = found?;
    let mut a = at_hand(dir, t, who)?;
    if a.master_now() != Some(Key::from_seed(&seed).id()) {
        return Err(ODD.into());
    }
    a.sit_down(t, &seed, sealed)?;
    settle(&mut a, dir)?;
    Ok(a)
}

/// `first`: what this computer was known by in public zones; its scores are his then, and the
/// file goes: nobody is to be known by it any more.
pub(super) fn make(
    dir: &Path,
    t: &mut Talk,
    (name, password, email): (&str, &str, &str),
    first: Option<&Path>,
) -> Result<Account, String> {
    good_password(password, name)?;
    match t.free(name) {
        // Made already, but the answer got lost on the way.
        Err(e) if e == NAME_TAKEN => {
            let mut a = enter(dir, t, (name, password)).map_err(|_| e)?;
            let on = a.face().is_some_and(|f| !f.vouch.is_empty());
            if !on && !email.trim().is_empty() {
                a.unsent = a.link(t, password, (email, "")).err();
            }
            return Ok(a);
        }
        r => r?,
    }
    let to = match email.trim() {
        "" => None,
        _ if !t.mail => {
            return Err("This database sends no recovery emails: leave the address empty.".into())
        }
        e => Some(e),
    };
    let was = first.filter(|f| f.is_file()).and_then(Key::read);
    let mark = t.mark;
    let mut made = Err(String::new());
    for number in [was, None] {
        let has = number.is_some();
        made = make_with(dir, t, (name, password, to), number);
        match &made {
            // (Some pilot has it: made here once, say.)
            Err(e) if has && e == crate::story::THAT_NUMBER => {}
            Ok(_) if has => {
                if let Some(f) = first {
                    let _ = std::fs::remove_file(f);
                }
                break;
            }
            _ => break,
        }
    }
    let (mut a, m) = made?;
    debug_assert_eq!(a.book, mark);
    settle(&mut a, dir)?;
    // (He has his pilot, whatever becomes of that: he can link it later.)
    let sent = to.map(|e| a.link_with(t, &m, (e, "")));
    a.unsent = sent.and_then(Result::err);
    Ok(a)
}

fn make_with(
    dir: &Path,
    t: &mut Talk,
    (name, password, email): (&str, &str, Option<&str>),
    number: Option<Key>,
) -> Result<(Account, Key), String> {
    let (mark, now) = (t.mark, unix());
    // (The password is locked to who he is, and that is known first.)
    let master = new_seed()?;
    let m = Key::from_seed(&master);
    let seat = Seat::new(&master);
    let hand = seat.key();
    let one = number.unwrap_or_else(|| hand.again());
    let id = one.id();
    // (A slip in it shows before anything is made.)
    email.map(|e| mark_of(&id, e)).transpose()?;
    let sealed = t.lock_up((&mark, name, &id), password, &master)?;
    let deed = Deed::Register {
        name: name.to_owned(),
        master: m.id(),
    };
    let work = work(&effort_for(&mark, &id, name));
    let mut steps = vec![Step::new(&mark, id, [0; 32], deed, &[&m, &one], None)];
    let mut s = Story::new(mark, work, &steps, None, now)?.0;
    if id != hand.id() {
        let deed = Deed::Device(hand.id());
        let next = Step::new(&mark, id, s.face().last, deed, &[&m, &hand], None);
        s.add(&next, now)?;
        steps.push(next);
        // (His number is no key to anything.)
        let (master, keep) = (m.id(), vec![hand.id()]);
        let deed = Deed::Renew { master, keep };
        let last = Step::new(&mark, id, s.face().last, deed, &[&m, &m], None);
        s.add(&last, now)?;
        steps.push(last);
    }
    t.done(&Say::Register {
        mark,
        steps,
        sealed,
        work,
        label: String::new(),
    })?;
    let mut a = Account::new(dir, mark, id, name, hand);
    (a.story, a.sure) = (Some(s), true);
    a.log_in(t, seat)?;
    Ok((a, m))
}

/// With the code from his email: a new password, at once. Everybody else is logged out.
pub(super) fn recover(
    dir: &Path,
    t: &mut Talk,
    (name, code, new): (&str, &str, &str),
) -> Result<Account, String> {
    good_password(new, name)?;
    let no = "That code isn't right, or it is too old.";
    let who = t.who(name)?.into_iter().next().ok_or(no)?;
    let mut a = at_hand(dir, t, &who)?;
    let him = a.face().ok_or(ODD)?;
    if him.vouch.is_empty() {
        return Err(no.to_owned());
    }
    let (k, seed, sealed) = t.new_secret((&who.mark, &who.root, &who.id), new)?;
    let seat = Seat::new(&seed);
    a.key = seat.key();
    let deed = Deed::Reset {
        master: k.id(),
        device: a.key.id(),
        keep: Vec::new(),
    };
    let mut s = Step::new(&who.mark, who.id, him.last, deed, &[&a.key, &k], None);
    s.signed.sigs.push(t.vouched(code, &s)?);
    leave(&a.file);
    let _ = std::fs::remove_file(a.file.with_extension(SAVED));
    a.reset_here = Some(s.link());
    a.act(t, vec![s], Some(sealed), "")?;
    a.log_in(t, seat)?;
    settle(&mut a, dir)?;
    Ok(a)
}
