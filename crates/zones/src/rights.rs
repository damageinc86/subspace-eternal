//! Who may change an arena's bots while people play (owner, 2026-12-25):
//! usually the owner alone, but some of the original's zones let everybody.

/// Most bots others may bring an arena to, unless the owner says otherwise.
pub const MOST: u16 = 20;
/// The most he can say (what a beacon takes at all).
pub const MOST_EVER: u16 = crate::lan::orders::MOST_BOTS as u16;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    /// The zone's owners.
    #[default]
    Staff,
    Everyone,
}

impl Who {
    pub fn word(self) -> &'static str {
        match self {
            Who::Staff => "staff",
            Who::Everyone => "everyone",
        }
    }

    /// A word of a newer version gives nobody more than he should have.
    pub fn parse(s: &str) -> Who {
        match s.trim().to_ascii_lowercase().as_str() {
            "everyone" => Who::Everyone,
            _ => Who::Staff,
        }
    }

    /// As Zone Host shows it.
    pub fn label(self) -> &'static str {
        match self {
            Who::Staff => "Owner only",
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
    /// Others can't bring the arena to more bots than this.
    pub most: u16,
}

impl Default for Rule {
    fn default() -> Rule {
        Rule {
            who: Who::Staff,
            sets: Vec::new(),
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
            most: 35,
        };
        assert_eq!(Rule::parse(&r.text()), r);
        assert_eq!(Rule::parse(""), Rule::default());
        assert_eq!(Rule::parse("who = pilots\n").who, Who::Staff);
        assert_eq!(Rule::parse("most = 60000").most, MOST_EVER);
        assert_eq!(Rule::parse("most = -3").most, MOST);
        assert!(r.allows("svs PUB (8)") && !r.allows("svs"));
    }
}
