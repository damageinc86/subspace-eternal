//! Who may change an arena's bots while people play (owner, 2026-12-25):
//! usually the owner alone, but some of the original's zones let everybody.

use crate::hosted::{hex, id_of};
use net::player::Id;

/// Pilots one arena's owner may choose.
pub const MOST_PILOTS: usize = 50;
/// In place of the id: nobody was asked yet.
const UNKNOWN: &str = "-";

/// Most bots others may bring an arena to, unless the owner says otherwise.
pub const MOST: u16 = 20;
/// The most he can say (what a beacon takes at all).
pub const MOST_EVER: u16 = crate::lan::orders::MOST_BOTS as u16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    /// The zone's owners.
    #[default]
    Staff,
    /// They, and pilots the owner named ([`Rule::pilots`]).
    Pilots,
    Everyone,
}

impl Who {
    pub fn word(self) -> &'static str {
        match self {
            Who::Staff => "staff",
            Who::Pilots => "pilots",
            Who::Everyone => "everyone",
        }
    }

    /// A word of a newer version gives nobody more than he should have.
    pub fn parse(s: &str) -> Who {
        match s.trim().to_ascii_lowercase().as_str() {
            "everyone" => Who::Everyone,
            "pilots" => Who::Pilots,
            _ => Who::Staff,
        }
    }

    /// As Zone Host shows it.
    pub fn label(self) -> &'static str {
        match self {
            Who::Staff => "Owner only",
            Who::Pilots => "Chosen pilots",
            Who::Everyone => "Everyone",
        }
    }
}

/// An arena's rule for changing its bots. The owners always may.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub who: Who,
    /// The names of the bot sets others may choose from.
    pub sets: Vec<String>,
    /// Chosen pilots: the name as the owner typed it, and who that is in
    /// this zone's pilot database. Without that it gives nobody anything: a
    /// name alone proves nothing.
    pub pilots: Vec<(String, Option<Id>)>,
    /// Others can't bring the arena to more bots than this.
    pub most: u16,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule {
            who: Who::Staff,
            sets: Vec::new(),
            pilots: Vec::new(),
            most: MOST,
        }
    }
}

impl Rule {
    /// As lines of a file, or a message.
    pub fn text(&self) -> String {
        let mut out = format!("who = {}\nmost = {}\n", self.who.word(), self.most);
        for s in &self.sets {
            out += &format!("allow = {s}\n");
        }
        for (name, id) in &self.pilots {
            let id = id.map_or(UNKNOWN.to_owned(), |i| hex(&i));
            out += &format!("pilot = {id} {name}\n");
        }
        out
    }

    /// Take line `key = value`; false: it isn't about this.
    pub fn line(&mut self, key: &str, value: &str) -> bool {
        match key {
            "who" => self.who = Who::parse(value),
            "most" => self.most = value.parse().map_or(MOST, |n: u16| n.clamp(1, MOST_EVER)),
            "allow" if self.sets.len() < crate::beacon::MOST_SETS => {
                if !self.allows(value) {
                    self.sets.push(value.to_owned());
                }
            }
            "allow" => {}
            "pilot" => {
                let (id, name) = value.split_once(' ').unwrap_or((UNKNOWN, value));
                let id = (id != UNKNOWN).then(|| id_of(id)).flatten();
                if !name.trim().is_empty() {
                    self.choose(name.trim(), id);
                }
            }
            _ => return false,
        }
        true
    }

    pub fn parse(text: &str) -> Rule {
        let mut r = Rule::default();
        for (k, v) in text.lines().filter_map(|l| l.split_once('=')) {
            r.line(k.trim(), v.trim());
        }
        r
    }

    /// One more pilot, or who he is.
    pub fn choose(&mut self, name: &str, id: Option<Id>) {
        let same = |p: &&mut (String, Option<Id>)| p.0.eq_ignore_ascii_case(name);
        if let Some(p) = self.pilots.iter_mut().find(same) {
            p.1 = id.or(p.1);
        } else if self.pilots.len() < MOST_PILOTS {
            self.pilots.push((name.to_owned(), id));
        }
    }

    /// Whether this pilot (none: he has no account) may change the bots.
    pub fn may(&self, pilot: Option<Id>) -> bool {
        match self.who {
            Who::Staff => false,
            Who::Everyone => true,
            Who::Pilots => pilot.is_some() && self.pilots.iter().any(|p| p.1 == pilot),
        }
    }

    pub fn allows(&self, set: &str) -> bool {
        self.sets.iter().any(|s| s.eq_ignore_ascii_case(set))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_survive_and_unknown_words_give_nothing() {
        let r = Rule {
            who: Who::Everyone,
            sets: vec!["SVS pub (8)".into(), "A = B".into()],
            pilots: vec![("Big = Dave".into(), Some([7; 32])), ("Eve".into(), None)],
            most: 35,
        };
        assert_eq!(Rule::parse(&r.text()), r);
        assert_eq!(Rule::parse(""), Rule::default());
        assert_eq!(Rule::parse("who = wizards\n").who, Who::Staff);
        let mut p = Rule {
            who: Who::Pilots,
            ..r.clone()
        };
        assert!(p.may(Some([7; 32])) && !p.may(Some([8; 32])) && !p.may(None));
        p.choose("EVE", Some([8; 32]));
        assert!(p.may(Some([8; 32])) && p.pilots.len() == 2);
        assert!(!Rule::parse("who = pilots\npilot = Dave").may(None));
        assert_eq!(Rule::parse("most = 60000").most, MOST_EVER);
        assert_eq!(Rule::parse("most = -3").most, MOST);
        assert!(r.allows("svs PUB (8)") && !r.allows("svs"));
    }
}
