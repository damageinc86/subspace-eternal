//! Whether a settings file can run a game mode: every `[Flag]` and
//! `[Periodic]` value is one the game can read (owner, 2026-12-09), and the
//! mode's requirements (`modes::compat`) hold.
//!
//! Kept for the arena builder (owner, 2026-12-09): matching game modes with
//! settings files happens there, not in the Game mode editor. Nothing in
//! the game calls this yet; the tests keep it working.
#![allow(dead_code)]

use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::info;
use modes::compat::requirements;
use modes::ModeKind;

/// The sections a game mode looks after.
pub const SECTIONS: [&str; 2] = ["Flag", "Periodic"];

/// A value as the game reads it (`sim::cfg::Cfg::number`): the leading
/// whole number; anything after it, such as a comment, is ignored.
pub fn number(text: &str) -> Option<i64> {
    let v = text.trim();
    let end = v
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && (c == '-' || c == '+'))))
        .map_or(v.len(), |(i, _)| i);
    v[..end].parse().ok()
}

/// The value the game uses for `key`: the file's, else the default for a
/// missing setting. `None` when the file holds something that isn't a
/// whole number.
pub fn value(doc: &ConfDoc, section: &str, key: &str) -> Option<i64> {
    let text = doc
        .get(section, key)
        .unwrap_or_else(|| info::default_value(section, key));
    number(text)
}

/// The file's text for `key`, or the default when the file lacks it.
fn text_of(doc: &ConfDoc, section: &str, key: &str) -> String {
    doc.get(section, key)
        .unwrap_or_else(|| info::default_value(section, key))
        .trim()
        .to_owned()
}

/// What the game can read for `key` (owner, 2026-12-09: any value the
/// game can read is acceptable).
fn game_limits(section: &str, key: &str) -> (i64, i64) {
    let (lo, hi) = info::value_limits(section, key);
    (lo as i64, hi as i64)
}

/// The keys of [`SECTIONS`] the file holds: (section, key, text).
fn file_values(doc: &ConfDoc) -> Vec<(&'static str, String, String)> {
    SECTIONS
        .iter()
        .flat_map(|s| doc.keys(s).into_iter().map(move |(k, v)| (*s, k, v)))
        .collect()
}

/// Why `doc` can't run `kind`, in plain words; empty when it can. Free
/// play takes every file.
pub fn problems(kind: &ModeKind, doc: &ConfDoc) -> Vec<String> {
    if *kind == ModeKind::None {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut not_numbers: Vec<String> = Vec::new();
    for (section, key, text) in file_values(doc) {
        let text = text.trim();
        let Some(v) = number(text) else {
            out.push(format!("{key} is \"{text}\", not a number"));
            not_numbers.push(format!("{section}:{key}").to_ascii_lowercase());
            continue;
        };
        let (lo, hi) = game_limits(section, &key);
        if v > hi {
            out.push(format!("{key} {v} is more than the game can read ({hi})"));
        } else if v < lo {
            out.push(format!("{key} {v} is less than the game can read ({lo})"));
        }
    }
    for r in requirements(kind) {
        if not_numbers.contains(&format!("{}:{}", r.section, r.key).to_ascii_lowercase()) {
            continue;
        }
        let v = value(doc, r.section, r.key).unwrap_or(0);
        if !r.allows(v) {
            out.push(r.reason(v));
        }
    }
    out
}

/// The first problem, with how many more there are.
pub fn summary(problems: &[String]) -> Option<String> {
    let first = problems.first()?;
    Some(match problems.len() {
        1 => first.clone(),
        n => format!("{first} (+{} more)", n - 1),
    })
}

/// A copy of `doc` that can run `kind`: only the failing values change
/// (bad ones to the default, then each to the nearest value the mode
/// accepts). Returns the copy and the changes ("FlagMode 2 -> 0").
pub fn make_compatible(kind: &ModeKind, doc: &ConfDoc) -> (ConfDoc, Vec<String>) {
    let mut out = doc.clone();
    let mut changes = Vec::new();
    let mut change = |out: &mut ConfDoc, section: &str, key: &str, new: i64| {
        let old = text_of(out, section, key);
        let new = new.to_string();
        if old != new || out.get(section, key).is_none() {
            out.set(section, key, &new);
            changes.push(format!("{key} {old} -> {new}"));
        }
    };
    if *kind == ModeKind::None {
        return (out, changes);
    }
    for (section, key, text) in file_values(doc) {
        let (lo, hi) = game_limits(section, &key);
        match number(&text) {
            Some(v) if (lo..=hi).contains(&v) => {}
            Some(v) => change(&mut out, section, &key, v.clamp(lo, hi)),
            None => {
                let d: i64 = info::default_value(section, &key).parse().unwrap_or(0);
                change(&mut out, section, &key, d.clamp(lo, hi));
            }
        }
    }
    for r in requirements(kind) {
        let v = value(&out, r.section, r.key).unwrap_or(0);
        if !r.allows(v) {
            change(&mut out, r.section, r.key, r.nearest(v));
        }
    }
    (out, changes)
}

/// The values the flag panel lets `key` take for `kind`: what the game
/// can read, narrowed by the mode's requirement.
pub fn limits(kind: &ModeKind, section: &str, key: &str) -> (i64, i64) {
    let (lo, hi) = game_limits(section, key);
    let req = requirements(kind)
        .into_iter()
        .find(|r| r.section.eq_ignore_ascii_case(section) && r.key.eq_ignore_ascii_case(key));
    match req.map(|r| r.need) {
        Some(modes::compat::Need::Equals(n)) => (n, n),
        Some(modes::compat::Need::AtLeast(n)) => (lo.max(n), hi),
        None => (lo, hi),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ship_editor::conf_doc::ConfDoc;
    use crate::ship_editor::sets::templates;
    use modes::{ModeKind, TurfRules};

    #[test]
    fn builtin_sets_match_their_modes() {
        let [svs, trench, ..] = templates().map(|(_, t)| ConfDoc::parse(t));
        assert!(problems(&ModeKind::Carry, &svs).is_empty());
        assert!(problems(&ModeKind::TurfFlags, &trench).is_empty());
        assert!(problems(&ModeKind::Turf(TurfRules::default()), &trench).is_empty());
        assert_eq!(
            summary(&problems(&ModeKind::Carry, &trench)).unwrap(),
            "FlagMode is 2, needs 0 (+2 more)"
        );
        assert_eq!(
            problems(&ModeKind::Warzone, &svs),
            ["FlagMode is 0, needs 1"]
        );
        assert_eq!(summary(&[]), None);
    }

    #[test]
    fn missing_and_bad_values() {
        let empty = ConfDoc::parse("[Warbird]\nTopSpeed=1000\n");
        assert!(
            problems(&ModeKind::None, &empty).is_empty(),
            "free play takes every file"
        );
        assert_eq!(
            problems(&ModeKind::Carry, &empty),
            [
                "MaxFlags is 0, needs 1 or more",
                "CarryFlags is 0, needs 1 or more"
            ]
        );
        let bad = ConfDoc::parse("[Flag]\nFlagMode=abc\nFlagReward=70000\n");
        assert!(problems(&ModeKind::None, &bad).is_empty());
        let p = problems(&ModeKind::Carry, &bad);
        assert_eq!(p[0], "FlagMode is \"abc\", not a number");
        assert_eq!(
            p[1],
            "FlagReward 70000 is more than the game can read (32767)"
        );
    }

    #[test]
    fn compatible_copy_changes_only_what_fails() {
        let [svs, trench, ..] = templates().map(|(_, t)| ConfDoc::parse(t));
        let (copy, changes) = make_compatible(&ModeKind::Carry, &trench);
        assert!(problems(&ModeKind::Carry, &copy).is_empty());
        assert_eq!(
            changes,
            ["FlagMode 2 -> 0", "MaxFlags 0 -> 1", "CarryFlags 0 -> 1"]
        );
        assert_eq!(
            copy.get("Flag", "FlagReward"),
            trench.get("Flag", "FlagReward")
        );
        assert_eq!(copy.text().lines().count(), trench.text().lines().count());
        let (same, none) = make_compatible(&ModeKind::Carry, &svs);
        assert!(none.is_empty() && same == svs);
        let (fixed, _) =
            make_compatible(&ModeKind::Carry, &ConfDoc::parse("[Flag]\nFlagMode=abc\n"));
        assert_eq!(fixed.get("Flag", "FlagMode"), Some("0"));
        assert!(problems(&ModeKind::Carry, &fixed).is_empty());
    }

    #[test]
    fn values_count_as_the_game_reads_them() {
        // Cfg::number reads the leading number and ignores the rest.
        let d = ConfDoc::parse("[Flag]\nFlagMode=0 ; carry\nMaxFlags=3x\nCarryFlags=+1\n");
        assert_eq!(value(&d, "Flag", "FlagMode"), Some(0));
        assert!(
            problems(&ModeKind::Carry, &d).is_empty(),
            "{:?}",
            problems(&ModeKind::Carry, &d)
        );
        let (same, changes) = make_compatible(&ModeKind::Carry, &d);
        assert!(changes.is_empty() && same == d);
        assert_eq!(number(" -12abc"), Some(-12));
        assert_eq!(number("abc"), None);
    }

    #[test]
    fn limits_combine_game_and_mode() {
        assert_eq!(limits(&ModeKind::Carry, "Flag", "FlagMode"), (0, 0));
        assert_eq!(limits(&ModeKind::Carry, "Flag", "MaxFlags"), (1, 32767));
        assert_eq!(limits(&ModeKind::TurfFlags, "Flag", "CarryFlags"), (0, 0));
        assert_eq!(limits(&ModeKind::None, "Flag", "FlagMode"), (-32768, 32767));
    }
}
