//! Engineering > Game mode builder (owner, 2026-12-10): pick a buildable
//! kind of mode (Base Duel for now) and a map, scan the map's regions,
//! fly the map with the mode running, and save the mode for that map.

pub mod draw;

use crate::arena_builder::maps::{self, MapFolder};
use crate::arena_builder::picker::SetRef;
use crate::arena_builder::Start;
use modes::bdscan::Scan;
use std::path::{Path, PathBuf};

/// The kinds of mode the builder makes.
pub const KINDS: [&str; 1] = ["Base Duel"];

/// How long the scan's bar shows (seconds).
pub const SCAN_TIME: f64 = 0.5;

/// Where the scan is.
#[derive(Clone, Debug, PartialEq)]
pub enum ScanState {
    NotYet,
    /// The bar is filling (the result is ready; it shows once the bar is
    /// full).
    Running {
        started: f64,
        result: Scan,
    },
    Done(Scan),
}

/// The Game mode builder's window.
pub struct ModeBuilder {
    pub kind: usize,
    /// Settings files (Built-in, then `conf\` folders), as the arena
    /// builder lists them; the chosen one is in force while flying.
    pub sets: Vec<SetRef>,
    pub set_folder: usize,
    pub set: Option<usize>,
    /// The three columns are showing (else the panel beside the map).
    pub choosing: bool,
    pub folders: Vec<MapFolder>,
    pub folder: usize,
    pub map: Option<usize>,
    pub scan: ScanState,
    pub status: Option<String>,
    /// Rows scrolled past: maps folders, maps, results, settings folders,
    /// settings files.
    pub scroll: [usize; 5],
    /// The name being typed for Save mode.
    pub naming: Option<String>,
    /// Exit asked "Leave without saving this mode?".
    pub leaving: bool,
    /// The scanned mode was saved.
    pub saved: bool,
}

impl ModeBuilder {
    /// The window, with the map folders of the program folder `base`.
    pub fn new(base: &Path) -> ModeBuilder {
        ModeBuilder {
            kind: 0,
            sets: crate::arena_builder::picker::load_sets(&base.join("conf")),
            set_folder: 0,
            set: None,
            choosing: true,
            folders: maps::folders(base),
            folder: 0,
            map: None,
            scan: ScanState::NotYet,
            status: None,
            scroll: [0; 5],
            naming: None,
            leaving: false,
            saved: false,
        }
    }

    /// The settings folders, in list order.
    pub fn set_folders(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for s in &self.sets {
            if !out.contains(&s.folder) {
                out.push(s.folder.clone());
            }
        }
        out
    }

    /// The settings files of the open settings folder (indices in `sets`).
    pub fn sets_in_folder(&self) -> Vec<usize> {
        let folders = self.set_folders();
        let Some(f) = folders.get(self.set_folder) else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter(|&i| self.sets[i].folder == *f)
            .collect()
    }

    /// Choose settings file `i` (flown with the next scan).
    pub fn choose_set(&mut self, i: usize) {
        if let Some(s) = self.sets.get(i) {
            crate::freeze_log::event(format_args!(
                "mode builder settings {}/{}",
                s.folder, s.name
            ));
            if let Some(f) = self.set_folders().iter().position(|f| *f == s.folder) {
                self.set_folder = f;
            }
            self.set = Some(i);
            self.status = None;
        }
    }

    /// Choose map `map` of folder `folder` (a new scan is needed).
    pub fn choose_map(&mut self, folder: usize, map: usize) {
        let Some(m) = self.folders.get(folder).and_then(|f| f.maps.get(map)) else {
            return;
        };
        if let Some(p) = &m.problem {
            self.status = Some(format!("{}: {p}", m.name));
            return;
        }
        crate::freeze_log::event(format_args!("mode builder map {}", m.file));
        self.folder = folder;
        self.map = Some(map);
        self.scan = ScanState::NotYet;
        self.saved = false;
        self.status = None;
        self.scroll[2] = 0;
    }

    /// The chosen map, if any.
    pub fn chosen(&self) -> Option<&maps::MapEntry> {
        self.folders.get(self.folder)?.maps.get(self.map?)
    }

    /// Start scanning the chosen map at time `now` (seconds).
    pub fn start_scan(&mut self, now: f64) {
        let (Some(m), Some(_)) = (self.chosen(), self.set) else {
            self.status = Some("Choose a settings file and a map first.".into());
            return;
        };
        let Ok(map) = sim::map::TileMap::from_lvl(&m.bytes) else {
            self.status = Some(format!("{}: This map can't be read.", m.name));
            return;
        };
        let result = modes::bdscan::scan(&map);
        crate::freeze_log::event(format_args!(
            "mode builder scan {}: {} bases, {} warnings",
            m.file,
            result.bases.len(),
            result.warnings.len()
        ));
        for w in &result.warnings {
            crate::freeze_log::event(format_args!("mode builder scan warning: {w}"));
        }
        self.scan = ScanState::Running {
            started: now,
            result,
        };
        self.saved = false;
        self.status = None;
        self.scroll[2] = 0;
    }

    /// The scan's progress, 0.0 to 1.0, at `now`.
    pub fn progress(&self, now: f64) -> f32 {
        match &self.scan {
            ScanState::NotYet => 0.0,
            ScanState::Running { started, .. } => {
                ((now - started) / SCAN_TIME).clamp(0.0, 1.0) as f32
            }
            ScanState::Done(_) => 1.0,
        }
    }

    /// Once the scan's bar is full: the arena to fly (the map, the
    /// built-in SVS settings, the scanned mode). Returned once.
    pub fn update(&mut self, now: f64) -> Option<Start> {
        let ScanState::Running { started, result } = &self.scan else {
            return None;
        };
        if now - started < SCAN_TIME {
            return None;
        }
        self.scan = ScanState::Done(result.clone());
        self.choosing = false;
        let m = self.chosen()?;
        let set = self.sets.get(self.set?)?;
        let name = self.default_name();
        Some(Start {
            mode_name: format!("{name}.mode"),
            mode_text: self.mode_text(&name)?,
            settings_name: set.file_name.clone(),
            settings_text: set.doc.text(),
            map_name: m.file.clone(),
            map: m.bytes.clone(),
            pack: None,
            graphics: None,
            from: [
                format!("{}/{}", set.folder, set.name),
                format!("{}/{}", self.folders[self.folder].name, m.name),
                name,
            ],
        })
    }

    /// "Base Duel - bdeg".
    pub fn default_name(&self) -> String {
        match self.chosen() {
            Some(m) => format!("{} - {}", KINDS[self.kind], m.name),
            None => KINDS[self.kind].to_owned(),
        }
    }

    /// The scanned mode's file text, named `name`.
    pub fn mode_text(&self, name: &str) -> Option<String> {
        let ScanState::Done(scan) = &self.scan else {
            return None;
        };
        let m = self.chosen()?;
        let rules = modes::baseduel::BaseDuelRules {
            map: m.file.clone(),
            map_size: m.bytes.len() as u64,
            map_check: modes::baseduel::crc32(&m.bytes),
            bases: scan.bases.clone(),
        };
        Some(modes::baseduel::mode_text(name, &rules))
    }

    /// Save the scanned mode as `name` in `library/modes` of `base`.
    pub fn save(&mut self, base: &Path, name: &str) -> Result<PathBuf, String> {
        let ScanState::Done(scan) = &self.scan else {
            return Err("Scan a map first.".into());
        };
        if scan.bases.is_empty() {
            return Err(NO_BASES.into());
        }
        let text = self.mode_text(name).ok_or("Scan a map first.")?;
        let file = crate::mode_editor::files::create(base, &text, name)?;
        crate::freeze_log::event(format_args!("mode builder saved {name}"));
        self.saved = true;
        self.status = Some(format!("Saved {name}."));
        Ok(file)
    }
}

/// What the builder says when a map has no Base Duel points.
pub const NO_BASES: &str = "No base duel warp-in/tag points found on this map.";

#[cfg(test)]
mod tests {
    use super::*;

    fn base(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-mb-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("maps/bd")).unwrap();
        std::fs::write(
            d.join("maps/bd/bdeg.lvl"),
            include_bytes!("../../../../testdata/bdeg/bdeg.lvl"),
        )
        .unwrap();
        d
    }

    fn pick(b: &mut ModeBuilder, folder: &str, map: &str) {
        pick_set(b, "Built-in", "SVS");
        let f = b.folders.iter().position(|f| f.name == folder).unwrap();
        let m = b.folders[f]
            .maps
            .iter()
            .position(|m| m.name == map)
            .unwrap();
        b.choose_map(f, m);
    }

    fn pick_set(b: &mut ModeBuilder, folder: &str, name: &str) {
        let i = b
            .sets
            .iter()
            .position(|s| s.folder == folder && s.name == name)
            .unwrap();
        b.choose_set(i);
    }

    #[test]
    fn flies_with_the_chosen_settings() {
        let d = base("set");
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        let text = "[Spawn]\nTeam0-X=512\nTeam0-Y=512\n";
        std::fs::write(d.join("conf/bd/bdeg.conf"), text).unwrap();
        let mut b = ModeBuilder::new(&d);
        assert!(b.set_folders().contains(&"bd".to_owned()));
        pick(&mut b, "bd", "bdeg");
        pick_set(&mut b, "bd", "bdeg");
        b.start_scan(0.0);
        let start = b.update(1.0).unwrap();
        assert_eq!(start.settings_name, "bdeg.conf");
        assert!(start.settings_text.contains("Team0-X=512"));
        assert!(!b.choosing, "the panel while flying");
    }

    #[test]
    fn scan_needs_settings_and_a_map() {
        let d = base("needs");
        let mut b = ModeBuilder::new(&d);
        assert!(b.choosing);
        let f = b.folders.iter().position(|f| f.name == "bd").unwrap();
        b.choose_map(f, 0);
        b.start_scan(0.0);
        assert_eq!(b.scan, ScanState::NotYet);
        assert_eq!(
            b.status.as_deref(),
            Some("Choose a settings file and a map first.")
        );
    }

    #[test]
    fn scan_then_fly_then_save() {
        let d = base("fly");
        let mut b = ModeBuilder::new(&d);
        assert_eq!(b.scan, ScanState::NotYet);
        pick(&mut b, "bd", "bdeg");
        b.start_scan(0.0);
        assert!(b.update(0.2).is_none());
        assert!((b.progress(0.25) - 0.5).abs() < 0.01);
        let start = b.update(0.6).expect("the arena to fly");
        assert_eq!(start.map_name, "bdeg.lvl");
        let m = modes::parse(&start.mode_text).unwrap();
        assert_eq!(m.name, "Base Duel - bdeg");
        let modes::ModeKind::BaseDuel(r) = &m.kind else {
            panic!("not Base Duel")
        };
        assert_eq!(r.bases.len(), 48);
        assert!(r.fits_map("bdeg.lvl", &start.map));
        assert!(b.update(0.7).is_none(), "only once");
        assert!(matches!(&b.scan, ScanState::Done(s) if s.bases.len() == 48));
        let file = b.save(&d, "BD test").unwrap();
        assert_eq!(file, d.join("library/modes/BD test.mode"));
        let saved = modes::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(saved.name, "BD test");
        assert_eq!(saved.kind, m.kind);
        assert!(b.saved);
        assert!(b
            .save(&d, "BD test")
            .unwrap_err()
            .contains("already exists"));
    }

    #[test]
    fn no_bases_cannot_be_saved() {
        let d = base("none");
        let mut b = ModeBuilder::new(&d);
        pick(&mut b, "Built-in", "svs");
        b.start_scan(0.0);
        assert!(b.update(1.0).is_some(), "the map can still be flown");
        assert!(matches!(&b.scan, ScanState::Done(s) if s.bases.is_empty()));
        assert_eq!(
            b.save(&d, "X").unwrap_err(),
            "No base duel warp-in/tag points found on this map."
        );
    }

    #[test]
    fn scanning_needs_a_map_and_a_new_map_needs_a_new_scan() {
        let d = base("map");
        let mut b = ModeBuilder::new(&d);
        b.start_scan(0.0);
        assert_eq!(b.scan, ScanState::NotYet);
        assert_eq!(
            b.status.as_deref(),
            Some("Choose a settings file and a map first.")
        );
        pick(&mut b, "bd", "bdeg");
        b.start_scan(0.0);
        b.update(1.0);
        pick(&mut b, "Built-in", "svs");
        assert_eq!(b.scan, ScanState::NotYet);
        assert!(b.save(&d, "Y").is_err());
    }
}
