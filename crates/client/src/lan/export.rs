//! Deployment > Export beacon (owner, 2026-12-25): a zone as one file, which
//! the Zone Host program serves on the internet.

use super::dialog::Dialog;
use super::{Lan, Next, BUILT_IN};
use crate::freeze_log::event;
use crate::hangar::panels::Row;
use bots::set::{write_set, BotSet};
use std::path::{Path, PathBuf};
use zones::beacon;

/// A zone about to be exported.
pub struct Export {
    key: String,
    /// The player's own bot sets, and whether each goes along.
    sets: Vec<(BotSet, bool)>,
}

/// The bot sets this player made or changed: everybody has the others.
fn own_sets(base: &Path) -> Vec<BotSet> {
    let built_in = bots::set::builtin_sets();
    let same = |a: &BotSet| built_in.iter().any(|b| write_set(a) == write_set(b));
    let (all, _) = crate::bot_files::library_in(&base.join("bots"));
    all.into_iter().filter(|s| !same(s)).collect()
}

/// Write a new file whole or not at all.
fn save(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_extension("part");
    std::fs::write(&part, bytes)?;
    std::fs::rename(&part, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&part);
    })
}

/// Show `path` in the computer's own file window.
pub fn show_folder(path: &Path) {
    let dir = path.parent().unwrap_or(path);
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    if let Err(e) = std::process::Command::new(program).arg(dir).spawn() {
        event(format_args!("ERROR {program} can't show the folder: {e}"));
    }
}

impl Lan {
    /// The lines of "Export beacon"'s second window.
    pub(super) fn export_rows(&self) -> Vec<Row> {
        let Some(e) = &self.export else {
            return Vec::new();
        };
        let mark = |on: bool| if on { "x" } else { " " };
        (e.sets.iter())
            .map(|(s, on)| Row::on(format!("[{}] {}", mark(*on), s.name)))
            .chain([Row::on("Export now".into())])
            .collect()
    }

    /// A zone was chosen: which own bot sets go along?
    pub fn choose_export(&mut self, line: usize) -> Option<Next> {
        let own = self.own_crates.get(line).cloned();
        let built_in = || BUILT_IN.get(line.checked_sub(self.own_crates.len())?);
        let key = own.or_else(|| Some(built_in()?.0.to_owned()))?;
        let sets: Vec<_> = (own_sets(&self.base).into_iter())
            .map(|s| (s, false))
            .collect();
        let ask = !sets.is_empty();
        self.export = Some(Export { key, sets });
        if ask {
            return Some(Next::ExportSets);
        }
        self.export_now(false);
        None
    }

    /// A line of the second window: a set, or "Export now".
    pub fn choose_export_set(&mut self, line: usize) {
        let Some(e) = &mut self.export else { return };
        match e.sets.get_mut(line) {
            Some((_, on)) => *on = !*on,
            None => self.export_now(false),
        }
    }

    pub(super) fn export_now(&mut self, overwrite: bool) {
        let Some(e) = &self.export else { return };
        let made = (|| -> Result<PathBuf, Option<String>> {
            let sets: Vec<BotSet> = (e.sets.iter())
                .filter(|s| s.1)
                .map(|s| s.0.clone())
                .collect();
            let bytes = beacon::export(&self.base, &e.key, &sets).map_err(Some)?;
            let name = beacon::read(&bytes).map_err(Some)?.name;
            let path = (self.base.join(beacon::FOLDER)).join(beacon::file_name(&name));
            if path.exists() && !overwrite {
                return Err(None);
            }
            save(&path, &bytes).map_err(|e| Some(e.to_string()))?;
            event(format_args!(
                "beacon exported: {} ({} bytes, {} bot sets)",
                path.display(),
                bytes.len(),
                sets.len()
            ));
            Ok(path)
        })();
        self.new_files = true;
        self.dialog = Some(match made {
            Ok(path) => Dialog::Exported { path },
            Err(None) => Dialog::OverwriteBeacon,
            Err(Some(why)) => {
                event(format_args!("ERROR beacon not exported: {why}"));
                let why = why.trim_end_matches('.');
                Dialog::note(
                    "Export beacon",
                    &format!("The beacon couldn't be exported: {why}."),
                )
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::super::dialog::Answer;
    use super::*;
    use sim::settings::ShipKind;
    use zones::lan::testzone;

    fn lan(name: &str) -> (Lan, PathBuf) {
        let base = testzone::folder(name);
        testzone::build(&base);
        let mut l = Lan::with_dir(&base, base.join("lan"));
        l.lists(vec!["Warzone Night".into()]);
        (l, base)
    }

    fn answer(l: &mut Lan, a: Answer) {
        assert_eq!(l.answered(a, ShipKind::Warbird), None);
    }

    #[test]
    fn a_zone_becomes_a_file_and_is_not_overwritten_unasked() {
        let (mut l, base) = lan("export");
        let file = base.join("public beacons/Warzone Night.beacon");
        assert_eq!(l.choose_export(0), None, "no own bot sets: at once");
        assert!(matches!(&l.dialog, Some(Dialog::Exported { path }) if *path == file));
        assert_eq!(
            beacon::read(&std::fs::read(&file).unwrap()).unwrap().name,
            "Warzone Night"
        );
        answer(&mut l, Answer::No);
        // Again: it asks.
        std::fs::write(&file, b"mine").unwrap();
        l.choose_export(0);
        assert_eq!(l.dialog, Some(Dialog::OverwriteBeacon));
        answer(&mut l, Answer::No);
        assert_eq!(std::fs::read(&file).unwrap(), b"mine");
        l.choose_export(0);
        answer(&mut l, Answer::Yes);
        assert!(matches!(l.dialog, Some(Dialog::Exported { .. })));
        assert!(beacon::read(&std::fs::read(&file).unwrap()).is_ok());
        // The built-in zones follow the own ones; nothing lies beyond.
        l.dialog = None;
        l.choose_export(1);
        assert!(base.join("public beacons/SVS.beacon").is_file());
        l.dialog = None;
        assert_eq!(l.choose_export(1 + BUILT_IN.len()), None);
        assert_eq!(l.dialog, None);
    }

    #[test]
    fn own_bot_sets_go_along_when_ticked() {
        let (mut l, base) = lan("export-sets");
        for name in ["Aces", "Rookies"] {
            let mut s = bots::set::builtin_sets()[0].clone();
            s.name = name.into();
            crate::bot_files::save_set_in(&base.join("bots"), &s).unwrap();
        }
        assert_eq!(l.choose_export(0), Some(Next::ExportSets));
        let rows =
            |l: &Lan| -> Vec<String> { l.export_rows().into_iter().map(|r| r.text).collect() };
        assert_eq!(rows(&l), ["[ ] Aces", "[ ] Rookies", "Export now"]);
        l.choose_export_set(1);
        assert_eq!(rows(&l)[1], "[x] Rookies");
        l.choose_export_set(2);
        let bytes = std::fs::read(base.join("public beacons/Warzone Night.beacon")).unwrap();
        let b = beacon::read(&bytes).unwrap();
        assert_eq!(b.sets.len(), 1);
        assert_eq!(b.sets[0].name, "Rookies");
    }

    #[test]
    fn a_broken_zone_says_why() {
        let (mut l, base) = lan("export-broken");
        std::fs::write(base.join("crates/Warzone Night.crate"), b"junk").unwrap();
        l.choose_export(0);
        assert!(matches!(&l.dialog, Some(Dialog::Note { text, .. }) if text.contains("couldn't")));
        assert!(!base.join("public beacons").exists());
    }
}
