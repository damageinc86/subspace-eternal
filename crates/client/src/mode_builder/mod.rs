//! Engineering > Game mode builder (owner, 2026-12-10): pick a buildable
//! kind of mode (Base Duel for now) and a map, scan the map's regions,
//! fly the map with the mode running, and save the mode for that map.
//! The Arena Extended graphics editor shares the arena picker and flying
//! preview so graphics can be assigned and tested against the mode's events.

pub mod draw;
pub(crate) mod graphics;

use crate::arena_builder::maps::{self, MapFolder};
use crate::arena_builder::picker::SetRef;
use crate::arena_builder::Start;
use graphics::Assignment;
use modes::bdscan::Scan;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// The kinds of mode the builder makes.
const BASE_DUEL_LABEL: &str = "Base Duel";

const BASE_DUEL: usize = 0;
const SCAN_ANIMATION_TIME: Duration = Duration::from_millis(650);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Workspace {
    GameModeBuilder,
    ArenaGraphicsEditor,
}

impl Workspace {
    pub const fn title(self) -> &'static str {
        match self {
            Self::GameModeBuilder => "Game mode builder",
            Self::ArenaGraphicsEditor => "Arena Extended graphics editor",
        }
    }
}

/// The shared arena picker and flying preview.
pub struct ModeBuilder {
    pub workspace: Workspace,
    base: PathBuf,
    graphics: Option<graphics::Browser>,
    graphic_slots: Vec<Assignment>,
    existing_modes: Vec<crate::mode_editor::files::ModeEntry>,
    assigned_graphics: BTreeMap<Assignment, graphics::Asset>,
    warp_in_tiles: BTreeSet<(i64, i64)>,
    loaded_graphics: BTreeMap<Assignment, graphics::Graphic>,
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
    /// Nothing is chosen when the window opens (owner, 2026-12-15): a game
    /// mode, a settings folder and a maps folder only count once picked.
    pub mode_picked: bool,
    pub set_folder_open: bool,
    pub map_folder_open: bool,
    pub map: Option<usize>,
    pub scan: Option<Scan>,
    scan_animation_started: Option<Instant>,
    pub preview_declined: bool,
    preview_requested: bool,
    pub status: Option<String>,
    /// Rows scrolled past: maps folders, maps, results, settings folders,
    /// settings files, game modes, graphics events.
    pub scroll: [usize; 7],
    /// The name being typed for Save mode.
    pub naming: Option<String>,
    /// Save mode named a mode that exists: asking whether to overwrite it
    /// (the name).
    pub overwrite: Option<String>,
    /// Exit asked "Leave without saving this mode?".
    pub leaving: bool,
    /// The scanned mode was saved.
    pub saved: bool,
}

impl ModeBuilder {
    /// The window, with the map folders of the program folder `base`.
    pub fn new(base: &Path, workspace: Workspace) -> ModeBuilder {
        let mut builder = ModeBuilder {
            workspace,
            base: base.to_owned(),
            graphics: None,
            graphic_slots: Vec::new(),
            // The Game mode builder makes only modes that scan their map
            // (Base Duel; owner, as in #15). The graphics editor offers
            // every game mode.
            existing_modes: match workspace {
                Workspace::GameModeBuilder => Vec::new(),
                Workspace::ArenaGraphicsEditor => crate::mode_editor::files::list(base)
                    .into_iter()
                    .filter(|entry| entry.kind.is_some())
                    .collect(),
            },
            assigned_graphics: BTreeMap::new(),
            warp_in_tiles: BTreeSet::new(),
            loaded_graphics: BTreeMap::new(),
            kind: BASE_DUEL,
            sets: crate::arena_builder::picker::load_sets(&base.join("conf")),
            set_folder: 0,
            set: None,
            choosing: true,
            folders: maps::folders(base),
            folder: 0,
            mode_picked: false,
            set_folder_open: false,
            map_folder_open: false,
            map: None,
            scan: None,
            scan_animation_started: None,
            preview_declined: false,
            preview_requested: false,
            status: None,
            scroll: [0; 7],
            naming: None,
            overwrite: None,
            leaving: false,
            saved: false,
        };
        builder.scan_selected_mode();
        builder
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
        if !self.set_folder_open {
            return Vec::new();
        }
        let folders = self.set_folders();
        let Some(f) = folders.get(self.set_folder) else {
            return Vec::new();
        };
        (0..self.sets.len())
            .filter(|&i| self.sets[i].folder == *f)
            .collect()
    }

    /// Open settings folder `i` (its files are listed).
    pub fn open_set_folder(&mut self, i: usize) {
        if i >= self.set_folders().len() {
            return;
        }
        if self.set_folder != i {
            self.set_folder = i;
            self.scroll[4] = 0;
        }
        self.set_folder_open = true;
    }

    /// The open maps folder's maps (none until a maps folder is chosen).
    pub fn maps_in_folder(&self) -> &[maps::MapEntry] {
        if !self.map_folder_open {
            return &[];
        }
        self.folders
            .get(self.folder)
            .map_or(&[][..], |f| f.maps.as_slice())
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
                self.set_folder_open = true;
            }
            self.set = Some(i);
            self.status = None;
        }
    }

    pub fn choose_folder(&mut self, folder: usize) {
        if (!self.map_folder_open || self.folder != folder) && folder < self.folders.len() {
            self.map_folder_open = true;
            self.folder = folder;
            self.map = None;
            self.scroll[1] = 0;
            self.clear_scan();
            self.scan_selected_mode();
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
        let saved = self.saved && self.folder == folder && self.map == Some(map);
        self.map_folder_open = true;
        self.folder = folder;
        self.map = Some(map);
        self.clear_scan();
        self.saved = saved;
        self.scan_selected_mode();
    }

    fn existing_mode(&self) -> Option<&crate::mode_editor::files::ModeEntry> {
        self.existing_modes.get(self.kind.checked_sub(1)?)
    }

    fn mode_names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(BASE_DUEL_LABEL)
            .chain(self.existing_modes.iter().map(|entry| entry.name.as_str()))
    }

    fn mode_name(&self) -> &str {
        self.existing_mode()
            .map_or(BASE_DUEL_LABEL, |entry| entry.name.as_str())
    }

    pub(super) fn is_base_duel(&self) -> bool {
        self.mode_picked
            && (self.kind == BASE_DUEL
                || self
                    .existing_mode()
                    .is_some_and(|entry| matches!(entry.kind, Some(modes::ModeKind::BaseDuel(_)))))
    }

    pub fn choose_mode(&mut self, index: usize) {
        if index > self.existing_modes.len() {
            return;
        }
        let saved = self.saved && self.mode_picked && self.kind == index;
        self.kind = index;
        self.mode_picked = true;
        self.clear_scan();
        self.saved = saved;
        self.scan_selected_mode();
    }

    fn return_to_picker(&mut self) {
        self.choosing = true;
        let saved = self.saved;
        self.clear_scan();
        self.saved = saved;
        self.naming = None;
        self.overwrite = None;
        self.leaving = false;
        self.scan_selected_mode();
    }

    fn clear_scan(&mut self) {
        self.graphics = None;
        self.graphic_slots.clear();
        self.assigned_graphics.clear();
        self.warp_in_tiles.clear();
        self.loaded_graphics.clear();
        self.scan = None;
        self.scan_animation_started = None;
        self.preview_declined = false;
        self.preview_requested = false;
        self.saved = false;
        self.status = None;
        self.scroll[2] = 0;
        self.scroll[6] = 0;
    }

    /// The chosen map, if any.
    pub fn chosen(&self) -> Option<&maps::MapEntry> {
        self.folders.get(self.folder)?.maps.get(self.map?)
    }

    fn scan_selected_mode(&mut self) {
        if !self.mode_picked {
            // Waiting for a game mode (owner, 2026-12-15).
            self.graphic_slots.clear();
            return;
        }
        self.graphic_slots = self
            .existing_mode()
            .and_then(|entry| entry.kind.as_ref())
            .map_or_else(
                modes::baseduel::graphic_slots,
                modes::ModeKind::graphic_slots,
            );
        crate::freeze_log::event(format_args!(
            "mode builder discovered {} graphics events for {} (arena map: {})",
            self.graphic_slots.len(),
            self.mode_name(),
            self.chosen().map_or("none", |map| map.file.as_str())
        ));
        let Some(m) = self.chosen() else {
            return;
        };
        if let Some(problem) = &m.problem {
            self.status = Some(format!("{}: {problem}", m.name));
            return;
        }
        let result = match self.existing_mode().and_then(|entry| entry.kind.as_ref()) {
            Some(modes::ModeKind::BaseDuel(rules)) => {
                if !rules.fits_map(&m.file, &m.bytes) {
                    self.status = Some(format!("This Base Duel mode was built for {}.", rules.map));
                    return;
                }
                Scan {
                    bases: rules.bases.clone(),
                    ..Scan::default()
                }
            }
            Some(_) => Scan::default(),
            None => {
                let Ok(map) = sim::map::TileMap::from_lvl(&m.bytes) else {
                    self.status = Some(format!("{}: This map can't be read.", m.name));
                    return;
                };
                modes::bdscan::scan(&map)
            }
        };
        crate::freeze_log::event(format_args!(
            "mode builder scan {} on {}: {} graphics slots, {} bases",
            self.mode_name(),
            m.file,
            self.graphic_slots.len(),
            result.bases.len()
        ));
        for w in &result.warnings {
            crate::freeze_log::event(format_args!("mode builder scan warning: {w}"));
        }
        self.warp_in_tiles = result.bases.iter().flat_map(|base| base.warp).collect();
        self.assigned_graphics = self
            .graphics_assignments()
            .iter()
            .filter_map(|&slot| {
                let path = self.graphic_choice_path(slot)?;
                let choice = std::fs::read_to_string(path).ok()?;
                let asset = graphics::Asset::from_choice(&choice)?;
                (asset.uses_digits() == slot.uses_digits()).then_some((slot, asset))
            })
            .collect();
        self.scan = Some(result);
        self.scan_animation_started = Some(Instant::now());
    }

    fn graphic_choice_path(&self, slot: Assignment) -> Option<PathBuf> {
        let entry = self.chosen()?;
        let choices = self.base.join("library").join("arena-graphics");
        let folder = if self.folder == 0 {
            choices.join("built-in")
        } else {
            choices.join("maps").join(&self.folders[self.folder].name)
        };
        let folder = if self.is_base_duel() {
            folder
        } else {
            folder.join(self.existing_mode()?.key.as_str())
        };
        Some(folder.join(format!("{}.{}", entry.file, slot.id())))
    }

    fn graphics_assignments(&self) -> &[graphics::Assignment] {
        &self.graphic_slots
    }

    fn can_edit_graphics(&self) -> bool {
        self.workspace == Workspace::ArenaGraphicsEditor
            && self.choosing
            && !self.graphics_assignments().is_empty()
    }

    fn assignment_available(&self, assignment: graphics::Assignment) -> bool {
        self.scan.is_some()
            && self.graphics_assignments().contains(&assignment)
            && (!self.is_base_duel() || !self.warp_in_tiles.is_empty())
    }

    fn assigned_graphic(&self, assignment: Assignment) -> Option<&graphics::Asset> {
        self.assigned_graphics.get(&assignment)
    }

    fn open_graphics(&mut self) {
        if self.can_edit_graphics() {
            self.graphics = Some(graphics::Browser::new(
                &self.base,
                self.assigned_graphics.values().next(),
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
        browser.countdown_preview = None;
        self.status = None;
        if let Some(asset) = browser.selected() {
            match graphics::Graphic::load(&self.base, &asset) {
                Ok(graphic) => browser.preview = Some(graphic),
                Err(error) => self.status = Some(error),
            }
        }
    }

    fn set_graphic_choice(
        &mut self,
        slot: Assignment,
        selected: Option<graphics::Asset>,
    ) -> Result<(), String> {
        let path = self
            .graphic_choice_path(slot)
            .ok_or("Choose a map first.")?;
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
            "mode builder graphic {}: {} ({})",
            slot.label(),
            selected
                .as_ref()
                .map_or_else(|| "removed".into(), graphics::Asset::choice),
            self.chosen().map_or("", |map| map.file.as_str()),
        ));
        if let Some(asset) = selected {
            self.assigned_graphics.insert(slot, asset);
        } else {
            self.assigned_graphics.remove(&slot);
        }
        self.loaded_graphics.remove(&slot);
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
        if asset.uses_digits() == assignment.uses_digits() {
            self.status = self.set_graphic_choice(assignment, Some(asset)).err();
            let next_countdown = match self.existing_mode().and_then(|entry| entry.kind.as_ref()) {
                Some(modes::ModeKind::Turf(rules)) => rules.countdown,
                _ => modes::duel::NEXT_COUNTDOWN / 100,
            };
            if let Some(browser) = &mut self.graphics {
                let seconds = match assignment {
                    Assignment::MatchStartCountdown => Some(modes::duel::FIRST_COUNTDOWN / 100),
                    Assignment::NextRoundCountdown => Some(next_countdown),
                    _ => None,
                };
                browser.countdown_preview = seconds.map(|n| (n, Instant::now()));
            }
        }
    }

    fn clear_assignment(&mut self, assignment: graphics::Assignment) {
        self.status = self.set_graphic_choice(assignment, None).err();
    }

    fn clear_all_assignments(&mut self) {
        let mut errors = Vec::new();
        let slots: Vec<_> = self.assigned_graphics.keys().copied().collect();
        for slot in slots {
            if let Err(error) = self.set_graphic_choice(slot, None) {
                errors.push(format!("{}: {error}", slot.label()));
            }
        }
        self.status = (!errors.is_empty()).then(|| errors.join(" "));
    }

    pub fn draw_world_graphics(&self, cam: (f32, f32), tick: u64) {
        if !self.choosing {
            if let Some(graphic) = self.loaded_graphics.get(&Assignment::WarpIn) {
                graphic.draw_world(&self.warp_in_tiles, cam, tick);
            }
        }
    }

    pub fn has_graphic(&self, slot: Assignment) -> bool {
        !self.choosing && self.loaded_graphics.contains_key(&slot)
    }

    pub fn draw_graphic_countdown(&self, slot: Assignment, seconds: u32) -> bool {
        if let Some(graphic) = self.loaded_graphics.get(&slot).filter(|_| !self.choosing) {
            // Every counter sits just under the energy bar, where Trench
            // Wars turf draws its countdown, at the sheet's own size
            // (shrunk only to fit; owner, 2026-12-15).
            let (w, h) = (crate::view::ui_w(), crate::view::ui_h());
            let top = crate::counter_digits::counter_top();
            if slot == Assignment::FlagHoldTimer {
                graphic.draw_number(seconds, (w / 2.0).floor(), top, w * 0.45, 24.0);
            } else {
                graphic.draw_number(seconds, (w / 2.0).floor(), top, w * 0.45, h * 0.18);
            }
            return true;
        }
        false
    }

    pub fn draw_graphic_result(&self, slot: Assignment, elapsed: f64) -> bool {
        if self.choosing {
            return false;
        }
        let graphic = self
            .loaded_graphics
            .get(&slot)
            .or_else(|| self.loaded_graphics.get(&slot.fallback()?));
        if let Some(graphic) = graphic {
            graphic.draw_banner(elapsed, crate::view::ui_w(), crate::view::ui_h() * 0.18);
            return true;
        }
        false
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
            self.loaded_graphics.clear();
            self.status = None;
            for (&slot, asset) in &self.assigned_graphics {
                match graphics::Graphic::load(&self.base, asset) {
                    Ok(graphic) => {
                        self.loaded_graphics.insert(slot, graphic);
                    }
                    Err(error) => {
                        let message = format!("{}: {error}", slot.label());
                        crate::freeze_log::event(format_args!("mode builder graphic: {message}"));
                        self.status.get_or_insert(message);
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
        let mut start = Start {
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
                // The map's key as `graphic ... on` lines name it.
                format!("{}/{}", self.folders[self.folder].name, m.file),
                name,
            ],
            extended: Default::default(),
        };
        crate::extended::fill_from_disk(&self.base, &mut start);
        self.choosing = false;
        self.graphics = None;
        self.scan_animation_started = None;
        Some(start)
    }

    /// "Base Duel - bdeg".
    pub fn default_name(&self) -> String {
        match self.chosen() {
            Some(m) => format!("{} - {}", self.mode_name(), m.name),
            None => self.mode_name().to_owned(),
        }
    }

    /// The scanned mode's file text, named `name`.
    pub fn mode_text(&self, name: &str) -> Option<String> {
        let scan = self.scan.as_ref()?;
        let m = self.chosen()?;
        if let Some(entry) = self.existing_mode() {
            return Some(modes::set_name(&entry.text, name));
        }
        let mut rules = base_duel_rules(m, scan);
        // The settings file and maps folder go with the mode: the arena
        // builder locks them in (owner, 2026-12-15).
        rules.map_folder = self.folders.get(self.folder).map(|f| f.name.clone());
        if let Some(set) = self.set.and_then(|i| self.sets.get(i)) {
            rules.settings_folder = Some(set.folder.clone());
            rules.settings_file = Some(set.file_name.clone());
        }
        Some(modes::baseduel::mode_text(name, &rules))
    }

    /// Save the scanned mode as `name` in `library/modes` of `base`.
    pub fn save(&mut self, base: &Path, name: &str) -> Result<PathBuf, String> {
        let Some(scan) = &self.scan else {
            return Err("Scan a map first.".into());
        };
        if self.is_base_duel() && scan.bases.is_empty() {
            return Err(NO_BASES.into());
        }
        let text = self.mode_text(name).ok_or("Scan a map first.")?;
        let file = crate::mode_editor::files::create(base, &text, name)?;
        crate::freeze_log::event(format_args!("mode builder saved {name}"));
        self.saved = true;
        self.status = Some(format!("Saved {name}."));
        Ok(file)
    }

    /// Whether a mode called `name` already exists (Save mode then asks
    /// whether to overwrite it).
    pub fn name_taken(&self, name: &str) -> bool {
        crate::mode_editor::files::exists(&self.base, name)
    }

    /// Overwrite saved mode `name` with the scanned mode, and update every
    /// arena pack holding it (owner, 2026-12-15).
    pub fn save_over(&mut self, name: &str) -> Result<PathBuf, String> {
        let Some(scan) = &self.scan else {
            return Err("Scan a map first.".into());
        };
        if self.is_base_duel() && scan.bases.is_empty() {
            return Err(NO_BASES.into());
        }
        let text = self.mode_text(name).ok_or("Scan a map first.")?;
        let file = crate::mode_editor::files::overwrite(&self.base, &text, name)?;
        let saved = std::fs::read_to_string(&file).unwrap_or(text);
        let packs = crate::arena_builder::manage::update_mode(&self.base, name, &saved)?;
        crate::freeze_log::event(format_args!(
            "mode builder overwrote {name}; {} arena packs updated",
            packs.len()
        ));
        self.saved = true;
        self.status = Some(match packs.len() {
            0 => format!("Saved {name} over the old version."),
            1 => format!(
                "Saved {name} over the old version. Updated 1 arena pack: {}.",
                packs[0]
            ),
            n => format!(
                "Saved {name} over the old version. Updated {n} arena packs: {}.",
                packs.join(", ")
            ),
        });
        Ok(file)
    }
}

fn base_duel_rules(map: &maps::MapEntry, scan: &Scan) -> modes::baseduel::BaseDuelRules {
    modes::baseduel::BaseDuelRules {
        map: map.file.clone(),
        map_size: map.bytes.len() as u64,
        map_check: modes::baseduel::crc32(&map.bytes),
        bases: scan.bases.clone(),
        ..Default::default()
    }
}

/// What the builder says when a map has no Base Duel points.
pub const NO_BASES: &str = "No base duel warp-in/tag points found on this map.";

#[cfg(test)]
mod tests {
    use super::*;

    /// A window with Base Duel picked (nothing is chosen on opening).
    fn opened(mut b: ModeBuilder) -> ModeBuilder {
        b.choose_mode(0);
        b
    }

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
    fn both_windows_open_with_nothing_chosen() {
        // Owner, 2026-12-15: no game mode, settings folder, settings file,
        // maps folder or map is picked on opening, even after earlier use;
        // the settings files and maps columns stay empty until a folder is
        // chosen.
        let d = base("nothing-chosen");
        for workspace in [Workspace::GameModeBuilder, Workspace::ArenaGraphicsEditor] {
            let mut b = ModeBuilder::new(&d, workspace);
            pick_set(&mut b, "Built-in", "SVS");
            b.choose_mode(0);
            pick(&mut b, "bd", "bdeg");
            assert!(b.scan.is_some());
            drop(b);
            let b = ModeBuilder::new(&d, workspace);
            assert!(!b.mode_picked, "{workspace:?}");
            assert!(!b.set_folder_open && b.set.is_none());
            assert!(
                b.sets_in_folder().is_empty(),
                "no settings files listed yet"
            );
            assert!(!b.map_folder_open && b.map.is_none());
            assert!(b.maps_in_folder().is_empty(), "no maps listed yet");
            assert!(b.scan.is_none());
            assert!(b.graphics_assignments().is_empty(), "no mode, no events");
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_map_waits_for_a_game_mode_before_scanning() {
        let d = base("waits-for-mode");
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        let bd = b.folders.iter().position(|f| f.name == "bd").unwrap();
        b.choose_folder(bd);
        assert!(b.map_folder_open);
        assert!(!b.maps_in_folder().is_empty());
        pick(&mut b, "bd", "bdeg");
        assert!(b.scan.is_none(), "no game mode chosen yet");
        b.choose_mode(0);
        assert!(b.mode_picked && b.is_base_duel());
        assert!(matches!(&b.scan, Some(s) if s.bases.len() == 48));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_first_folder_can_be_opened_by_clicking_it() {
        let d = base("first-folder");
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        b.choose_folder(0);
        assert!(b.map_folder_open && b.folder == 0);
        b.open_set_folder(0);
        assert!(b.set_folder_open && b.set_folder == 0);
        assert!(!b.sets_in_folder().is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn game_mode_builder_lists_only_base_duel() {
        // Only modes that need a map scanned belong in the Game mode
        // builder (owner; as in #15). The graphics editor lists them all.
        let d = base("only-base-duel");
        let b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        assert_eq!(b.mode_names().collect::<Vec<_>>(), ["Base Duel"]);
        let g = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        assert!(g.mode_names().any(|n| n == "Trench Wars turf"));
        assert!(g.mode_names().count() > 1);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn game_mode_builder_ignores_a_remembered_other_mode() {
        let d = base("remembered-mode");
        let mut g = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        let turf = g
            .mode_names()
            .position(|name| name == "Trench Wars turf")
            .unwrap();
        g.choose_mode(turf);
        let b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        assert!(b.is_base_duel());
        assert_eq!(b.mode_name(), "Base Duel");
        std::fs::remove_dir_all(d).unwrap();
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
    fn mode_catalog_is_available_before_a_map_and_refreshes_on_reselect() {
        let d = base("graphics-before-map");
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        assert!(b.chosen().is_none());
        assert!(b.can_edit_graphics());
        assert!(b.graphics_assignments().contains(&Assignment::TeamWipe));
        assert!(b
            .graphics_assignments()
            .contains(&Assignment::ShipDestroyed));
        assert!(!b.assignment_available(Assignment::TeamWipe));

        let turf = b
            .mode_names()
            .position(|name| name == "Trench Wars turf")
            .unwrap();
        b.choose_mode(turf);
        assert!(b
            .graphics_assignments()
            .contains(&Assignment::FlagHoldTimer));
        b.graphic_slots.clear();
        b.choose_mode(turf);
        assert!(b
            .graphics_assignments()
            .contains(&Assignment::FlagHoldTimer));
        assert!(!b.assignment_available(Assignment::FlagHoldTimer));

        pick(&mut b, "bd", "bdeg");
        assert!(b.assignment_available(Assignment::FlagHoldTimer));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn reopening_rebuilds_the_scan_and_restores_assignments() {
        let d = base("graphics-reopen");
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        let turf = b
            .mode_names()
            .position(|name| name == "Trench Wars turf")
            .unwrap();
        b.choose_mode(turf);
        pick_set(&mut b, "Built-in", "Trench Wars");
        pick(&mut b, "bd", "bdeg");
        let asset = graphics::Asset::from_choice("bdeg/blue.digits.png").unwrap();
        b.set_graphic_choice(Assignment::NextRoundCountdown, Some(asset.clone()))
            .unwrap();
        b.choosing = false;
        b.scan = None;
        b.return_to_picker();
        assert!(b.choosing && b.scan.is_some());
        assert_eq!(
            b.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&asset)
        );

        drop(b);
        // Reopened, nothing is chosen; picking the same mode and map again
        // brings the assignment back.
        let mut reopened = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        assert!(!reopened.mode_picked && reopened.chosen().is_none());
        reopened.choose_mode(turf);
        pick_set(&mut reopened, "Built-in", "Trench Wars");
        pick(&mut reopened, "bd", "bdeg");
        assert_eq!(reopened.mode_name(), "Trench Wars turf");
        assert!(reopened.scan.is_some() && reopened.scan_animation_started.is_some());
        assert_eq!(
            reopened.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&asset)
        );

        // The Game mode builder only makes Base Duel: the turf graphics
        // stay with turf.
        let builder = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        assert!(!builder.can_edit_graphics());
        assert_eq!(builder.mode_name(), "Base Duel");

        std::fs::remove_file(d.join("maps/bd/bdeg.lvl")).unwrap();
        let reopened = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        assert!(reopened.chosen().is_none() && reopened.scan.is_none());
        assert!(reopened.can_edit_graphics());
        assert!(reopened
            .assigned_graphic(Assignment::NextRoundCountdown)
            .is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn changing_modes_rescans_their_actual_graphics_events() {
        let d = base("graphics-mode-scan");
        let modes_dir = crate::mode_editor::files::modes_dir(&d);
        std::fs::create_dir_all(&modes_dir).unwrap();
        std::fs::write(
            modes_dir.join("no-countdown.mode"),
            "name = No Countdown\nkind = turf\ncountdown = 0\n",
        )
        .unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut b, "bd", "bdeg");
        assert!(b.graphics_assignments().contains(&Assignment::TeamWipe));
        let turf = b
            .mode_names()
            .position(|name| name == "Trench Wars turf")
            .unwrap();
        b.choose_mode(turf);
        assert!(b
            .graphics_assignments()
            .contains(&Assignment::NextRoundCountdown));
        assert!(b
            .graphics_assignments()
            .contains(&Assignment::FlagHoldTimer));
        assert!(!b.graphics_assignments().contains(&Assignment::TeamWipe));
        let no_countdown = b
            .mode_names()
            .position(|name| name == "No Countdown")
            .unwrap();
        b.choose_mode(no_countdown);
        assert!(!b
            .graphics_assignments()
            .contains(&Assignment::NextRoundCountdown));
        assert!(b.graphics_assignments().contains(&Assignment::RoundStarted));
        b.choose_mode(BASE_DUEL);
        assert!(b.graphics_assignments().contains(&Assignment::TeamWipe));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn clear_all_removes_only_the_selected_maps_bindings() {
        let d = base("clear-all-graphics");
        std::fs::copy(d.join("maps/bd/bdeg.lvl"), d.join("maps/bd/other.lvl")).unwrap();
        let file = d.join("extended graphics/demo/result.png");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, b"image bytes").unwrap();
        let asset = graphics::Asset::from_choice("demo/result.png").unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut b, "bd", "other");
        b.set_graphic_choice(Assignment::TeamWipe, Some(asset.clone()))
            .unwrap();
        pick(&mut b, "bd", "bdeg");
        for slot in [Assignment::TeamWipe, Assignment::MatchVictory] {
            b.set_graphic_choice(slot, Some(asset.clone())).unwrap();
        }
        b.clear_all_assignments();
        pick(&mut b, "bd", "bdeg");
        assert!(b.assigned_graphics.is_empty());
        pick(&mut b, "bd", "other");
        assert_eq!(b.assigned_graphic(Assignment::TeamWipe), Some(&asset));
        assert_eq!(std::fs::read(file).unwrap(), b"image bytes");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn countdown_choices_are_independent_for_the_same_map() {
        let d = base("countdown-choices");
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut b, "bd", "bdeg");
        let gold = graphics::Asset::from_choice("bdeg/gold.digits.png").unwrap();
        let blue = graphics::Asset::from_choice("bdeg/blue.digits.png").unwrap();
        b.set_graphic_choice(Assignment::MatchStartCountdown, Some(gold.clone()))
            .unwrap();
        b.set_graphic_choice(Assignment::NextRoundCountdown, Some(blue.clone()))
            .unwrap();
        let mut reopened = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut reopened, "bd", "bdeg");
        assert_eq!(
            reopened.assigned_graphic(Assignment::MatchStartCountdown),
            Some(&gold)
        );
        assert_eq!(
            reopened.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&blue)
        );
        reopened.clear_assignment(Assignment::MatchStartCountdown);
        pick(&mut reopened, "bd", "bdeg");
        assert!(reopened
            .assigned_graphic(Assignment::MatchStartCountdown)
            .is_none());
        assert_eq!(
            reopened.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&blue)
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn warp_in_choice_survives_reopening_and_only_applies_to_its_map() {
        let d = base("warp-in-choice");
        std::fs::copy(d.join("maps/bd/bdeg.lvl"), d.join("maps/bd/other.lvl")).unwrap();
        let mut builder = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut builder, "bd", "bdeg");
        assert_eq!(builder.warp_in_tiles.len(), 96);
        let asset = graphics::Asset::from_choice("another folder/my graphic.PNG").unwrap();
        builder
            .set_graphic_choice(Assignment::WarpIn, Some(asset.clone()))
            .unwrap();
        assert_eq!(builder.assigned_graphic(Assignment::WarpIn), Some(&asset));
        pick(&mut builder, "bd", "other");
        assert!(builder.assigned_graphic(Assignment::WarpIn).is_none());
        let mut reopened = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut reopened, "bd", "bdeg");
        assert_eq!(reopened.assigned_graphic(Assignment::WarpIn), Some(&asset));
        reopened
            .set_graphic_choice(Assignment::WarpIn, None)
            .unwrap();
        pick(&mut reopened, "bd", "bdeg");
        assert!(reopened.assigned_graphic(Assignment::WarpIn).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn flies_with_the_chosen_settings() {
        let d = base("set");
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        let text = "[Spawn]\nTeam0-X=512\nTeam0-Y=512\n";
        std::fs::write(d.join("conf/bd/bdeg.conf"), text).unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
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
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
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
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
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
        let modes::ModeKind::BaseDuel(sr) = &saved.kind else {
            panic!("not Base Duel")
        };
        assert_eq!(sr.bases, r.bases);
        assert_eq!(sr.map_folder.as_deref(), Some("bd"));
        assert_eq!(sr.settings_folder.as_deref(), Some("Built-in"));
        assert_eq!(sr.settings_file.as_deref(), Some("svs.conf"));
        assert!(b.saved);
        assert!(b
            .save(&d, "BD test")
            .unwrap_err()
            .contains("already exists"));
    }

    #[test]
    fn saving_over_an_existing_name_asks_and_updates_its_arena_packs() {
        use crate::arena_builder::pack;
        let d = base("overwrite");
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        b.choosing = false;
        b.save(&d, "Base Duel - bdeg").unwrap();
        // Two arena packs: one with this mode (an older copy), one without.
        let mut with = pack::read_bytes(&pack::sample_bytes("with")).unwrap();
        with.mode = "name = Base Duel - bdeg\nkind = none\n".into();
        with.mode_name = "Base Duel - bdeg.mode".into();
        pack::write(&pack::path_for(&d, "with"), &with).unwrap();
        let other = pack::read_bytes(&pack::sample_bytes("other")).unwrap();
        pack::write(&pack::path_for(&d, "other"), &other).unwrap();

        // Saving again under the same name: told, and asked.
        b.naming = Some("Base Duel - bdeg".into());
        draw::keys(&mut b, &d, &[], 0, true, false);
        assert_eq!(b.overwrite.as_deref(), Some("Base Duel - bdeg"));
        assert!(b.naming.is_none());
        let lines = draw::overwrite_lines("Base Duel - bdeg");
        assert_eq!(
            lines[0],
            "A mode called \"Base Duel - bdeg\" already exists."
        );
        assert_eq!(
            lines[1],
            "Overwrite the current saved version? (this will update all arena packs that contain this game mode)"
        );

        // No: back to typing a name, nothing written.
        draw::click(&mut b, draw::Click::OverwriteNo);
        assert!(b.overwrite.is_none());
        assert_eq!(b.naming.as_deref(), Some("Base Duel - bdeg"));
        let packed = pack::read(&pack::path_for(&d, "with")).unwrap();
        assert!(packed.mode.contains("kind = none"));

        // Yes: the saved mode and every pack holding it are the new version.
        draw::keys(&mut b, &d, &[], 0, true, false);
        draw::click(&mut b, draw::Click::OverwriteYes);
        assert!(b.overwrite.is_none() && b.saved);
        let saved = std::fs::read_to_string(d.join("library/modes/Base Duel - bdeg.mode")).unwrap();
        let packed = pack::read(&pack::path_for(&d, "with")).unwrap();
        assert_eq!(packed.mode, saved);
        assert!(matches!(
            modes::parse(&packed.mode).unwrap().kind,
            modes::ModeKind::BaseDuel(_)
        ));
        assert_eq!(pack::read(&pack::path_for(&d, "other")).unwrap(), other);
        assert!(
            b.status.as_deref().unwrap().contains("1 arena pack"),
            "{:?}",
            b.status
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn no_bases_cannot_be_saved() {
        let d = base("none");
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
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
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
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
