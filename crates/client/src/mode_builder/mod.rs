//! Engineering > Game mode builder (owner, 2026-12-10): pick a buildable
//! kind of mode (Base Duel for now) and a map, scan the map's regions,
//! fly the map with the mode running, and save the mode for that map.

pub mod draw;
pub(crate) mod graphics;

use crate::arena_builder::maps::{self, MapFolder};
use crate::arena_builder::picker::SetRef;
use crate::arena_builder::Start;
use modes::bdscan::Scan;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The kinds of mode the builder makes.
pub const KINDS: [&str; 1] = ["Base Duel"];

const BASE_DUEL: usize = 0;
const SCAN_ANIMATION_TIME: Duration = Duration::from_millis(650);

/// The Game mode builder's window.
pub struct ModeBuilder {
    base: PathBuf,
    graphics: Option<graphics::Browser>,
    warp_in_asset: Option<graphics::Asset>,
    warp_in_tiles: BTreeSet<(i64, i64)>,
    warp_in_graphic: Option<graphics::Graphic>,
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
    pub scan: Option<Scan>,
    scan_animation_started: Option<Instant>,
    pub preview_declined: bool,
    preview_requested: bool,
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
            base: base.to_owned(),
            graphics: None,
            warp_in_asset: None,
            warp_in_tiles: BTreeSet::new(),
            warp_in_graphic: None,
            kind: BASE_DUEL,
            sets: crate::arena_builder::picker::load_sets(&base.join("conf")),
            set_folder: 0,
            set: None,
            choosing: true,
            folders: maps::folders(base),
            folder: 0,
            map: None,
            scan: None,
            scan_animation_started: None,
            preview_declined: false,
            preview_requested: false,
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

    /// Choose the settings file used when flying the preview.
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

    pub fn choose_folder(&mut self, folder: usize) {
        if self.folder != folder && folder < self.folders.len() {
            self.folder = folder;
            self.map = None;
            self.scroll[1] = 0;
            self.clear_scan();
        }
    }

    /// Choose a map and scan its regions for the selected mode.
    pub fn choose_map(&mut self, folder: usize, map: usize) {
        if self
            .folders
            .get(folder)
            .and_then(|f| f.maps.get(map))
            .is_none()
        {
            return;
        }
        self.folder = folder;
        self.map = Some(map);
        self.clear_scan();
        if self.kind == BASE_DUEL {
            self.scan_base_duel_map();
        }
    }

    fn clear_scan(&mut self) {
        self.graphics = None;
        self.warp_in_asset = None;
        self.warp_in_tiles.clear();
        self.warp_in_graphic = None;
        self.scan = None;
        self.scan_animation_started = None;
        self.preview_declined = false;
        self.preview_requested = false;
        self.saved = false;
        self.status = None;
        self.scroll[2] = 0;
    }

    /// The chosen map, if any.
    pub fn chosen(&self) -> Option<&maps::MapEntry> {
        self.folders.get(self.folder)?.maps.get(self.map?)
    }

    fn scan_base_duel_map(&mut self) {
        let Some(m) = self.chosen() else {
            return;
        };
        if let Some(problem) = &m.problem {
            self.status = Some(format!("{}: {problem}", m.name));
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
        self.warp_in_tiles = result.bases.iter().flat_map(|base| base.warp).collect();
        self.warp_in_asset = self
            .warp_in_choice_path()
            .and_then(|path| std::fs::read_to_string(path).ok())
            .and_then(|choice| graphics::Asset::from_choice(&choice));
        self.scan = Some(result);
        self.scan_animation_started = Some(Instant::now());
    }

    fn warp_in_choice_path(&self) -> Option<PathBuf> {
        let entry = self.chosen()?;
        let choices = self.base.join("library").join("arena-graphics");
        let folder = if self.folder == 0 {
            choices.join("built-in")
        } else {
            choices.join("maps").join(&self.folders[self.folder].name)
        };
        Some(folder.join(format!("{}.warp-in", entry.file)))
    }

    fn graphics_assignments(&self) -> &'static [graphics::Assignment] {
        match self.kind {
            BASE_DUEL => &[graphics::Assignment::WarpIn],
            _ => &[],
        }
    }

    fn can_edit_graphics(&self) -> bool {
        self.choosing && self.scan.is_some() && !self.graphics_assignments().is_empty()
    }

    fn assignment_available(&self, assignment: graphics::Assignment) -> bool {
        match assignment {
            graphics::Assignment::WarpIn => !self.warp_in_tiles.is_empty(),
        }
    }

    fn assigned_graphic(&self, assignment: graphics::Assignment) -> Option<&graphics::Asset> {
        match assignment {
            graphics::Assignment::WarpIn => self.warp_in_asset.as_ref(),
        }
    }

    fn open_graphics(&mut self) {
        if self.can_edit_graphics() {
            self.graphics = Some(graphics::Browser::new(
                &self.base,
                self.warp_in_asset.as_ref(),
            ));
            self.preview_graphic();
        }
    }

    fn close_graphics(&mut self) {
        self.graphics = None;
        self.status = None;
    }

    fn preview_graphic(&mut self) {
        let Some(browser) = &mut self.graphics else {
            return;
        };
        browser.preview = None;
        self.status = None;
        if let Some(asset) = browser.selected() {
            match graphics::Graphic::load(&self.base, &asset) {
                Ok(graphic) => browser.preview = Some(graphic),
                Err(error) => self.status = Some(error),
            }
        }
    }

    fn set_warp_in_choice(&mut self, selected: Option<graphics::Asset>) -> Result<(), String> {
        let path = self.warp_in_choice_path().ok_or("Choose a map first.")?;
        if let Some(asset) = &selected {
            let folder = path.parent().ok_or("The map has no graphics folder.")?;
            std::fs::create_dir_all(folder)
                .and_then(|_| std::fs::write(&path, asset.choice()))
                .map_err(|e| format!("Couldn't save this map's graphic: {e}"))?;
        } else if let Err(e) = std::fs::remove_file(path) {
            if e.kind() != std::io::ErrorKind::NotFound {
                return Err(format!("Couldn't remove this map's graphic: {e}"));
            }
        }
        crate::freeze_log::event(format_args!(
            "mode builder warp-in graphic: {} ({}, {} warp-in points)",
            selected
                .as_ref()
                .map_or_else(|| "removed".into(), graphics::Asset::choice),
            self.chosen().map_or("", |map| map.file.as_str()),
            self.warp_in_tiles.len(),
        ));
        self.warp_in_asset = selected;
        self.warp_in_graphic = None;
        Ok(())
    }

    fn assign_graphic(&mut self, assignment: graphics::Assignment) {
        if !self.graphics_assignments().contains(&assignment)
            || !self.assignment_available(assignment)
        {
            return;
        }
        let Some(browser) = &self.graphics else {
            return;
        };
        let Some(asset) = browser.selected().filter(|_| browser.preview.is_some()) else {
            return;
        };
        self.status = match assignment {
            graphics::Assignment::WarpIn => self.set_warp_in_choice(Some(asset)).err(),
        };
    }

    fn clear_assignment(&mut self, assignment: graphics::Assignment) {
        self.status = match assignment {
            graphics::Assignment::WarpIn => self.set_warp_in_choice(None).err(),
        };
    }

    pub fn draw_world_graphics(&self, cam: (f32, f32), tick: u64) {
        if !self.choosing {
            if let Some(graphic) = &self.warp_in_graphic {
                graphic.draw_world(&self.warp_in_tiles, cam, tick);
            }
        }
    }

    fn scan_progress(&self, now: Instant) -> Option<f32> {
        if !self.choosing {
            return None;
        }
        let elapsed = now.saturating_duration_since(self.scan_animation_started?);
        (elapsed < SCAN_ANIMATION_TIME)
            .then(|| elapsed.as_secs_f32() / SCAN_ANIMATION_TIME.as_secs_f32())
    }

    pub fn request_preview(&mut self) {
        if self.scan.is_none() {
            self.status
                .get_or_insert_with(|| "Choose a readable map first.".into());
        } else if self.set.is_none() {
            self.status = Some("Choose a settings file to fly the map.".into());
        } else {
            self.preview_requested = true;
            self.warp_in_graphic = None;
            self.status = None;
            if let Some(asset) = &self.warp_in_asset {
                match graphics::Graphic::load(&self.base, asset) {
                    Ok(graphic) => self.warp_in_graphic = Some(graphic),
                    Err(error) => {
                        crate::freeze_log::event(format_args!(
                            "mode builder warp-in graphic: {error}"
                        ));
                        self.status = Some(error);
                    }
                }
            }
        }
    }

    /// Get the requested flying preview once, using the selected settings.
    pub fn take_preview(&mut self) -> Option<Start> {
        if !std::mem::take(&mut self.preview_requested) {
            return None;
        }
        let m = self.chosen()?;
        let set = self.sets.get(self.set?)?;
        let name = self.default_name();
        let start = Start {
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
        };
        self.choosing = false;
        self.graphics = None;
        self.scan_animation_started = None;
        Some(start)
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
        let scan = self.scan.as_ref()?;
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
        let Some(scan) = &self.scan else {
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
    fn warp_in_picker_lists_user_folders_and_reopens_the_saved_file() {
        let d = base("warp-in-folders");
        let root = d.join("extended graphics");
        for folder in ["zeta", "another folder"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        std::fs::write(root.join("another folder/warp.PNG"), []).unwrap();
        std::fs::write(root.join("another folder/notes.txt"), []).unwrap();
        std::fs::write(root.join("zeta/alternate.png"), []).unwrap();

        let asset = graphics::Asset::from_choice("another folder/warp.PNG").unwrap();
        let browser = graphics::Browser::new(&d, Some(&asset));
        assert_eq!(browser.folders[0].name, "another folder");
        assert_eq!(browser.folders[1].name, "zeta");
        assert_eq!(browser.current_folder().unwrap().files, ["warp.PNG"]);
        assert_eq!(browser.selected().as_ref(), Some(&asset));
        assert!(graphics::Asset::from_choice("../warp.PNG").is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn warp_in_choice_survives_reopening_and_only_applies_to_its_map() {
        let d = base("warp-in-choice");
        std::fs::copy(d.join("maps/bd/bdeg.lvl"), d.join("maps/bd/other.lvl")).unwrap();
        let mut builder = ModeBuilder::new(&d);
        pick(&mut builder, "bd", "bdeg");
        assert_eq!(builder.warp_in_tiles.len(), 96);
        let asset = graphics::Asset::from_choice("another folder/my graphic.PNG").unwrap();
        builder.set_warp_in_choice(Some(asset.clone())).unwrap();
        assert_eq!(builder.warp_in_asset.as_ref(), Some(&asset));
        pick(&mut builder, "bd", "other");
        assert!(builder.warp_in_asset.is_none());
        let mut reopened = ModeBuilder::new(&d);
        pick(&mut reopened, "bd", "bdeg");
        assert_eq!(reopened.warp_in_asset.as_ref(), Some(&asset));
        reopened.set_warp_in_choice(None).unwrap();
        pick(&mut reopened, "bd", "bdeg");
        assert!(reopened.warp_in_asset.is_none());
        std::fs::remove_dir_all(d).unwrap();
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
        b.request_preview();
        let start = b.take_preview().unwrap();
        assert_eq!(start.settings_name, "bdeg.conf");
        assert!(start.settings_text.contains("Team0-X=512"));
        assert!(!b.choosing, "the panel while flying");
    }

    #[test]
    fn selection_scans_before_settings_are_chosen() {
        let d = base("needs");
        let mut b = ModeBuilder::new(&d);
        pick(&mut b, "bd", "bdeg");
        assert!(matches!(&b.scan, Some(s) if s.bases.len() == 48));
        assert!(b.choosing);
        assert!(b.take_preview().is_none());
        b.request_preview();
        assert!(b.take_preview().is_none());
        assert_eq!(
            b.status.as_deref(),
            Some("Choose a settings file to fly the map.")
        );
    }

    #[test]
    fn scan_then_fly_then_save() {
        let d = base("fly");
        let mut b = ModeBuilder::new(&d);
        assert!(b.scan.is_none());
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        assert!(b.take_preview().is_none());
        b.request_preview();
        let start = b.take_preview().expect("the arena to fly");
        assert_eq!(start.map_name, "bdeg.lvl");
        let m = modes::parse(&start.mode_text).unwrap();
        assert_eq!(m.name, "Base Duel - bdeg");
        let modes::ModeKind::BaseDuel(r) = &m.kind else {
            panic!("not Base Duel")
        };
        assert_eq!(r.bases.len(), 48);
        assert!(r.fits_map("bdeg.lvl", &start.map));
        assert!(b.take_preview().is_none(), "only once");
        assert!(matches!(&b.scan, Some(s) if s.bases.len() == 48));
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
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "Built-in", "svs");
        b.request_preview();
        assert!(b.take_preview().is_some(), "the map can still be flown");
        assert!(matches!(&b.scan, Some(s) if s.bases.is_empty()));
        assert_eq!(
            b.save(&d, "X").unwrap_err(),
            "No base duel warp-in/tag points found on this map."
        );
    }

    #[test]
    fn a_new_selection_replaces_the_previous_scan() {
        let d = base("map");
        let mut b = ModeBuilder::new(&d);
        pick(&mut b, "bd", "bdeg");
        assert!(matches!(&b.scan, Some(s) if s.bases.len() == 48));
        b.preview_declined = true;
        b.scroll[2] = 5;
        pick(&mut b, "Built-in", "svs");
        assert!(matches!(&b.scan, Some(s) if s.bases.is_empty()));
        assert!(!b.preview_declined);
        assert_eq!(b.scroll[2], 0);
        assert!(b.save(&d, "Y").is_err());

        let bd = b.folders.iter().position(|f| f.name == "bd").unwrap();
        b.choose_folder(bd);
        assert!(b.chosen().is_none());
        assert!(b.scan.is_none());
    }
}
