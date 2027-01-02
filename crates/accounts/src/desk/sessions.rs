//! Who is logged in (owner, 2027-01-01: no key on a computer that somebody could
//! copy). Without a session a pilot's hand ([`crate::pilot`]) gets nothing here.
//! Only what tokens and secrets hash to is kept.

use super::{hex, Desk, Visitor, DAY, JUNK, MINUTE, SLOWLY};
use crate::book::Hash;
use crate::say::Tell;
use net::cert::sha256;
use net::msg::{R, W};
use net::player::{random, Id};

pub const LOGGED_OUT: &str = "You aren't logged in any more. Type your password again.";
/// A saved login was used that had been used before: there are two of it.
pub const COPIED: &str =
    "This saved login was used somewhere else, too, so it is over, and everybody who used it is \
     logged out. Type your password again. If that wasn't you, change your password.";

/// Without a sign of life it is over after so long.
const UNSEEN: u64 = 7 * DAY;
/// A saved login that isn't used.
const UNUSED: u64 = 90 * DAY;
/// It is written down that a session is alive this often.
const NOTE: u64 = 3600;
/// Of one pilot: the oldest make room.
const MOST_SESSIONS: usize = 20;
const MOST_LOGINS: usize = 10;
/// Secrets before the one that counts now.
const MOST_BEFORE: usize = 30;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Session {
    token: Hash,
    /// The saved login it came from.
    of: Option<[u8; 16]>,
    seen: u64,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Login {
    number: [u8; 16],
    /// The secret that has to come next, and those that came.
    now: Hash,
    before: Vec<Hash>,
    share: [u8; 32],
    seen: u64,
}

/// Of one pilot.
#[derive(Clone, Default, PartialEq, Eq)]
pub(super) struct Sessions {
    all: Vec<Session>,
    logins: Vec<Login>,
}

impl Sessions {
    pub(super) fn write(&self, w: W) -> W {
        let w = w.list(&self.all, |w, s| {
            let of = s.of.unwrap_or_default();
            (w.raw(&s.token).u8(u8::from(s.of.is_some())).raw(&of)).u64(s.seen)
        });
        w.list(&self.logins, |w, l| {
            let w = w.raw(&l.number).raw(&l.now);
            let w = w.list(&l.before, |w, b| w.raw(b));
            w.raw(&l.share).u64(l.seen)
        })
    }

    pub(super) fn read(r: &mut R) -> Option<Sessions> {
        Some(Sessions {
            all: r.list(|r| {
                let (token, is, of) = (r.take()?, r.flag()?, r.take()?);
                Some(Session {
                    token,
                    of: is.then_some(of),
                    seen: r.u64()?,
                })
            })?,
            logins: r.list(|r| {
                Some(Login {
                    number: r.take()?,
                    now: r.take()?,
                    before: r.list(|r| r.take())?,
                    share: r.take()?,
                    seen: r.u64()?,
                })
            })?,
        })
    }

    fn tidy(&mut self, now: u64) {
        self.all.retain(|s| now < s.seen.saturating_add(UNSEEN));
        self.logins.retain(|l| now < l.seen.saturating_add(UNUSED));
        let n = self.all.len().saturating_sub(MOST_SESSIONS);
        self.all.sort_by_key(|s| s.seen);
        self.all.drain(..n);
        let n = self.logins.len().saturating_sub(MOST_LOGINS);
        self.logins.sort_by_key(|l| l.seen);
        self.logins.drain(..n);
    }

    fn open(&mut self, of: Option<[u8; 16]>, now: u64) -> Result<[u8; 32], String> {
        let token = random()?;
        self.all.push(Session {
            token: sha256(&token),
            of,
            seen: now,
        });
        self.tidy(now);
        Ok(token)
    }

    /// This saved login is over, and who came in by it is out.
    fn end(&mut self, number: &[u8; 16]) {
        self.logins.retain(|l| l.number != *number);
        self.all.retain(|s| s.of != Some(*number));
    }

    /// Another password: only this one stays.
    pub(super) fn only(&mut self, token: Option<Hash>) {
        self.logins.clear();
        self.all.retain(|s| Some(s.token) == token);
        for s in &mut self.all {
            s.of = None;
        }
    }
}

impl Desk {
    /// Whether that session is alive.
    pub(super) fn lives(&mut self, (id, token): &(Id, Hash), now: u64) -> bool {
        let Ok(p) = self.private(id) else {
            return false;
        };
        let alive = |s: &&mut Session| s.token == *token && now < s.seen.saturating_add(UNSEEN);
        let Some(s) = p.sessions.all.iter_mut().find(alive) else {
            return false;
        };
        if now >= s.seen.saturating_add(NOTE) {
            s.seen = now;
            let _ = self.save(id);
        }
        true
    }

    /// Whom this visitor is logged in as.
    pub(super) fn logged_in(&mut self, v: &Visitor, now: u64) -> Result<Id, String> {
        match v.session {
            Some(s) if self.lives(&s, now) => Ok(s.0),
            _ => Err(LOGGED_OUT.into()),
        }
    }

    /// He may change this pilot: he is logged in, or proved the password just now.
    pub(super) fn may_change(&mut self, v: &Visitor, id: &Id, now: u64) -> bool {
        self.has_proved(v) == Some(*id) || self.logged_in(v, now).is_ok_and(|x| x == *id)
    }

    /// (Not with a password that was changed meanwhile.)
    fn has_proved(&self, v: &Visitor) -> Option<Id> {
        let (id, master) = v.proved?;
        let now = self.people.view(&id)?.master;
        (now == master).then_some(id)
    }

    /// Each of these is written to the disk, while everybody waits.
    fn not_too_often(&mut self, id: &Id, now: u64) -> Result<(), String> {
        match self.tally.over(format!("login|{}", hex(id)), 3600, 60, now) {
            true => Err(SLOWLY.into()),
            false => Ok(()),
        }
    }

    fn begins(&mut self, v: &mut Visitor, id: Id, token: [u8; 32]) -> Result<(), String> {
        self.save(&id)?;
        v.session = Some((id, sha256(&token)));
        Ok(())
    }

    pub(super) fn open_session(&mut self, v: &mut Visitor, now: u64) -> Result<Tell, String> {
        let id = self.has_proved(v).ok_or(JUNK)?;
        v.proved = None;
        self.not_too_often(&id, now)?;
        let token = self.private(&id)?.sessions.open(None, now)?;
        self.begins(v, id, token)?;
        Ok(Tell::Session(token))
    }

    pub(super) fn has_session(
        &mut self,
        v: &mut Visitor,
        pilot: Id,
        token: &[u8; 32],
        now: u64,
    ) -> Result<Tell, String> {
        // (Nothing is kept for a pilot somebody made up.)
        if self.people.story(&pilot).is_none() {
            return Err(LOGGED_OUT.into());
        }
        let s = (pilot, sha256(token));
        if !self.lives(&s, now) {
            return Err(LOGGED_OUT.into());
        }
        v.session = Some(s);
        Ok(Tell::Done)
    }

    pub(super) fn keep_login(
        &mut self,
        v: &mut Visitor,
        next: [u8; 32],
        now: u64,
    ) -> Result<Tell, String> {
        let id = self.logged_in(v, now)?;
        self.not_too_often(&id, now)?;
        let (r, share) = (random()?, random()?);
        let number: [u8; 16] = std::array::from_fn(|i| r[i]);
        let s = &mut self.private(&id)?.sessions;
        s.logins.push(Login {
            number,
            now: next,
            before: Vec::new(),
            share,
            seen: now,
        });
        // (With that login this game's session ends, too.)
        let mine = v.session.map(|s| s.1);
        for x in s.all.iter_mut().filter(|x| Some(x.token) == mine) {
            x.of = Some(number);
        }
        s.tidy(now);
        self.save(&id)?;
        Ok(Tell::Kept { number, share })
    }

    pub(super) fn resume(
        &mut self,
        v: &mut Visitor,
        (id, number): (Id, [u8; 16]),
        (secret, next): ([u8; 32], [u8; 32]),
        now: u64,
    ) -> Result<Tell, String> {
        if self.people.story(&id).is_none() {
            return Err(LOGGED_OUT.into());
        }
        if self.home_over("resume", v.from, 15 * MINUTE, 120, now) {
            return Err(SLOWLY.into());
        }
        let was = sha256(&secret);
        let s = &mut self.private(&id)?.sessions;
        s.tidy(now);
        let l = s.logins.iter_mut().find(|l| l.number == number);
        let l = l.ok_or(LOGGED_OUT)?;
        if l.before.contains(&was) {
            s.end(&number);
            self.save(&id)?;
            self.log
                .push("a saved login was used twice: it is over".into());
            return Err(COPIED.into());
        }
        if l.now != was {
            return Err(LOGGED_OUT.into());
        }
        l.before.push(was);
        let n = l.before.len().saturating_sub(MOST_BEFORE);
        l.before.drain(..n);
        (l.now, l.seen) = (next, now);
        let share = l.share;
        let token = s.open(Some(number), now)?;
        self.begins(v, id, token)?;
        Ok(Tell::Resumed { share, token })
    }

    pub(super) fn forget_login(
        &mut self,
        v: &Visitor,
        number: &[u8; 16],
        now: u64,
    ) -> Result<Tell, String> {
        let id = self.logged_in(v, now)?;
        self.not_too_often(&id, now)?;
        let s = &mut self.private(&id)?.sessions;
        s.logins.retain(|l| l.number != *number);
        // (This game goes on.)
        let mine = v.session.map(|s| s.1);
        for x in s.all.iter_mut().filter(|x| Some(x.token) == mine) {
            x.of = None;
        }
        s.end(number);
        self.save(&id)?;
        Ok(Tell::Done)
    }

    pub(super) fn log_out(
        &mut self,
        v: &mut Visitor,
        everywhere: bool,
        now: u64,
    ) -> Result<Tell, String> {
        let id = self.logged_in(v, now)?;
        let mine = v.session.take().map(|s| s.1);
        let s = &mut self.private(&id)?.sessions;
        if everywhere {
            s.only(None);
        } else {
            s.all.retain(|x| Some(x.token) != mine);
        }
        self.save(&id)?;
        self.log.push(match everywhere {
            true => "a pilot logged out everywhere".into(),
            false => "a pilot logged out".into(),
        });
        Ok(Tell::Done)
    }

    /// Whose session is over hangs up: letters and the rest are for him alone.
    pub(super) fn ends_lines(&mut self, v: &mut Visitor, now: u64) -> bool {
        if !v.line || v.looked == now {
            return false;
        }
        v.looked = now;
        let over = v.me.is_some_and(|s| !self.lives(&s, now));
        if over {
            self.closed(v, LOGGED_OUT);
            v.link.close(LOGGED_OUT);
        }
        over
    }
}
