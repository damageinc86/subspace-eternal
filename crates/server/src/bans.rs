//! Who is kept out of a zone, by its owner's word (owner, 2026-12-27: kicks
//! and bans belong to each zone, never to a directory). After ASSS
//! `core/auth_ban.c`: for a time, with a reason that is told, and with its
//! words.
//!
//! A pilot is kept out as the pilot, whatever he calls himself and whichever
//! computer he comes from. From his home nobody comes in without a pilot
//! meanwhile, nor with one that was made since: his family still does.

use net::control::{Banned, Gone, FOR_GOOD};
use net::msg::{R, W};
use net::player::{Id, NOBODY};
use net::quic::{is_outside, one_home};
use net::veil::{self, Lock};
use std::collections::VecDeque;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// So many of those who left are remembered, and so long.
const GONE: usize = 12;
const LATELY: u64 = 3600;
/// Kept out at most; then the oldest that ends by itself makes room.
const MOST: usize = 1000;
const FILE: &str = "bans.bin";

/// Somebody at the door, or inside.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Who {
    pub name: String,
    /// Whose record his is: a pilot, or the key of a player without one.
    pub key: Id,
    /// The key of the computer.
    pub hand: Id,
    /// His home, if it can be told apart from others'.
    pub home: Option<IpAddr>,
    pub guest: bool,
    /// Since when this zone knows the pilot; 0: he is none.
    pub known: u64,
}

impl Who {
    /// (By way of a relay, or in our own home, everybody seems to be.)
    pub fn home_of(from: Option<std::net::SocketAddr>) -> Option<IpAddr> {
        let ip = from?.ip().to_canonical();
        is_outside(ip).then(|| one_home(ip))
    }
}

struct Ban {
    shown: Banned,
    since: u64,
    /// Keys of the pilot and of his computer.
    keys: Vec<Id>,
    home: Option<IpAddr>,
}

impl Ban {
    fn is_over(&self, now: u64) -> bool {
        self.shown.until != 0 && now >= self.shown.until
    }

    fn is_for(&self, w: &Who) -> bool {
        let his = |k: &Id| *k != NOBODY && self.keys.contains(k);
        let new = w.guest || w.known == 0 || w.known >= self.since;
        his(&w.key) || his(&w.hand) || new && w.home.is_some() && self.home == w.home
    }
}

#[derive(Default)]
struct All {
    bans: Vec<Ban>,
    gone: VecDeque<(Gone, Who)>,
    number: u32,
    /// Counts changes.
    version: u32,
}

#[derive(Default)]
pub struct Bans {
    all: Mutex<All>,
    file: Option<PathBuf>,
    /// The last one that writes, and what went wrong.
    saving: Mutex<Option<std::thread::JoinHandle<()>>>,
    trouble: std::sync::Arc<Mutex<Option<String>>>,
}

impl Drop for Bans {
    fn drop(&mut self) {
        self.settle();
    }
}

/// (Keys and homes are nobody's business.)
impl std::fmt::Debug for Bans {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Bans(..)")
    }
}

/// "for a reason", and how long still, in ASSS's words.
fn words(b: &Banned, now: u64) -> String {
    let why = match &b.reason[..] {
        "" => String::new(),
        r => format!(" for {r}"),
    };
    if b.until == 0 {
        return format!("You have been banned from this zone{why}.");
    }
    format!(
        "You have been temporarily kicked{why}. You may log in again in {}.",
        left(b.until.saturating_sub(now))
    )
}

/// "12m30s"; days and hours for longer ones.
pub fn left(secs: u64) -> String {
    let (d, h, m, s) = (secs / 86_400, secs / 3600 % 24, secs / 60 % 60, secs % 60);
    match (d, h) {
        (0, 0) => format!("{m}m{s}s"),
        (0, _) => format!("{h}h{m}m"),
        _ => format!("{d}d{h}h"),
    }
}

impl Bans {
    /// Kept in the zone's folder.
    pub fn open(dir: &Path) -> Result<Bans, String> {
        let file = dir.join(FILE);
        let b = match veil::read(&file, Lock::default()) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            // (Taken for empty, it would be written over, and all let in.)
            Err(e) => return Err(format!("{} can't be read ({e}).", file.display())),
        };
        let mut all = All::default();
        if !b.is_empty() {
            all.bans = read(&b).ok_or_else(|| format!("{} is damaged.", file.display()))?;
        }
        all.number = all.bans.iter().map(|b| b.shown.number).max().unwrap_or(0);
        Ok(Bans {
            all: Mutex::new(all),
            file: Some(file),
            saving: Mutex::default(),
            trouble: Default::default(),
        })
    }

    fn all(&self) -> MutexGuard<'_, All> {
        self.all.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// On a thread of its own, one after the other: a slow disk holds up
    /// neither an arena nor who is at the door.
    fn save(&self, all: &All) -> Result<(), String> {
        let Some(f) = self.file.clone() else {
            return Ok(());
        };
        let b = write(&all.bans);
        let mut last = self.saving.lock().unwrap_or_else(|e| e.into_inner());
        let (before, trouble) = (last.take(), self.trouble.clone());
        let save = move || {
            let _ = before.map(std::thread::JoinHandle::join);
            if let Err(e) = veil::write(&f, Lock::default(), &b) {
                let e = format!("The list of bans can't be saved ({e}).");
                *trouble.lock().unwrap_or_else(|e| e.into_inner()) = Some(e);
            }
        };
        let t = std::thread::Builder::new().name("bans".into()).spawn(save);
        *last = Some(t.map_err(|e| e.to_string())?);
        Ok(())
    }

    /// Why the last change couldn't be saved; said once.
    pub fn trouble(&self) -> Option<String> {
        let mut t = self.trouble.lock().unwrap_or_else(|e| e.into_inner());
        t.take()
    }

    /// Until all is on the disk.
    pub fn settle(&self) {
        let last = (self.saving.lock().unwrap_or_else(|e| e.into_inner())).take();
        let _ = last.map(std::thread::JoinHandle::join);
    }

    /// Why he may not come in.
    pub fn keeps_out(&self, w: &Who, now: u64) -> Option<String> {
        let all = self.all();
        let b = (all.bans.iter()).find(|b| !b.is_over(now) && b.is_for(w))?;
        Some(words(&b.shown, now))
    }

    /// `Ok`: what he is told. `minutes`: 0: only now.
    pub fn add(&self, w: &Who, minutes: u32, reason: &str, now: u64) -> Result<String, String> {
        let secs = match minutes {
            FOR_GOOD => u64::MAX,
            m => 60 * u64::from(m),
        };
        self.add_for(w, secs, reason, "", now)
    }

    /// `secs`: 0: only now; `u64::MAX`: for good. `by`: his name.
    pub fn add_for(
        &self,
        w: &Who,
        secs: u64,
        reason: &str,
        by: &str,
        now: u64,
    ) -> Result<String, String> {
        let reason = net::directory::plain(reason, net::control::MAX_REASON);
        // (Ours ends the sentence.)
        let reason = reason.trim_end_matches(['.', ' ']).to_owned();
        if secs == 0 {
            return Ok(match &reason[..] {
                "" => "You have been kicked from this zone.".into(),
                r => format!("You have been kicked from this zone for {r}."),
            });
        }
        let mut keys = vec![w.key, w.hand];
        keys.retain(|k| *k != NOBODY);
        keys.dedup();
        if keys.is_empty() && w.home.is_none() {
            return Err(format!(
                "{} has no account, and his connection doesn't tell him apart from others: he can \
                 only be kicked. \"Players without an account\" on page Zone keeps all of them out.",
                w.name
            ));
        }
        let mut all = self.all();
        all.bans.retain(|b| !b.is_over(now));
        // (Once more for the same one: the new one counts.)
        let same = |b: &Ban| match keys.is_empty() {
            true => b.keys.is_empty() && b.home == w.home,
            false => b.keys == keys,
        };
        all.bans.retain(|b| !same(b));
        if all.bans.len() >= MOST {
            let ends = |b: &&Ban| b.shown.until != 0;
            let Some(n) = (all.bans.iter().filter(ends))
                .min_by_key(|b| b.shown.until)
                .map(|b| b.shown.number)
            else {
                return Err("Too many are kept out. Let some of them in again first.".into());
            };
            all.bans.retain(|b| b.shown.number != n);
        }
        all.number += 1;
        let b = Ban {
            shown: Banned {
                number: all.number,
                name: w.name.clone(),
                until: match secs {
                    u64::MAX => 0,
                    s => now.saturating_add(s),
                },
                reason,
                by: by.into(),
            },
            since: now,
            keys,
            home: w.home,
        };
        let told = words(&b.shown, now);
        all.bans.push(b);
        all.version += 1;
        self.save(&all)?;
        Ok(told)
    }

    /// Somebody who left lately.
    pub fn who_left(&self, number: u32) -> Option<Who> {
        let all = self.all();
        let g = all.gone.iter().find(|g| g.0.number == number);
        g.map(|g| g.1.clone())
    }

    /// `Ok`: his name.
    pub fn lift(&self, number: u32) -> Result<String, String> {
        let mut all = self.all();
        let i = all.bans.iter().position(|b| b.shown.number == number);
        let b = all.bans.remove(i.ok_or("He isn't on the list any more.")?);
        all.version += 1;
        self.save(&all)?;
        Ok(b.shown.name)
    }

    pub fn left_now(&self, w: Who, now: u64) {
        let mut all = self.all();
        all.gone.retain(|g| {
            let same = g.1.key == w.key && g.1.key != NOBODY || g.1.name == w.name;
            !same && g.0.at + LATELY > now
        });
        all.number += 1;
        let g = Gone {
            number: all.number,
            name: w.name.clone(),
            at: now,
        };
        all.gone.push_front((g, w));
        all.gone.truncate(GONE);
        all.version += 1;
    }

    /// He is back: not one of those who left.
    pub fn is_here(&self, w: &Who) {
        let mut all = self.all();
        let n = all.gone.len();
        all.gone
            .retain(|g| !(g.1.name == w.name || g.1.key == w.key && w.key != NOBODY));
        if all.gone.len() != n {
            all.version += 1;
        }
    }

    /// For the owner, and a number for each change.
    pub fn shown(&self, now: u64) -> (u32, Vec<Banned>, Vec<Gone>) {
        let mut all = self.all();
        let n = all.bans.len() + all.gone.len();
        all.bans.retain(|b| !b.is_over(now));
        all.gone.retain(|g| g.0.at + LATELY > now);
        if all.bans.len() + all.gone.len() != n {
            all.version += 1;
        }
        let bans = all.bans.iter().rev().map(|b| b.shown.clone()).collect();
        let gone = all.gone.iter().map(|g| g.0.clone()).collect();
        (all.version, bans, gone)
    }
}

fn write(all: &[Ban]) -> Vec<u8> {
    let w = W::new(2).list(all, |w, b| {
        let s = &b.shown;
        let w = w
            .u32(s.number)
            .text(&s.name)
            .u64(s.until)
            .text(&s.reason)
            .text(&s.by);
        let w = w.u64(b.since).list(&b.keys, |w, k| w.raw(k));
        w.text(&b.home.map_or(String::new(), |h| h.to_string()))
    });
    w.0
}

fn read(b: &[u8]) -> Option<Vec<Ban>> {
    let mut r = R(b);
    // (1: without who did it.)
    let kind = r.u8().filter(|k| [1, 2].contains(k))?;
    let all = r.list(|r| {
        Some(Ban {
            shown: Banned {
                number: r.u32()?,
                name: r.text(256)?,
                until: r.u64()?,
                reason: r.text(1000)?,
                by: match kind {
                    1 => String::new(),
                    _ => r.text(256)?,
                },
            },
            since: r.u64()?,
            keys: r.list(|r| r.take())?,
            home: r.text(64)?.parse().ok(),
        })
    })?;
    r.0.is_empty().then_some(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: u64 = 1_800_000_000;

    fn pilot(n: u8, home: u8, known: u64) -> Who {
        Who {
            name: format!("P{n}"),
            key: [n; 32],
            hand: [n + 100; 32],
            home: Some([9, 9, 9, home].into()),
            guest: false,
            known,
        }
    }

    fn guest(n: u8, home: u8) -> Who {
        Who {
            guest: true,
            ..pilot(n, home, 0)
        }
    }

    #[test]
    fn who_is_kept_out_and_who_isnt() {
        let dir = std::env::temp_dir().join(format!("sse-bans-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let b = Bans::open(&dir).unwrap();
        let eve = pilot(1, 1, T - 1000);
        assert_eq!(b.keeps_out(&eve, T), None);
        // Only now: she may come back at once.
        let t = b.add(&eve, 0, "spam", T).unwrap();
        assert_eq!(t, "You have been kicked from this zone for spam.");
        assert_eq!(b.keeps_out(&eve, T), None);
        b.add(&eve, 10, "spam.", T).unwrap();
        // (After a restart of the zone, too.)
        b.settle();
        let b = Bans::open(&dir).unwrap();
        assert_eq!(
            b.keeps_out(&eve, T + 90).unwrap(),
            "You have been temporarily kicked for spam. You may log in again in 8m30s."
        );
        let out = |w: &Who| b.keeps_out(w, T + 90).is_some();
        // From elsewhere, under another name, without her pilot, with a new one.
        let away = Who {
            home: None,
            name: "Other".into(),
            ..eve.clone()
        };
        let bare = Who {
            key: [101; 32],
            hand: [101; 32],
            home: None,
            ..guest(1, 1)
        };
        assert!(out(&away) && out(&bare) && out(&guest(5, 1)) && out(&pilot(6, 1, T + 50)));
        // Her brother has long had one; and others live elsewhere.
        assert!(!out(&pilot(7, 1, T - 5000)) && !out(&guest(5, 2)) && !out(&pilot(8, 2, T + 60)));
        let nowhere = Who {
            home: None,
            ..guest(5, 1)
        };
        assert!(!out(&nowhere));
        assert_eq!(b.keeps_out(&eve, T + 600), None, "it is over");
        // For good, until she is let in again.
        b.add(&eve, FOR_GOOD, "", T).unwrap();
        let t = b.keeps_out(&eve, T + 1_000_000_000).unwrap();
        assert_eq!(t, "You have been banned from this zone.");
        let (_, all, _) = b.shown(T);
        assert_eq!((all.len(), all[0].until), (1, 0));
        assert_eq!(b.lift(all[0].number).unwrap(), "P1");
        assert!(b.lift(all[0].number).is_err() && b.keeps_out(&eve, T).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn who_cant_be_told_apart_is_only_kicked() {
        let b = Bans::default();
        let nobody = Who {
            name: "^Bob".into(),
            guest: true,
            ..Default::default()
        };
        assert!(b.add(&nobody, 0, "", T).is_ok());
        assert!(b
            .add(&nobody, 10, "", T)
            .unwrap_err()
            .contains("only be kicked"));
        assert_eq!(Who::home_of(Some(([127, 0, 0, 1], 5).into())), None);
        assert_eq!(Who::home_of(Some(([192, 168, 0, 4], 5).into())), None);
    }

    #[test]
    fn those_who_left_can_still_be_banned() {
        let b = Bans::default();
        b.left_now(pilot(1, 1, 5), T);
        b.left_now(pilot(2, 2, 5), T + 10);
        let (v, _, gone) = b.shown(T + 10);
        assert_eq!(
            gone.iter().map(|g| &g.name[..]).collect::<Vec<_>>(),
            ["P2", "P1"]
        );
        let w = b.who_left(gone[1].number).unwrap();
        b.add(&w, FOR_GOOD, "", T + 20).unwrap();
        assert!(b.keeps_out(&pilot(1, 9, 5), T + 30).is_some());
        b.is_here(&pilot(2, 2, 5));
        assert!(b.shown(T + 30).0 > v && b.shown(T + 30).2.len() == 1);
        assert!(b.shown(T + LATELY + 1).2.is_empty());
    }
}
