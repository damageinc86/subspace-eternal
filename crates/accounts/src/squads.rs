//! Squads (owner, 2026-12-26 and 27), with nobody in charge of them but their
//! owners. All that happens to a squad is a step in the story of the pilot
//! who does it ([`crate::story`]): so it reaches every directory, zone and
//! game with the pilots, and each works out alone who is in which squad.
//!
//! - A squad is named by the step that made it. Whoever has its `right` may
//!   change it: at first that step, then the step that gave it away.
//! - Its password opens a key; joining is signed with it. So everybody can
//!   check it, and nobody has to keep the password.
//! - A squad lasts as long as its owner is in it.
//!
//! Commands and words as in the original's billing servers (SSCB `squads.c`,
//! Sius `Protocol/Commands`).

use crate::book::{Deed, Hash};
use crate::pilot::{Account, Talk};
use crate::say::{Named, Say, Tell};
use crate::story::{not_numbered, Step, Story};
use net::msg::{R, W};
use net::player::{random, Id, Key};
use std::collections::{HashMap, HashSet};

/// Longest name (SSCB `SQUAD_NAME_LEN`), and password.
pub const LONGEST: usize = 23;
pub const LONGEST_PASSWORD: usize = 31;
/// Members told to one who asks.
const TOLD: usize = 500;

pub type Salt = [u8; 16];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SquadDeed {
    /// A new one, and he is in it. `gate`: the key its password opens.
    Create {
        name: String,
        salt: Salt,
        gate: Id,
    },
    /// Signed with that key too.
    Join {
        squad: Hash,
        gate: Id,
    },
    Leave,
    /// The rest only its owner can do. `right`: what makes him that.
    Password {
        squad: Hash,
        right: Hash,
        salt: Salt,
        gate: Id,
    },
    /// `join`: the step he came in with.
    Kick {
        squad: Hash,
        right: Hash,
        pilot: Id,
        join: Hash,
    },
    Grant {
        squad: Hash,
        right: Hash,
        to: Id,
    },
}

impl SquadDeed {
    pub(crate) fn write(&self, w: W) -> W {
        match self {
            SquadDeed::Create { name, salt, gate } => w.u8(1).text(name).raw(salt).raw(gate),
            SquadDeed::Join { squad, gate } => w.u8(2).raw(squad).raw(gate),
            SquadDeed::Leave => w.u8(3),
            SquadDeed::Password {
                squad,
                right,
                salt,
                gate,
            } => (w.u8(4).raw(squad).raw(right)).raw(salt).raw(gate),
            SquadDeed::Kick {
                squad,
                right,
                pilot,
                join,
            } => (w.u8(5).raw(squad).raw(right)).raw(pilot).raw(join),
            SquadDeed::Grant { squad, right, to } => w.u8(6).raw(squad).raw(right).raw(to),
        }
    }

    pub(crate) fn read(r: &mut R) -> Option<SquadDeed> {
        Some(match r.u8()? {
            1 => SquadDeed::Create {
                name: r.text(LONGEST)?,
                salt: r.take()?,
                gate: r.take()?,
            },
            2 => SquadDeed::Join {
                squad: r.take()?,
                gate: r.take()?,
            },
            3 => SquadDeed::Leave,
            4 => SquadDeed::Password {
                squad: r.take()?,
                right: r.take()?,
                salt: r.take()?,
                gate: r.take()?,
            },
            5 => SquadDeed::Kick {
                squad: r.take()?,
                right: r.take()?,
                pilot: r.take()?,
                join: r.take()?,
            },
            6 => SquadDeed::Grant {
                squad: r.take()?,
                right: r.take()?,
                to: r.take()?,
            },
            _ => return None,
        })
    }

    fn squad(&self) -> Option<&Hash> {
        match self {
            SquadDeed::Join { squad, .. }
            | SquadDeed::Password { squad, .. }
            | SquadDeed::Kick { squad, .. }
            | SquadDeed::Grant { squad, .. } => Some(squad),
            _ => None,
        }
    }
}

/// The squad a pilot is in, as his own story has it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Membership {
    pub squad: Hash,
    /// The step he came in with, and the key he used; none: he made it.
    pub step: Hash,
    pub gate: Option<Id>,
}

pub fn good_name(name: &str) -> Result<(), &'static str> {
    if name.is_empty() {
        return Err("A squad needs a name.");
    }
    if name.len() > LONGEST {
        return Err("Squad names have 23 letters at most.");
    }
    let good = |b: u8| (b' '..=b'~').contains(&b) && !b":,;".contains(&b);
    if !name.bytes().all(good) || name.starts_with(['#', '^']) {
        return Err(
            "A squad's name has letters, digits and signs, but no colon, comma or semicolon, and no # \
             or ^ in front.",
        );
    }
    if name.trim() != name || name.contains("  ") {
        return Err("A name can't have spaces around it, or two in a row.");
    }
    not_numbered(name)
}

/// One that exists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Squad {
    pub id: Hash,
    pub name: String,
    pub owner: Id,
    /// Whoever ever owned it, the one who made it first.
    pub owners: Vec<Id>,
    pub right: Hash,
    pub salt: Salt,
    pub gate: Id,
    /// With the step each came in with.
    pub members: HashMap<Id, Hash>,
}

/// All squads of the pilots known here.
#[derive(Debug, Default)]
pub struct Squads {
    all: HashMap<Hash, Squad>,
    /// Who made each.
    made: HashMap<Hash, Id>,
    /// Who says he is in it.
    say: HashMap<Hash, HashSet<Id>>,
    /// Those each pilot's story speaks of.
    touched: HashMap<Id, HashSet<Hash>>,
    /// In the order they were first known here.
    names: HashMap<String, Vec<Hash>>,
}

fn low(n: &str) -> String {
    n.to_ascii_lowercase()
}

fn deeds(s: &Story) -> impl Iterator<Item = (&Step, &SquadDeed)> {
    s.steps().iter().filter_map(|s| match &s.signed.deed {
        Deed::Squad(d) => Some((s, d)),
        _ => None,
    })
}

impl Squads {
    /// Something changed in this pilot's story.
    pub(crate) fn follow<'a>(&mut self, id: &Id, story: impl Fn(&Id) -> Option<&'a Story>) {
        let Some(s) = story(id) else { return };
        let mut now = HashSet::new();
        for (step, d) in deeds(s) {
            if let SquadDeed::Create { name, .. } = d {
                let squad = step.link();
                self.made.insert(squad, *id);
                let all = self.names.entry(low(name)).or_default();
                if !all.contains(&squad) {
                    all.push(squad);
                }
                now.insert(squad);
            }
            now.extend(d.squad());
        }
        if now.is_empty() && !self.touched.contains_key(id) {
            return;
        }
        let was = self.touched.insert(*id, now.clone()).unwrap_or_default();
        let is = s.face().squad.as_ref().map(|m| m.squad);
        for q in was.union(&now) {
            let all = self.say.entry(*q).or_default();
            if is == Some(*q) {
                all.insert(*id);
            } else {
                all.remove(id);
            }
            match self.work_out(q, &story) {
                Some(x) => {
                    self.all.insert(*q, x);
                }
                None => {
                    self.all.remove(q);
                }
            }
        }
    }

    /// How a squad is by the stories of its owners and members. The same
    /// wherever the same stories are known.
    fn work_out<'a>(&self, q: &Hash, story: &impl Fn(&Id) -> Option<&'a Story>) -> Option<Squad> {
        let mut owner = *self.made.get(q)?;
        let mut right = *q;
        let mut owners = vec![owner];
        let mut begun = false;
        let (mut name, mut gates) = (String::new(), Vec::<(Salt, Id)>::new());
        let mut kicked = HashSet::new();
        // (Who was kicked needs the password of then, or the next one if it was
        // changed after that: he knows the old one.)
        let mut from = HashMap::<Id, usize>::new();
        let mut lately = Vec::new();
        // (Given away so often at most.)
        for _ in 0..200 {
            let mut next = None;
            for (step, d) in deeds(story(&owner)?) {
                match d {
                    SquadDeed::Create {
                        name: n,
                        salt,
                        gate,
                    } if !begun && step.link() == *q => {
                        name.clone_from(n);
                        gates.push((*salt, *gate));
                        begun = true;
                    }
                    _ if !begun => {}
                    SquadDeed::Password {
                        right: r,
                        salt,
                        gate,
                        ..
                    } if *r == right => {
                        gates.push((*salt, *gate));
                        let last = gates.len() - 1;
                        from.extend(lately.drain(..).map(|p| (p, last)));
                    }
                    SquadDeed::Kick {
                        right: r,
                        pilot,
                        join,
                        ..
                    } if *r == right => {
                        kicked.insert(*join);
                        from.insert(*pilot, gates.len() - 1);
                        lately.push(*pilot);
                    }
                    SquadDeed::Grant { right: r, to, .. } if *r == right => {
                        next = Some((*to, step.link()));
                        break;
                    }
                    _ => {}
                }
            }
            match next {
                Some(n) => {
                    (owner, right) = n;
                    if !owners.contains(&owner) {
                        owners.push(owner);
                    }
                }
                None => break,
            }
        }
        let (salt, gate) = *gates.last()?;
        let is_in = |p: &Id| {
            let m = story(p)?.face().squad.as_ref()?;
            let good = match &m.gate {
                _ if *p == owner => true,
                _ if kicked.contains(&m.step) => false,
                None => true,
                Some(g) => {
                    let least = from.get(p).copied().unwrap_or(0);
                    gates[least..].iter().any(|x| x.1 == *g)
                }
            };
            (m.squad == *q && good).then_some((*p, m.step))
        };
        let members: HashMap<Id, Hash> = self.say.get(q)?.iter().filter_map(is_in).collect();
        members.contains_key(&owner).then_some(Squad {
            id: *q,
            name,
            owner,
            owners,
            right,
            salt,
            gate,
            members,
        })
    }

    pub fn get(&self, id: &Hash) -> Option<&Squad> {
        self.all.get(id)
    }

    fn called(&self, name: &str) -> impl Iterator<Item = &Squad> {
        let all = self.names.get(&low(name)).into_iter().flatten();
        all.filter_map(|q| self.all.get(q))
    }

    /// By its name here; also "Aces~2".
    pub fn named(&self, name: &str) -> Option<&Squad> {
        let (n, i) = match name.rsplit_once('~') {
            Some((n, i)) => match i.parse::<usize>() {
                Ok(i) if i > 1 => (n, i),
                _ => (name, 1),
            },
            None => (name, 1),
        };
        self.called(n).nth(i - 1)
    }

    /// How it is called here: another of its name may have been known first.
    pub fn shown(&self, s: &Squad) -> String {
        match self.called(&s.name).position(|x| x.id == s.id) {
            None | Some(0) => s.name.clone(),
            Some(n) => format!("{}~{}", s.name, n + 1),
        }
    }

    pub fn of(&self, pilot: &Id, story: Option<&Story>) -> Option<&Squad> {
        let q = story?.face().squad.as_ref()?.squad;
        self.get(&q).filter(|s| s.members.contains_key(pilot))
    }

    /// Whether this pilot may do that now. (Whoever comes later to the same
    /// stories comes to the same end anyway: this is to tell him why.)
    pub fn may(&self, pilot: &Id, story: &Story, d: &SquadDeed) -> Result<(), String> {
        let his = self.of(pilot, Some(story));
        let owns = |right: &Hash| match his {
            Some(s) if s.owner == *pilot && s.right == *right => Ok(s),
            Some(_) => Err(NOT_OWNER),
            None => Err(NO_SQUAD),
        };
        match d {
            SquadDeed::Create { name, .. } => {
                good_name(name)?;
                if his.is_some() {
                    return Err(IN_ONE.into());
                }
                if self.named(name).is_some() {
                    return Err("Sorry, this squad already exists.".into());
                }
            }
            SquadDeed::Join { squad, gate } => {
                let s = self.get(squad).ok_or(UNKNOWN)?;
                if his.is_some_and(|h| h.id == s.id) {
                    return Err("You are already in that squad.".into());
                }
                if his.is_some_and(|h| h.owner == *pilot) {
                    return Err(OWNER_STAYS.into());
                }
                if s.gate != *gate {
                    return Err(WRONG.into());
                }
            }
            SquadDeed::Leave => {
                his.ok_or(NO_SQUAD)?;
            }
            SquadDeed::Password { right, .. } => drop(owns(right)?),
            SquadDeed::Kick {
                right, pilot, join, ..
            } => {
                let s = owns(right)?;
                if s.members.get(pilot) != Some(join) || *pilot == s.owner {
                    return Err(NOT_ON_IT.into());
                }
            }
            SquadDeed::Grant { right, to, .. } => {
                if !owns(right)?.members.contains_key(to) {
                    return Err(NOT_ON_IT.into());
                }
            }
        }
        Ok(())
    }
}

const NOT_OWNER: &str = "You do not own this squad.";
const NO_SQUAD: &str = "You are not on a squad.";
const IN_ONE: &str = "You are already in a squad. ?squadleave leaves it.";
const UNKNOWN: &str = "This squad does not exist.";
const WRONG: &str = "Invalid password for the specified squad.";
const NOT_ON_IT: &str = "This player is not on your squad.";
const OWNER_STAYS: &str =
    "Unable to remove you from squad. Consider transferring ownership to someone else (?squadgrant \
     NAME), or dissolving this squad (?squaddissolve).";

/// A squad, for somebody who asks.
#[derive(Clone, PartialEq, Eq)]
pub struct Told {
    pub id: Hash,
    /// As it is called there.
    pub name: String,
    pub owner: Id,
    pub right: Hash,
    pub salt: Salt,
    pub gate: Id,
    /// How many there are; and of so many the name and the step they came
    /// in with, the owner first.
    pub count: u32,
    pub members: Vec<(Id, String, Hash)>,
}

impl Told {
    pub(crate) fn write(&self, w: W) -> W {
        let w = w.raw(&self.id).text(&self.name).raw(&self.owner);
        let w = (w.raw(&self.right).raw(&self.salt).raw(&self.gate)).u32(self.count);
        w.list(&self.members, |w, (i, n, j)| w.raw(i).text(n).raw(j))
    }

    pub(crate) fn read(r: &mut R) -> Option<Told> {
        let plain = |t: String| net::directory::plain(&t, 64);
        Some(Told {
            id: r.take()?,
            name: plain(r.text(64)?),
            owner: r.take()?,
            right: r.take()?,
            salt: r.take()?,
            gate: r.take()?,
            count: r.u32()?,
            members: r.list(|r| Some((r.take()?, plain(r.text(64)?), r.take()?)))?,
        })
    }
}

impl crate::people::People {
    /// `first`: he is among those told, if he is in it.
    pub fn squad_told(&self, s: &Squad, first: &Id) -> Told {
        let mut members: Vec<_> = (s.members.iter())
            .filter_map(|(id, j)| Some((*id, self.shown(id)?, *j)))
            .collect();
        members.sort_by_key(|m| (m.0 != s.owner, m.0 != *first, low(&m.1)));
        members.truncate(TOLD);
        Told {
            id: s.id,
            name: self.squads.shown(s),
            owner: s.owner,
            right: s.right,
            salt: s.salt,
            gate: s.gate,
            count: s.members.len() as u32,
            members,
        }
    }

    /// The squad this pilot is in.
    pub fn squad_of(&self, id: &Id) -> Option<&Squad> {
        self.squads.of(id, self.story(id))
    }

    pub fn squad_name(&self, id: &Id) -> Option<String> {
        self.squad_of(id).map(|s| self.squads.shown(s))
    }
}

/// What this password opens. ("none": SSCB's word for no password.)
fn gate(salt: &Salt, password: &str) -> Result<Key, String> {
    let p = match password.trim() {
        p if p.eq_ignore_ascii_case("none") => "",
        p => p,
    };
    crate::lock::gate(salt, p)
}

fn new_gate(password: &str) -> Result<(Salt, Id), String> {
    if password.trim().len() > LONGEST_PASSWORD {
        return Err("Password is too long.".into());
    }
    let salt: Salt = random()?[..16].try_into().expect("16 of 32");
    Ok((salt, gate(&salt, password)?.id()))
}

fn ask(t: &mut Talk, of: Option<Id>, name: &str) -> Result<Option<Told>, String> {
    let name = name.trim().trim_start_matches('#').to_owned();
    match t.ask(&Say::Squad { of, name })? {
        Tell::Squad(s) => Ok(s.map(|s| *s)),
        _ => Err("The directory answered something else.".into()),
    }
}

fn pilot(t: &mut Talk, name: &str) -> Result<Named, String> {
    let all = t.who(name)?;
    (all.into_iter().next()).ok_or_else(|| "Unknown player".into())
}

/// `?squadjoin=The Aces:pw`: what is behind the command.
fn rest(line: &str) -> &str {
    let line = line.trim();
    let end = line.find(['=', ' ']).unwrap_or(line.len());
    line[end..].trim_start_matches(['=', ' ']).trim()
}

/// Whether [`command`] knows this one.
pub fn is_command(word: &str) -> bool {
    let all = [
        "", "create", "join", "leave", "list", "kick", "password", "grant", "owner", "dissolve",
    ];
    word.strip_prefix("?squad")
        .is_some_and(|w| all.contains(&w))
}

/// Whether this one changes something (the others only ask).
pub fn changes(line: &str) -> bool {
    let word = line.trim().split(['=', ' ']).next().unwrap_or("");
    let word = word.to_ascii_lowercase();
    is_command(&word) && !matches!(&word[..], "?squad" | "?squadlist" | "?squadowner")
}

/// All `?squad…` commands; what to tell him. (It waits for the directory: not
/// on the drawing thread.) Nobody ever sees the password but he.
pub fn command(a: &mut Account, t: &mut Talk, line: &str) -> Result<String, String> {
    let word = line.trim().split(['=', ' ']).next().unwrap_or("");
    let what = word.to_ascii_lowercase();
    let what = what.strip_prefix("?squad").unwrap_or("").to_owned();
    let arg = rest(line);
    let how = |t: &str| Err(format!("Type ?squad{what}{t}"));
    let me = a.id;
    match (&what[..], arg) {
        ("", "") => {
            return Ok(match ask(t, Some(me), "")? {
                Some(s) => format!("Squad: {}", s.name),
                None => "You are not currently on any squad.".into(),
            });
        }
        ("", name) => {
            let who = pilot(t, name)?;
            return Ok(match ask(t, Some(who.id), "")? {
                Some(s) => format!("Squad: {}", s.name),
                None => "This player is not on any squads.".into(),
            });
        }
        ("owner", "") => return how(" SQUADNAME"),
        ("owner", name) => {
            let s = ask(t, None, name)?.ok_or(UNKNOWN)?;
            let o = s.members.iter().find(|m| m.0 == s.owner);
            return Ok(format!("Owner is {}", o.map_or("?", |o| &o.1)));
        }
        ("create" | "join", _) if !arg.contains(':') => return how("=NAME:PASSWORD"),
        ("password", "") => return how("=PASSWORD"),
        ("kick" | "grant", "") => return how("=PLAYER"),
        _ => {}
    }
    // (What happened elsewhere first: his next step follows on it.)
    a.refresh(t)?;
    if let "create" | "join" = &what[..] {
        let (name, password) = arg.split_once(':').unwrap_or_default();
        let name = name.trim();
        if what == "create" {
            good_name(name)?;
            let (salt, gate) = new_gate(password)?;
            let name = name.to_owned();
            a.do_squad(t, SquadDeed::Create { name, salt, gate }, None)?;
            return Ok("Squad successfully created.".into());
        }
        let s = ask(t, None, name)?.ok_or(UNKNOWN)?;
        let k = gate(&s.salt, password)?;
        if k.id() != s.gate {
            return Err(WRONG.into());
        }
        let d = SquadDeed::Join {
            squad: s.id,
            gate: s.gate,
        };
        a.do_squad(t, d, Some(&k))?;
        return Ok("Your squad has been successfully changed.".into());
    }
    let s = ask(t, Some(me), "")?.ok_or(NO_SQUAD)?;
    let (squad, right) = (s.id, s.right);
    let owner = s.owner == me;
    let member = |name: &str| {
        let is = |m: &&(Id, String, Hash)| m.1.eq_ignore_ascii_case(name);
        s.members.iter().find(is).map(|m| (m.0, m.2))
    };
    if !owner && !matches!(&what[..], "leave" | "list") {
        return Err(NOT_OWNER.into());
    }
    let (d, said) = match &what[..] {
        "list" => {
            let mut all = String::from("Members: ");
            for (i, m) in s.members.iter().enumerate() {
                let comma = if i > 0 { ", " } else { "" };
                all += &format!("{comma}{}", m.1);
            }
            if s.count as usize > s.members.len() {
                all += &format!(" and {} more", s.count as usize - s.members.len());
            }
            return Ok(all);
        }
        "leave" if owner && s.count > 1 => return Err(OWNER_STAYS.into()),
        "leave" => (SquadDeed::Leave, "Left squad.".to_owned()),
        "dissolve" => (SquadDeed::Leave, "Squad dissolved.".to_owned()),
        "password" => {
            let (salt, gate) = new_gate(arg)?;
            let d = SquadDeed::Password {
                squad,
                right,
                salt,
                gate,
            };
            (d, "Squad password successfully changed.".to_owned())
        }
        _ => {
            // (One of very many may not have been told.)
            let who = match member(arg) {
                Some(m) => Some(m),
                None => {
                    let id = pilot(t, arg)?.id;
                    let his = ask(t, Some(id), "")?.filter(|x| x.id == squad);
                    his.and_then(|x| x.members.iter().find(|m| m.0 == id).map(|m| (m.0, m.2)))
                }
            };
            let (pilot, join) = who.filter(|w| w.0 != me).ok_or(NOT_ON_IT)?;
            match &what[..] {
                "kick" => {
                    let d = SquadDeed::Kick {
                        squad,
                        right,
                        pilot,
                        join,
                    };
                    (d, format!("{arg} has been kicked from your squad."))
                }
                _ => {
                    let d = SquadDeed::Grant {
                        squad,
                        right,
                        to: pilot,
                    };
                    let t = format!("Ownership of the squad has been granted to {arg}.");
                    (d, t)
                }
            }
        }
    };
    a.do_squad(t, d, None)?;
    Ok(said)
}

#[cfg(test)]
mod tests;
