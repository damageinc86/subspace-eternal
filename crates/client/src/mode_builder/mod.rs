//! Engineering > Game mode builder (owner, 2026-12-10): pick a buildable
//! kind of mode (Base Duel for now) and a map, scan the map's regions,
//! fly the map with the mode running, and save the mode for that map.
//! The Arena Extended graphics editor shares the arena picker and flying
//! preview so graphics can be assigned and tested against the mode's events.

pub mod bots;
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

/// What the Bots section asks of the test arena's bots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BotRequest {
    /// Bring in exactly these bots (the ones already in come back as
    /// listed).
    Load(Vec<::bots::set::BotSpec>),
    /// Send every bot away.
    Recall,
}

/// Act on a Bots section request in the test arena (owner `me`): load
/// the listed bots, all brought in at once on their own teams, or send
/// them all away.
pub fn apply_bot_request(
    request: BotRequest,
    runner: &mut ::bots::runner::Runner,
    world: &mut sim::world::World,
    me: u16,
) {
    use ::bots::lineup::{BringIn, Lineup, Teams};
    match request {
        BotRequest::Load(specs) => {
            // In place, by name: a bot whose line didn't change stays where
            // it is (a new skill or role is a new brain, a new ship or team
            // re-enters it); only rows added or taken away come or go. A
            // whole team re-entering mid-round would count as wiped.
            let lineup = &mut runner.lineup;
            if !lineup.deploy_all {
                *lineup = Lineup::default();
            }
            lineup
                .bots
                .retain(|b| specs.iter().any(|s| s.name == b.spec.name));
            for spec in specs {
                match lineup.bots.iter_mut().find(|b| b.spec.name == spec.name) {
                    Some(b) => {
                        b.spec = spec;
                        b.held = false;
                    }
                    None => {
                        lineup.add(spec);
                    }
                }
            }
            lineup.dispersal.bring_in = BringIn::AllAtOnce;
            lineup.dispersal.teams = Teams::AsSet;
            lineup.deploy_all = true;
            runner.manage(world, &[me]);
        }
        BotRequest::Recall => runner.recall_all(world),
    }
}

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
    /// Leaving was answered Yes (the hangar or a zone may go ahead).
    pub leave_ok: bool,
    /// Graphics assigned or cleared since they were last saved into the
    /// mode (owner, 2026-12-15).
    unsaved: bool,
    /// The flying test arena should show the assignments changed since.
    live_dirty: bool,
    /// The scanned mode was saved.
    pub saved: bool,
    /// The Bots section (Base Duel bot teams for the test arena).
    pub bots: self::bots::BotTeams,
    /// The section's bots are in the arena.
    pub bots_in_play: bool,
    bot_request: Option<BotRequest>,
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
            leave_ok: false,
            unsaved: false,
            live_dirty: false,
            saved: false,
            bots: Default::default(),
            bots_in_play: false,
            bot_request: None,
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
        self.fill_linked();
    }

    /// The settings folder and file, maps folder and map the Game mode
    /// builder linked to the chosen Base Duel mode, when the graphics
    /// editor shows it.
    fn linked(&self) -> Option<&modes::baseduel::BaseDuelRules> {
        if self.workspace != Workspace::ArenaGraphicsEditor {
            return None;
        }
        match self.existing_mode()?.kind.as_ref()? {
            modes::ModeKind::BaseDuel(r) => Some(r),
            _ => None,
        }
    }

    /// The linked settings file (index in `sets`), if it is on this PC.
    fn linked_set(&self) -> Option<usize> {
        let r = self.linked()?;
        let (folder, file) = (r.settings_folder.as_deref()?, r.settings_file.as_deref()?);
        self.sets.iter().position(|s| {
            s.folder.eq_ignore_ascii_case(folder) && s.file_name.eq_ignore_ascii_case(file)
        })
    }

    /// The linked maps folder and map, if they are on this PC.
    fn linked_map(&self) -> Option<(usize, usize)> {
        let r = self.linked()?;
        let folder = r.map_folder.as_deref()?;
        let f = self
            .folders
            .iter()
            .position(|x| x.name.eq_ignore_ascii_case(folder))?;
        let m = self.folders[f]
            .maps
            .iter()
            .position(|x| x.file.eq_ignore_ascii_case(&r.map))?;
        Some((f, m))
    }

    /// Pick what the chosen mode is linked to (owner, 2026-12-15: the user
    /// need not remember it); say which linked file is missing.
    fn fill_linked(&mut self) {
        let Some(r) = self.linked() else { return };
        let mut missing = Vec::new();
        if let (Some(folder), Some(file)) = (&r.settings_folder, &r.settings_file) {
            if self.linked_set().is_none() {
                missing.push(format!("settings file {folder}\\{file}"));
            }
        }
        if let Some(folder) = &r.map_folder {
            if self.linked_map().is_none() {
                missing.push(format!("map {folder}\\{}", r.map));
            }
        }
        if let Some(i) = self.linked_set() {
            self.choose_set(i);
        }
        if let Some((f, m)) = self.linked_map() {
            self.choose_map(f, m);
        }
        crate::freeze_log::event(format_args!(
            "{} filled in the linked settings and map of {}{}",
            self.workspace.title(),
            self.mode_name(),
            if missing.is_empty() {
                String::new()
            } else {
                format!("; missing: {}", missing.join(", "))
            }
        ));
        if !missing.is_empty() {
            self.status = Some(format!(
                "This mode was built with {}, which isn't on this PC.",
                missing.join(" and ")
            ));
        }
    }

    /// Whether the settings columns are locked in with the chosen mode.
    pub(super) fn settings_locked(&self) -> bool {
        self.linked_set().is_some_and(|i| self.set == Some(i))
    }

    /// Whether the map columns are locked in with the chosen mode.
    pub(super) fn map_locked(&self) -> bool {
        self.linked_map()
            .is_some_and(|(f, m)| self.folder == f && self.map == Some(m))
    }

    /// What the Bots section asks of the arena's bots, once.
    pub fn take_bot_request(&mut self) -> Option<BotRequest> {
        self.bot_request.take()
    }

    /// Bring the listed bots in.
    pub fn add_bots(&mut self) {
        self.bots_in_play = true;
        self.bot_request = Some(BotRequest::Load(self.bots.specs()));
    }

    /// Send the bots away.
    pub(super) fn remove_bots(&mut self) {
        if self.bots_in_play {
            self.bots_in_play = false;
            self.bot_request = Some(BotRequest::Recall);
        }
    }

    /// The owner flies on `freq` now: the "You +" line and the anchors
    /// follow, and bots in play reload only if a role changed.
    pub fn follow_owner(&mut self, freq: u16) {
        let before = self.bots.specs();
        self.bots.set_owner(freq);
        if self.bots.specs() != before {
            self.bots_changed();
        }
    }

    /// The list changed: bots in play follow it.
    pub fn bots_changed(&mut self) {
        if self.bots_in_play {
            self.bot_request = Some(BotRequest::Load(self.bots.specs()));
        }
    }

    fn return_to_picker(&mut self) {
        self.remove_bots();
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
        self.unsaved = false;
        self.live_dirty = false;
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
        // The mode's own saved graphics for this map; or, if it has none,
        // what the editor kept in its old folder (picked up, then saved
        // into the mode by Yes; owner, 2026-12-15).
        let from_mode: BTreeMap<Assignment, graphics::Asset> = self
            .existing_mode()
            .and_then(|entry| modes::parse(&entry.text).ok())
            .map(|mode| {
                let key = self.graphics_map_key().unwrap_or_default();
                mode.graphics_for(&key)
                    .into_iter()
                    .filter_map(|(slot, name)| Some((slot, graphics::Asset::from_choice(&name)?)))
                    .collect()
            })
            .unwrap_or_default();
        // The old side folder only counts until the editor has saved this
        // mode's graphics for the map (even an empty set).
        let saved = self.existing_mode().is_some_and(|entry| {
            modes::graphics_saved(&entry.text, self.graphics_map_key().as_deref())
        });
        self.assigned_graphics = if from_mode.is_empty() && !saved {
            self.graphics_assignments()
                .iter()
                .filter_map(|&slot| {
                    let path = self.graphic_choice_path(slot)?;
                    let choice = std::fs::read_to_string(path).ok()?;
                    let asset = graphics::Asset::from_choice(&choice)?;
                    (asset.uses_digits() == slot.uses_digits()).then_some((slot, asset))
                })
                .collect()
        } else {
            from_mode
        };
        if !self.assigned_graphics.is_empty()
            && self
                .existing_mode()
                .is_none_or(|entry| modes::parse(&entry.text).is_ok_and(|m| m.extended.is_empty()))
        {
            self.unsaved = true;
        }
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
        if self.chosen().is_none() {
            return Err("Choose a map first.".into());
        }
        crate::freeze_log::event(format_args!(
            "mode builder graphic {}: {} ({})",
            slot.label(),
            selected
                .as_ref()
                .map_or_else(|| "removed".into(), graphics::Asset::choice),
            self.chosen().map_or("", |map| map.file.as_str()),
        ));
        let before = self.assigned_graphics.get(&slot).cloned();
        if let Some(asset) = selected {
            self.assigned_graphics.insert(slot, asset);
        } else {
            self.assigned_graphics.remove(&slot);
        }
        if self.assigned_graphics.get(&slot) != before.as_ref() {
            // Kept until Save assignments (Yes), shown at once.
            self.unsaved = true;
            self.live_dirty = true;
        }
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
            self.status = None;
            for (&slot, asset) in &self.assigned_graphics {
                match graphics::Graphic::load(&self.base, asset) {
                    Ok(_) => {}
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
        // The test arena's mode carries the assignments being made, so it
        // draws them as any arena does.
        let mode_text = self.mode_text(&name)?;
        let mode_text = modes::set_extended(
            &mode_text,
            self.graphics_map_key().as_deref(),
            &self.assignment_list(),
        );
        let mut start = Start {
            assignments: None,
            mode_name: format!("{name}.mode"),
            mode_text,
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
        if self.workspace != Workspace::ArenaGraphicsEditor {
            self.graphics = None;
        }
        self.live_dirty = false;
        self.scan_animation_started = None;
        Some(start)
    }

    /// [Edit Extended Graphics]: the graphics window, and at once the test
    /// arena when a map and settings file are chosen (owner, 2026-12-15).
    pub fn edit_graphics(&mut self) {
        self.open_graphics();
        if self.graphics.is_some() && self.scan.is_some() && self.set.is_some() {
            self.request_preview();
        }
    }

    /// Whether assignments were changed and not saved into the mode.
    pub fn unsaved_graphics(&self) -> bool {
        self.unsaved && self.workspace == Workspace::ArenaGraphicsEditor
    }

    /// The flying test arena's graphics after a change, once.
    pub fn take_live_plan(&mut self) -> Option<crate::extended::ExtendedPlan> {
        if self.choosing || !std::mem::take(&mut self.live_dirty) {
            return None;
        }
        Some(crate::extended::ExtendedPlan::new(
            self.assignment_list(),
            self.assignment_pictures(),
            if self.is_base_duel() {
                self.warp_in_tiles.clone()
            } else {
                BTreeSet::new()
            },
        ))
    }

    /// The assigned pictures' bytes, from the `extended graphics` folder.
    fn assignment_pictures(&self) -> BTreeMap<String, Vec<u8>> {
        self.assigned_graphics
            .values()
            .filter_map(|a| {
                let bytes =
                    std::fs::read(self.base.join(crate::extended::ROOT).join(a.choice())).ok()?;
                Some((a.choice(), bytes))
            })
            .collect()
    }

    /// Yes to "Save assignments and return...": the assignments go into
    /// the game mode file for this mode, settings file and map, and into
    /// every arena pack (and zone crate copy) holding the mode; a built-in
    /// mode or the plain Base Duel template is saved as an own copy named
    /// "<mode> - <map>" (owner, 2026-12-15). Back to the main window.
    pub fn save_assignments(&mut self) -> Result<PathBuf, String> {
        use crate::mode_editor::files;
        let key = self.graphics_map_key();
        let list = self.assignment_list();
        let own = self
            .existing_mode()
            .filter(|entry| entry.own.is_some())
            .map(|entry| (entry.name.clone(), entry.text.clone()));
        let (name, text, copied) = match own {
            Some((name, text)) => (name, text, false),
            None => {
                // A copy never replaces a mode that is already there: it
                // takes the first free name ("<mode> - <map> 2", ...).
                let first = self.default_name();
                let name = (1..)
                    .map(|n| match n {
                        1 => first.clone(),
                        n => format!("{first} {n}"),
                    })
                    .find(|n| !files::exists(&self.base, n))
                    .expect("a free name");
                let text = self.mode_text(&name).ok_or("Choose a map first.")?;
                (name, text, true)
            }
        };
        let text = modes::set_extended(&text, key.as_deref(), &list);
        let file = if files::exists(&self.base, &name) {
            files::overwrite(&self.base, &text, &name)?
        } else {
            files::create(&self.base, &text, &name)?
        };
        let pictures = self.assignment_pictures();
        let packs = crate::arena_builder::manage::update_mode_graphics(
            &self.base,
            &name,
            key.as_deref(),
            &list,
            &pictures,
        )?;
        crate::freeze_log::event(format_args!(
            "{} saved {} assignments into {name}; {} arena packs updated",
            self.workspace.title(),
            list.len(),
            packs.len()
        ));
        // The saved mode is the one shown from now on.
        if self.workspace == Workspace::ArenaGraphicsEditor {
            self.existing_modes = files::list(&self.base)
                .into_iter()
                .filter(|entry| entry.kind.is_some())
                .collect();
        }
        if let Some(i) = self.existing_modes.iter().position(|e| e.name == name) {
            self.kind = i + 1;
        }
        self.unsaved = false;
        self.graphics = None;
        self.return_to_picker();
        let copy = if copied {
            format!(" (saved as your own mode {name})")
        } else {
            String::new()
        };
        self.status = Some(match packs.len() {
            0 => format!("Saved the assignments into {name}{copy}."),
            n => format!(
                "Saved the assignments into {name}{copy}; updated {n} arena pack{}: {}.",
                if n == 1 { "" } else { "s" },
                packs.join(", ")
            ),
        });
        Ok(file)
    }

    /// The assignments, as the mode file writes them.
    fn assignment_list(&self) -> Vec<(Assignment, String)> {
        self.assigned_graphics
            .iter()
            .map(|(slot, asset)| (*slot, asset.choice()))
            .collect()
    }

    /// Which map the mode's `graphic` lines name (None: a Base Duel mode's
    /// own map).
    fn graphics_map_key(&self) -> Option<String> {
        if self.is_base_duel() {
            return None;
        }
        let m = self.chosen()?;
        Some(format!(
            "{}/{}",
            self.folders.get(self.folder)?.name,
            m.file
        ))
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
        let mut text = self.mode_text(name).ok_or("Scan a map first.")?;
        // The saved version's extended graphics stay (they are set in the
        // graphics editor, not here).
        let low = name.to_lowercase();
        if let Some(old) = crate::mode_editor::files::list(&self.base)
            .into_iter()
            .find(|m| m.own.is_some() && (m.key == low || m.name.to_lowercase() == low))
            .and_then(|m| modes::parse(&m.text).ok())
        {
            let maps: BTreeSet<Option<String>> =
                old.extended.iter().map(|g| g.map.clone()).collect();
            for map in maps {
                let set: Vec<_> = old
                    .extended
                    .iter()
                    .filter(|g| g.map == map)
                    .map(|g| (g.slot, g.picture.clone()))
                    .collect();
                text = modes::set_extended(&text, map.as_deref(), &set);
            }
        }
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

    #[test]
    fn edits_keep_unchanged_bots_in_play() {
        let mut world = sim::world::World::new(sim::map::TileMap::empty());
        let me = world.add_player(sim::settings::ShipKind::Warbird, 0);
        world.step(&[sim::ship::Input::NONE]);
        let mut runner = ::bots::runner::Runner::new(1);
        let mut teams = self::bots::BotTeams::default();
        apply_bot_request(BotRequest::Load(teams.specs()), &mut runner, &mut world, me);
        world.step(&vec![sim::ship::Input::NONE; world.players.len()]);
        let ids = |w: &sim::world::World| -> Vec<u16> {
            w.players
                .iter()
                .filter(|p| !p.left && p.id != me)
                .map(|p| p.id)
                .collect()
        };
        let before = ids(&world);
        // Put every bot somewhere: a bot that re-entered would be back at
        // a start position.
        for (n, &id) in before.iter().enumerate() {
            let s = &mut world.players[id as usize].ship;
            s.x = (100 + n as i64 * 10) * sim::UNITS_PER_TILE;
            s.y = 100 * sim::UNITS_PER_TILE;
        }
        let at = |w: &sim::world::World| -> Vec<(i64, i64)> {
            w.players
                .iter()
                .filter(|p| !p.left && p.id != me)
                .map(|p| (p.ship.x, p.ship.y))
                .collect()
        };
        let placed = at(&world);
        // Skill for all: the same players stay in (new brains, no re-entry).
        teams.skill = ::bots::skill::Skill::Hard;
        apply_bot_request(BotRequest::Load(teams.specs()), &mut runner, &mut world, me);
        world.step(&vec![sim::ship::Input::NONE; world.players.len()]);
        assert_eq!(ids(&world), before);
        assert_eq!(at(&world), placed, "nobody left and came back");
        assert!(runner
            .lineup
            .bots
            .iter()
            .all(|b| b.spec.skill == ::bots::skill::Skill::Hard));
        // One fewer on team 1: only that one leaves.
        teams.set_size(1, 4);
        apply_bot_request(BotRequest::Load(teams.specs()), &mut runner, &mut world, me);
        let after = ids(&world);
        assert_eq!(after.len(), 8);
        assert!(after.iter().all(|id| before.contains(id)));
    }

    #[test]
    fn bot_requests_bring_bots_in_and_out() {
        let mut world = sim::world::World::new(sim::map::TileMap::empty());
        let me = world.add_player(sim::settings::ShipKind::Warbird, 0);
        world.step(&[sim::ship::Input::NONE]);
        let mut runner = ::bots::runner::Runner::new(1);
        let teams = self::bots::BotTeams::default();
        apply_bot_request(BotRequest::Load(teams.specs()), &mut runner, &mut world, me);
        assert_eq!(
            world.players.iter().filter(|p| !p.left).count(),
            10,
            "9 bots and the owner (5 v 5)"
        );
        let freqs: Vec<u16> = world.players.iter().skip(1).map(|p| p.frequency).collect();
        assert_eq!(freqs, [0, 0, 0, 0, 1, 1, 1, 1, 1]);
        apply_bot_request(BotRequest::Recall, &mut runner, &mut world, me);
        assert_eq!(world.players.iter().filter(|p| !p.left).count(), 1);
    }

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
        // Saved assignments come back with their mode; a built-in mode's
        // are saved as an own copy (owner, 2026-12-15).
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
        b.save_assignments().unwrap();
        assert!(b.choosing && b.scan.is_some());
        assert_eq!(b.mode_name(), "Trench Wars turf - bdeg");
        assert_eq!(
            b.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&asset)
        );
        drop(b);
        let mut reopened = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        assert!(!reopened.mode_picked && reopened.chosen().is_none());
        let copy = reopened
            .mode_names()
            .position(|name| name == "Trench Wars turf - bdeg")
            .unwrap();
        reopened.choose_mode(copy);
        pick_set(&mut reopened, "Built-in", "Trench Wars");
        pick(&mut reopened, "bd", "bdeg");
        assert!(reopened.scan.is_some() && reopened.scan_animation_started.is_some());
        assert_eq!(
            reopened.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&asset)
        );
        // The Game mode builder only makes Base Duel.
        let builder = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        assert!(!builder.can_edit_graphics());
        assert_eq!(builder.mode_name(), "Base Duel");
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
        b.save_assignments().unwrap(); // "Base Duel - other"
        let mut b = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut b, "bd", "bdeg");
        for slot in [Assignment::TeamWipe, Assignment::MatchVictory] {
            b.set_graphic_choice(slot, Some(asset.clone())).unwrap();
        }
        b.clear_all_assignments();
        assert!(b.assigned_graphics.is_empty());
        let mut other = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let i = other
            .mode_names()
            .position(|n| n == "Base Duel - other")
            .unwrap();
        other.choose_mode(i);
        pick(&mut other, "bd", "other");
        assert_eq!(other.assigned_graphic(Assignment::TeamWipe), Some(&asset));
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
        b.save_assignments().unwrap();
        let reopen = || {
            let mut r = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
            let i = r
                .mode_names()
                .position(|n| n == "Base Duel - bdeg")
                .unwrap();
            r.choose_mode(i);
            pick(&mut r, "bd", "bdeg");
            r
        };
        let mut reopened = reopen();
        assert_eq!(
            reopened.assigned_graphic(Assignment::MatchStartCountdown),
            Some(&gold)
        );
        assert_eq!(
            reopened.assigned_graphic(Assignment::NextRoundCountdown),
            Some(&blue)
        );
        reopened.clear_assignment(Assignment::MatchStartCountdown);
        reopened.save_assignments().unwrap();
        let again = reopen();
        assert!(again
            .assigned_graphic(Assignment::MatchStartCountdown)
            .is_none());
        assert_eq!(
            again.assigned_graphic(Assignment::NextRoundCountdown),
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
        builder.save_assignments().unwrap();
        // The template on the other map has none.
        let mut other = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick(&mut other, "bd", "other");
        assert!(other.assigned_graphic(Assignment::WarpIn).is_none());
        let reopen = || {
            let mut r = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
            let i = r
                .mode_names()
                .position(|n| n == "Base Duel - bdeg")
                .unwrap();
            r.choose_mode(i);
            pick(&mut r, "bd", "bdeg");
            r
        };
        let mut reopened = reopen();
        assert_eq!(reopened.assigned_graphic(Assignment::WarpIn), Some(&asset));
        reopened
            .set_graphic_choice(Assignment::WarpIn, None)
            .unwrap();
        reopened.save_assignments().unwrap();
        assert!(reopen().assigned_graphic(Assignment::WarpIn).is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// The graphics editor on an own Base Duel fork of bdeg, flying it,
    /// with `extended graphics/deva/warp.png` beside the game.
    fn fork_in_editor(name: &str) -> (PathBuf, ModeBuilder) {
        let d = base(name);
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [9, 9, 9]).unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        b.save(&d, "BD fork").unwrap();
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
        e.choose_mode(fork);
        pick_set(&mut e, "Built-in", "SVS");
        pick(&mut e, "bd", "bdeg");
        (d, e)
    }

    fn warp() -> graphics::Asset {
        graphics::Asset::from_choice("deva/warp.png").unwrap()
    }

    #[test]
    fn edit_extended_graphics_enters_the_arena_at_once() {
        let (d, mut e) = fork_in_editor("edit-enters");
        draw::click(&mut e, draw::Click::EditGraphics);
        assert!(e.graphics.is_some(), "the graphics window is open");
        let start = e.take_preview().expect("the test arena, at once");
        assert_eq!(start.map_name, "bdeg.lvl");
        assert!(e.graphics.is_some(), "still open while flying");
        assert!(!e.choosing);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_editor_never_asks_to_enter_the_arena() {
        let (d, e) = fork_in_editor("no-enter-question");
        let l = draw::layout(&e, 1280.0, 700.0);
        assert!(!l
            .lines
            .iter()
            .any(|x| x.2.contains("to test graphics assignments")));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn assigning_while_flying_refreshes_the_arena() {
        let (d, mut e) = fork_in_editor("live");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        assert!(e.take_live_plan().is_none(), "nothing changed yet");
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        let plan = e.take_live_plan().expect("a new plan for the arena");
        assert_eq!(
            plan.graphics,
            vec![(Assignment::WarpIn, "deva/warp.png".to_owned())]
        );
        assert_eq!(plan.pictures.get("deva/warp.png"), Some(&vec![9, 9, 9]));
        assert_eq!(plan.warp_in.len(), 96);
        assert!(e.take_live_plan().is_none(), "once");
        assert!(e.unsaved_graphics());
        let mode = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        assert!(!mode.contains("graphic "), "nothing saved yet");
        assert!(
            !d.join("library/arena-graphics").exists(),
            "the old folder isn't written"
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn editor_buttons_are_clear_all_then_the_save_question() {
        let (d, mut e) = fork_in_editor("buttons");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        let l = draw::layout(&e, 1280.0, 700.0);
        let at = |text: &str| l.lines.iter().position(|x| x.2 == text);
        let clear = at("[ Clear All Assignments ]").expect("Clear All");
        let question = l
            .lines
            .iter()
            .position(|x| draw::SAVE_GRAPHICS_PROMPT.starts_with(x.2.as_str()) && !x.2.is_empty())
            .expect("the save question");
        let yes = l
            .lines
            .iter()
            .position(|x| x.4 == Some(draw::Click::SaveGraphicsYes))
            .unwrap();
        let no = l
            .lines
            .iter()
            .position(|x| x.4 == Some(draw::Click::SaveGraphicsNo))
            .unwrap();
        assert!(clear < question && question < yes && yes < no);
        assert!(
            l.lines[clear].1 < l.lines[question].1,
            "Clear All on the line above"
        );
        assert!(at("[ Back ]").is_none());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn yes_saves_into_the_mode_and_updates_its_packs() {
        use crate::arena_builder::pack;
        let (d, mut e) = fork_in_editor("yes");
        // A pack and a zone crate holding the fork; a pack of another mode.
        let fork_text = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        let mut with = pack::read_bytes(&pack::sample_bytes("Duel")).unwrap();
        with.name = "Duel".into();
        with.mode = fork_text;
        with.mode_name = "BD fork.mode".into();
        with.map_name = "bdeg.lvl".into();
        with.map = include_bytes!("../../../../testdata/bdeg/bdeg.lvl").to_vec();
        with.from[1] = "bd/bdeg.lvl".into();
        pack::write(&pack::path_for(&d, "Duel"), &with).unwrap();
        let other = pack::read_bytes(&pack::sample_bytes("Other")).unwrap();
        pack::write(&pack::path_for(&d, "Other"), &other).unwrap();
        let zone = crate::zonecrate::write_zone(
            "Zone",
            &[crate::zonecrate::ZoneArena {
                name: "duel".into(),
                source: crate::zonecrate::ArenaSource::Pack(
                    std::fs::read(pack::path_for(&d, "Duel")).unwrap(),
                ),
            }],
        );
        std::fs::create_dir_all(d.join("crates")).unwrap();
        std::fs::write(d.join("crates/zone.crate"), zone).unwrap();

        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);

        let mode = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        assert!(mode.contains("graphic warp-in = deva/warp.png"), "{mode}");
        let duel = pack::read(&pack::path_for(&d, "Duel")).unwrap();
        assert!(duel.mode.contains("graphic warp-in = deva/warp.png"));
        assert_eq!(duel.extended.get("deva/warp.png"), Some(&vec![9, 9, 9]));
        assert_eq!(pack::read(&pack::path_for(&d, "Other")).unwrap(), other);
        let zone =
            crate::zonecrate::read_zone(&std::fs::read(d.join("crates/zone.crate")).unwrap())
                .unwrap();
        let crate::zonecrate::ArenaSource::Pack(bytes) = &zone.arenas[0].source else {
            panic!("a pack")
        };
        assert!(pack::read_bytes(bytes)
            .unwrap()
            .extended
            .contains_key("deva/warp.png"));
        assert!(
            e.graphics.is_none() && e.choosing,
            "back at the main window"
        );
        assert!(!e.unsaved_graphics());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn no_keeps_editing_unsaved() {
        let (d, mut e) = fork_in_editor("no");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsNo);
        assert!(e.graphics.is_some() && !e.choosing);
        assert_eq!(e.assigned_graphic(Assignment::WarpIn), Some(&warp()));
        assert!(e.unsaved_graphics());
        let mode = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        assert!(!mode.contains("graphic "));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn exit_with_unsaved_assignments_asks() {
        let (d, mut e) = fork_in_editor("exit-asks");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        assert_eq!(draw::click(&mut e, draw::Click::Exit), draw::Outcome::Stay);
        assert!(e.leaving);
        assert_eq!(draw::click(&mut e, draw::Click::No), draw::Outcome::Stay);
        assert!(!e.leaving);
        draw::click(&mut e, draw::Click::Exit);
        assert_eq!(draw::click(&mut e, draw::Click::Yes), draw::Outcome::Exit);
        let mode = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        assert!(!mode.contains("graphic "), "nothing written on leaving");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn yes_on_a_template_or_built_in_saves_an_own_copy() {
        let d = base("own-copy");
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [1]).unwrap();
        // The plain Base Duel template.
        let mut e = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick_set(&mut e, "Built-in", "SVS");
        pick(&mut e, "bd", "bdeg");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        let copy = std::fs::read_to_string(d.join("library/modes/Base Duel - bdeg.mode")).unwrap();
        assert!(copy.contains("graphic warp-in = deva/warp.png"));
        // A built-in mode: a copy, the built-in untouched.
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let turf = e
            .mode_names()
            .position(|n| n == "Trench Wars turf")
            .unwrap();
        e.choose_mode(turf);
        pick_set(&mut e, "Built-in", "Trench Wars");
        pick(&mut e, "bd", "bdeg");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        let claim = graphics::Asset::from_choice("deva/warp.png").unwrap();
        e.set_graphic_choice(Assignment::RoundResult, Some(claim))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        let copy =
            std::fs::read_to_string(d.join("library/modes/Trench Wars turf - bdeg.mode")).unwrap();
        assert!(
            copy.contains("graphic round-result on bd/bdeg.lvl = deva/warp.png"),
            "{copy}"
        );
        assert!(
            !d.join("library/modes/trench-turf.mode").exists(),
            "built-in untouched"
        );
        assert!(e
            .status
            .as_deref()
            .unwrap_or("")
            .contains("Trench Wars turf - bdeg"));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn old_side_folder_assignments_are_picked_up() {
        let d = base("legacy");
        std::fs::create_dir_all(d.join("library/arena-graphics/maps/bd")).unwrap();
        std::fs::write(
            d.join("library/arena-graphics/maps/bd/bdeg.lvl.warp-in"),
            "deva/warp.png",
        )
        .unwrap();
        let mut e = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick_set(&mut e, "Built-in", "SVS");
        pick(&mut e, "bd", "bdeg");
        assert_eq!(e.assigned_graphic(Assignment::WarpIn), Some(&warp()));
        assert!(e.unsaved_graphics(), "picked up, not yet saved into a mode");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_game_mode_builder_never_asks_about_graphics() {
        let d = base("builder-no-graphics-question");
        std::fs::create_dir_all(d.join("library/arena-graphics/maps/bd")).unwrap();
        std::fs::write(
            d.join("library/arena-graphics/maps/bd/bdeg.lvl.warp-in"),
            "deva/warp.png",
        )
        .unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick(&mut b, "bd", "bdeg");
        assert!(!b.unsaved_graphics());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn owners_flow_graphics_reach_the_zone() {
        // Owner, 2026-12-15: fork the settings with doors in the arena
        // builder, save the Base Duel fork, assign graphics and say Yes,
        // build the pack from the fork, put it in a zone: everything stays.
        use crate::arena_builder::{picker::Picker, start_from_bytes, ArenaBuilder};
        use crate::settings_panel::Host;
        use sim::settings::ShipKind;
        let d = base("owners-flow");
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        std::fs::write(
            d.join("conf/bd/bdeg.conf"),
            include_str!("../../../../assets/ships/svs.conf"),
        )
        .unwrap();
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [9, 9, 9]).unwrap();
        // 1. The Base Duel fork on the original settings.
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "bd", "bdeg");
        pick(&mut b, "bd", "bdeg");
        b.save(&d, "BD fork").unwrap();
        // 2. Arena builder: doors, saved to a new settings file.
        let mut p = Picker::new(&d, &d.join("conf"));
        let start = p.dev_start("BD fork,bd/bdeg,bd/bdeg").unwrap();
        let (mut g, w) = crate::game::Game::arena(&start, ShipKind::Warbird).unwrap();
        let mut ab = ArenaBuilder::open(start, w, &d);
        ab.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        ab.save_as("bdeg doors").unwrap();
        assert!(std::fs::read_to_string(d.join("conf/bd/bdeg doors.conf"))
            .unwrap()
            .contains("DoorMode=3"));
        // 3. Graphics editor: assign, Yes.
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
        e.choose_mode(fork);
        pick_set(&mut e, "bd", "bdeg doors");
        pick(&mut e, "bd", "bdeg");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        assert!(!e.unsaved_graphics());
        // 4. Arena builder on the fork: the pack.
        let mut p = Picker::new(&d, &d.join("conf"));
        let start = p.dev_start("BD fork,bd/bdeg doors,bd/bdeg").unwrap();
        let (_, w) = crate::game::Game::arena(&start, ShipKind::Warbird).unwrap();
        let mut ab = ArenaBuilder::open(start, w, &d);
        let path = ab.build("Duel").unwrap();
        // 5. The zone crate, played.
        let zone = crate::zonecrate::write_zone(
            "Zone",
            &[crate::zonecrate::ZoneArena {
                name: "duel".into(),
                source: crate::zonecrate::ArenaSource::Pack(std::fs::read(&path).unwrap()),
            }],
        );
        let zone = crate::zonecrate::read_zone(&zone).unwrap();
        let crate::zonecrate::ArenaSource::Pack(bytes) = &zone.arenas[0].source else {
            panic!("not a pack")
        };
        // Played on another PC: no extended graphics folder.
        std::fs::remove_dir_all(d.join("extended graphics")).unwrap();
        let start = start_from_bytes(bytes, None).unwrap();
        assert!(start.settings_text.contains("DoorMode=3"), "the door edit");
        let (g, _) = crate::game::Game::arena(&start, ShipKind::Warbird).unwrap();
        assert_eq!(
            g.extended.graphics,
            [(Assignment::WarpIn, "deva/warp.png".to_owned())]
        );
        assert_eq!(g.extended.pictures["deva/warp.png"], [9, 9, 9]);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn saving_over_a_mode_keeps_its_graphics() {
        let (d, mut e) = fork_in_editor("save-over-keeps");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        // Game mode builder: save the template over the fork.
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        b.save_over("BD fork").unwrap();
        let saved = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        assert_eq!(
            modes::parse(&saved).unwrap().graphics_for("bd/bdeg.lvl"),
            [(Assignment::WarpIn, "deva/warp.png".to_owned())]
        );
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn clear_all_then_yes_stays_cleared() {
        let d = base("clear-stays");
        std::fs::create_dir_all(d.join("library/arena-graphics/maps/bd")).unwrap();
        std::fs::write(
            d.join("library/arena-graphics/maps/bd/bdeg.lvl.warp-in"),
            "deva/warp.png",
        )
        .unwrap();
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [9, 9, 9]).unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        b.save(&d, "BD fork").unwrap();
        let open = |d: &Path| {
            let mut e = ModeBuilder::new(d, Workspace::ArenaGraphicsEditor);
            let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
            e.choose_mode(fork);
            pick_set(&mut e, "Built-in", "SVS");
            pick(&mut e, "bd", "bdeg");
            e
        };
        let mut e = open(&d);
        assert!(e.unsaved_graphics(), "picked up from the old folder");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        draw::click(&mut e, draw::Click::ClearAllGraphics);
        draw::click(&mut e, draw::Click::ConfirmClearGraphics);
        assert!(e.assignment_list().is_empty());
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        let e = open(&d);
        assert!(!e.unsaved_graphics());
        assert!(e.assignment_list().is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn yes_on_the_template_never_replaces_an_own_mode_of_that_name() {
        let d = base("template-name-taken");
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [1]).unwrap();
        // The owner's own mode already uses the default name.
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "Built-in", "SVS");
        pick(&mut b, "bd", "bdeg");
        b.save(&d, "Base Duel - bdeg").unwrap();
        let own = d.join("library/modes/Base Duel - bdeg.mode");
        let before = std::fs::read_to_string(&own).unwrap();
        // The plain template, Yes.
        let mut e = opened(ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor));
        pick_set(&mut e, "Built-in", "SVS");
        pick(&mut e, "bd", "bdeg");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        assert_eq!(std::fs::read_to_string(&own).unwrap(), before);
        let copy =
            std::fs::read_to_string(d.join("library/modes/Base Duel - bdeg 2.mode")).unwrap();
        assert!(copy.contains("graphic warp-in = deva/warp.png"));
        std::fs::remove_dir_all(d).unwrap();
    }

    /// A Base Duel fork saved by the Game mode builder on `conf/bd/bdeg`
    /// and `bd/bdeg`, and the graphics editor opened with nothing chosen.
    fn linked_fork(name: &str) -> (PathBuf, ModeBuilder) {
        let d = base(name);
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        std::fs::write(
            d.join("conf/bd/bdeg.conf"),
            include_str!("../../../../assets/ships/svs.conf"),
        )
        .unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
        pick_set(&mut b, "bd", "bdeg");
        pick(&mut b, "bd", "bdeg");
        b.save(&d, "BD fork").unwrap();
        (
            d.clone(),
            ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor),
        )
    }

    #[test]
    fn choosing_a_linked_mode_fills_in_its_settings_and_map() {
        // Owner, 2026-12-15: the editor fills in what the Game mode
        // builder linked; only [Edit Extended Graphics] is left to click.
        let (d, mut e) = linked_fork("linked-fills");
        let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
        draw::click(&mut e, draw::Click::Kind(fork));
        let set = &e.sets[e.set.expect("settings file chosen")];
        assert_eq!((set.folder.as_str(), set.name.as_str()), ("bd", "bdeg"));
        assert!(e.set_folder_open && e.map_folder_open);
        assert_eq!(e.folders[e.folder].name, "bd");
        assert_eq!(e.chosen().unwrap().name, "bdeg");
        draw::click(&mut e, draw::Click::EditGraphics);
        let start = e.take_preview().expect("straight into the arena");
        assert_eq!(start.settings_name, "bdeg.conf");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_linked_modes_settings_and_map_are_locked_in() {
        let (d, mut e) = linked_fork("linked-locked");
        let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
        draw::click(&mut e, draw::Click::Kind(fork));
        let (set, folder, map) = (e.set, e.folder, e.map);
        let svs = e.sets.iter().position(|s| s.name == "SVS").unwrap();
        draw::click(&mut e, draw::Click::SetFolder(0));
        draw::click(&mut e, draw::Click::Set(svs));
        draw::click(&mut e, draw::Click::Folder(0));
        draw::click(&mut e, draw::Click::Map(0));
        assert_eq!((e.set, e.folder, e.map), (set, folder, map));
        assert!(e.status.as_deref().is_some_and(|s| s.contains("locked in")));
        // Another mode unlocks them.
        draw::click(&mut e, draw::Click::Kind(0));
        draw::click(&mut e, draw::Click::Set(svs));
        assert_eq!(e.set, Some(svs));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_missing_linked_file_is_named() {
        let (d, _) = linked_fork("linked-missing");
        std::fs::remove_file(d.join("conf/bd/bdeg.conf")).unwrap();
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let fork = e.mode_names().position(|n| n == "BD fork").unwrap();
        draw::click(&mut e, draw::Click::Kind(fork));
        assert_eq!(e.set, None);
        assert_eq!(e.chosen().unwrap().name, "bdeg", "the map is still filled");
        assert!(e.status.as_deref().is_some_and(|s| s.contains("bdeg.conf")));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn the_game_mode_builder_fills_nothing_in() {
        let (d, _) = linked_fork("builder-no-fill");
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        draw::click(&mut b, draw::Click::Kind(0));
        assert_eq!((b.set, b.map), (None, None));
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn esc_while_flying_keeps_the_graphics_window() {
        // Owner, 2026-12-15: the window stays while testing (Esc also opens
        // the menu bar).
        let (d, mut e) = fork_in_editor("esc-keeps");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        draw::keys(&mut e, &d, &[], 0, false, true);
        assert!(e.graphics.is_some() && !e.choosing);
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn a_saved_mode_brings_back_its_graphics() {
        let (d, mut e) = fork_in_editor("reopen-mode");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        let mut again = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let fork = again.mode_names().position(|n| n == "BD fork").unwrap();
        again.choose_mode(fork);
        pick_set(&mut again, "Built-in", "SVS");
        pick(&mut again, "bd", "bdeg");
        assert_eq!(again.assigned_graphic(Assignment::WarpIn), Some(&warp()));
        assert!(!again.unsaved_graphics());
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
