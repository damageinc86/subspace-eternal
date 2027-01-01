//! Engineering > Game mode builder (owner, 2026-12-10): pick a buildable
//! kind of mode (Base Duel, Killer Wasp, Team versus) and a map, scan the map's regions,
//! fly the map with the mode running, and save the mode for that map.
//! The Arena Extended graphics editor shares the arena picker and flying
//! preview so graphics can be assigned and tested against the mode's events.

pub mod bots;
pub mod draw;
pub(crate) mod graphics;
mod versus;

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

const KILLER_WASP_LABEL: &str = "Killer Wasp";

const BASE_DUEL: usize = 0;
const TEAM_VERSUS_LABEL: &str = "Team versus";

const KILLER_WASP: usize = 1;
const TEAM_VERSUS: usize = 2;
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

/// An arena pack in the graphics editor's list (owner, 2026-12-16).
#[derive(Clone, Debug, PartialEq)]
pub struct PackRow {
    pub name: String,
    pub path: PathBuf,
    /// "<game mode>, <settings file>, <map>".
    pub detail: String,
    /// Why it can't be opened.
    pub problem: Option<String>,
}

/// The arena packs in `base`'s `arenas` folders, in list order.
fn pack_rows(base: &Path) -> Vec<PackRow> {
    use crate::arena_builder::pack;
    pack::folders(base)
        .into_iter()
        .flat_map(|mut f| {
            pack::check_packs(&mut f);
            f.packs
        })
        .map(|e| {
            let detail = pack::read(&e.path)
                .map(|p| {
                    let mode = modes::parse(&p.mode).map_or(p.mode_name.clone(), |m| m.name);
                    format!("{mode}, {}, {}", p.settings_name, p.map_name)
                })
                .unwrap_or_default();
            PackRow {
                name: e.name,
                path: e.path,
                detail,
                problem: e.problem,
            }
        })
        .collect()
}

/// The shared arena picker and flying preview.
pub struct ModeBuilder {
    pub workspace: Workspace,
    /// The graphics editor's arena packs (owner, 2026-12-16: graphics live
    /// in the pack) and the one chosen.
    pub packs: Vec<PackRow>,
    pub pack: Option<usize>,
    /// The chosen pack's arena and game mode.
    pack_start: Option<Start>,
    pack_mode: Option<modes::Mode>,
    /// A pack's graphics were saved: zone crates held in memory must be
    /// read again (taken by the screen).
    pub library_changed: bool,
    base: PathBuf,
    graphics: Option<graphics::Browser>,
    graphic_slots: Vec<Assignment>,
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
    /// What the map's regions say about Killer Wasp, when that is the mode
    /// (`scan` then only says that the map was read).
    pub wasp: Option<modes::wasp::scan::Scan>,
    /// Team versus: its match rules and the map's start spots.
    pub versus: versus::Match,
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
            packs: match workspace {
                Workspace::GameModeBuilder => Vec::new(),
                Workspace::ArenaGraphicsEditor => pack_rows(base),
            },
            pack: None,
            pack_start: None,
            pack_mode: None,
            library_changed: false,
            base: base.to_owned(),
            graphics: None,
            graphic_slots: Vec::new(),
            // The Game mode builder makes only modes that scan their map
            // (Base Duel; owner, as in #15). The graphics editor offers
            // every game mode.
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
            wasp: None,
            versus: versus::Match::new(base),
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
            bots: match workspace {
                Workspace::GameModeBuilder => {
                    self::bots::BotTeams::with_names(self::bots::BotTeams::library_names())
                }
                Workspace::ArenaGraphicsEditor => Default::default(),
            },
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
            if self.is_team_versus() {
                // (Ships and start positions are the settings'.)
                self.find_spots();
            }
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

    /// The Game mode builder's modes: Base Duel (owner, as in #15), Killer
    /// Wasp (owner, 2026-12-29) and Team versus (owner, 2026-12-31).
    fn mode_names(&self) -> impl Iterator<Item = &str> {
        [BASE_DUEL_LABEL, KILLER_WASP_LABEL, TEAM_VERSUS_LABEL].into_iter()
    }

    /// The chosen pack's mode in the graphics editor; else the picked kind.
    fn mode_name(&self) -> &str {
        match &self.pack_mode {
            Some(m) => &m.name,
            None if self.kind == KILLER_WASP => KILLER_WASP_LABEL,
            None if self.kind == TEAM_VERSUS => TEAM_VERSUS_LABEL,
            None => BASE_DUEL_LABEL,
        }
    }

    pub(super) fn is_killer_wasp(&self) -> bool {
        self.pack_mode.is_none() && self.mode_picked && self.kind == KILLER_WASP
    }

    pub(super) fn is_team_versus(&self) -> bool {
        self.pack_mode.is_none() && self.mode_picked && self.kind == TEAM_VERSUS
    }

    /// Why the scanned map can't be saved as a game mode.
    pub(super) fn not_ready(&self) -> Option<&'static str> {
        let Some(scan) = &self.scan else {
            return Some("Scan a map first.");
        };
        if self.is_base_duel() && scan.bases.is_empty() {
            return Some(NO_BASES);
        }
        if self.wasp.as_ref().is_some_and(|w| w.layout.is_none()) {
            return Some(WASP_PROBLEMS);
        }
        if self.is_team_versus() && !matches!(self.versus.starts, Some(Ok(_))) {
            return Some(VERSUS_PROBLEMS);
        }
        None
    }

    pub(super) fn is_base_duel(&self) -> bool {
        match &self.pack_mode {
            Some(m) => matches!(m.kind, modes::ModeKind::BaseDuel(_)),
            None => self.mode_picked && self.kind == BASE_DUEL,
        }
    }

    /// Pick arena pack `i` in the graphics editor: its game mode's events
    /// and its own graphics (owner, 2026-12-16). A pack that can't be read
    /// isn't picked; the reason is shown.
    pub fn choose_pack(&mut self, i: usize) {
        let Some(row) = self.packs.get(i).cloned() else {
            return;
        };
        if let Some(problem) = row.problem {
            self.status = Some(problem);
            return;
        }
        let loaded = crate::arena_builder::start_from_pack(&row.path).and_then(|start| {
            let mode = modes::parse(&start.mode_text).map_err(|e| e.to_string())?;
            Ok((start, mode))
        });
        let (start, mode) = match loaded {
            Ok(x) => x,
            Err(e) => {
                self.status = Some(e);
                return;
            }
        };
        self.clear_scan();
        self.pack = Some(i);
        self.mode_picked = true;
        self.graphic_slots = mode.kind.graphic_slots();
        let bases = match &mode.kind {
            modes::ModeKind::BaseDuel(r) => r.bases.clone(),
            _ => Vec::new(),
        };
        self.warp_in_tiles = bases.iter().flat_map(|b| b.warp).collect();
        self.scan = Some(Scan {
            bases,
            ..Scan::default()
        });
        self.assigned_graphics = crate::extended::graphics_of(&mode, &start)
            .into_iter()
            .filter_map(|(slot, name)| Some((slot, graphics::Asset::from_choice(&name)?)))
            .collect();
        crate::freeze_log::event(format_args!(
            "graphics editor: pack {} chosen ({} graphics events, {} assigned)",
            row.name,
            self.graphic_slots.len(),
            self.assigned_graphics.len()
        ));
        self.pack_start = Some(start);
        self.pack_mode = Some(mode);
    }

    /// The chosen pack's mode kind (graphics editor).
    fn mode_kind(&self) -> Option<&modes::ModeKind> {
        self.pack_mode.as_ref().map(|m| &m.kind)
    }

    pub fn choose_mode(&mut self, index: usize) {
        if index > TEAM_VERSUS {
            return;
        }
        let saved = self.saved && self.mode_picked && self.kind == index;
        self.kind = index;
        self.mode_picked = true;
        self.clear_scan();
        self.saved = saved;
        self.scan_selected_mode();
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
        // (A Killer Wasp match moves its bots itself.)
        if self.bots.specs() != before && !self.bots.wasp {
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
        self.bots.for_mode(self.is_killer_wasp());
        self.wasp = None;
        self.versus.starts = None;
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
        if self.workspace == Workspace::ArenaGraphicsEditor {
            // The chosen pack again, as saved.
            if let Some(i) = self.pack {
                self.choose_pack(i);
            }
            return;
        }
        if !self.mode_picked {
            // Waiting for a game mode (owner, 2026-12-15).
            self.graphic_slots.clear();
            return;
        }
        self.graphic_slots = if self.is_killer_wasp() {
            modes::ModeKind::KillerWasp(Default::default()).graphic_slots()
        } else if self.is_team_versus() {
            modes::ModeKind::TeamVersus(Default::default()).graphic_slots()
        } else {
            modes::baseduel::graphic_slots()
        };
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
        let Ok(map) = sim::map::TileMap::from_lvl(&m.bytes) else {
            self.status = Some(format!("{}: This map can't be read.", m.name));
            return;
        };
        if self.is_killer_wasp() {
            let found = modes::wasp::scan::scan(&map);
            crate::freeze_log::event(format_args!(
                "mode builder scan {} on {}: {}, {} problems",
                self.mode_name(),
                m.file,
                if found.layout.is_some() {
                    "complete"
                } else {
                    "not complete"
                },
                found.problems.len()
            ));
            for w in found.problems.iter().chain(&found.warnings) {
                crate::freeze_log::event(format_args!("mode builder scan: {w}"));
            }
            self.wasp = Some(found);
            self.scan = Some(Scan::default());
            self.scan_animation_started = Some(Instant::now());
            return;
        }
        if self.is_team_versus() {
            self.scan = Some(Scan::default());
            self.find_spots();
            self.scan_animation_started = Some(Instant::now());
            return;
        }
        let result = modes::bdscan::scan(&map);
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
        self.scan = Some(result);
        self.scan_animation_started = Some(Instant::now());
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
        if self.chosen().is_none() && self.pack_start.is_none() {
            return Err("Choose a map first.".into());
        }
        crate::freeze_log::event(format_args!(
            "mode builder graphic {}: {} ({})",
            slot.label(),
            selected
                .as_ref()
                .map_or_else(|| "removed".into(), graphics::Asset::choice),
            self.pack_start
                .as_ref()
                .map(|s| s.map_name.as_str())
                .or(self.chosen().map(|map| map.file.as_str()))
                .unwrap_or(""),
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
            let next_countdown = match self.mode_kind() {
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
        } else if self.is_killer_wasp() && self.not_ready().is_some() {
            self.status = Some(WASP_PROBLEMS.into());
        } else if self.is_team_versus() && self.not_ready().is_some() {
            self.status = Some(VERSUS_PROBLEMS.into());
        } else if self.set.is_none() && self.pack_start.is_none() {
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
        if self.workspace == Workspace::ArenaGraphicsEditor {
            // The pack's own arena, showing the assignments being made.
            let mut start = self.pack_start.clone()?;
            start.assignments = Some(self.assignment_list());
            start.extended = self.live_pictures();
            self.choosing = false;
            self.live_dirty = false;
            self.scan_animation_started = None;
            return Some(start);
        }
        let m = self.chosen()?;
        let set = self.sets.get(self.set?)?;
        let name = self.default_name();
        let mode_text = self.mode_text(&name)?;
        let mut start = Start {
            number: String::new(),
            assignments: None,
            crowns: false,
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
        self.graphics = None;
        self.live_dirty = false;
        self.scan_animation_started = None;
        Some(start)
    }

    /// [Edit Extended Graphics]: the graphics window, and at once the test
    /// arena when a map and settings file are chosen (owner, 2026-12-15).
    pub fn edit_graphics(&mut self) {
        self.open_graphics();
        if self.graphics.is_some()
            && self.scan.is_some()
            && (self.set.is_some() || self.pack_start.is_some())
        {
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
            self.live_pictures(),
            if self.is_base_duel() {
                self.warp_in_tiles.clone()
            } else {
                BTreeSet::new()
            },
        ))
    }

    /// The pictures the test arena draws with: the pack's own copies, and
    /// this PC's `extended graphics` folder for the assignments.
    fn live_pictures(&self) -> BTreeMap<String, Vec<u8>> {
        let mut out = self
            .pack_start
            .as_ref()
            .map(|s| s.extended.clone())
            .unwrap_or_default();
        out.extend(self.assignment_pictures());
        out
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

    /// Yes to "Save assignments and return...": the assignments and their
    /// pictures go into the chosen arena pack and its copies in zone
    /// crates (owner, 2026-12-16; never into a game mode). Back to the
    /// pack list, the pack still chosen. Returns the pack's path.
    pub fn save_assignments(&mut self) -> Result<PathBuf, String> {
        let row = self
            .pack
            .and_then(|i| self.packs.get(i))
            .cloned()
            .ok_or("Choose an arena pack first.")?;
        let list = self.assignment_list();
        crate::arena_builder::manage::save_pack_graphics(
            &self.base,
            &row.path,
            &list,
            &self.assignment_pictures(),
        )?;
        crate::freeze_log::event(format_args!(
            "graphics editor saved {} assignments into pack {}",
            list.len(),
            row.name
        ));
        self.unsaved = false;
        self.library_changed = true;
        self.graphics = None;
        self.packs = pack_rows(&self.base);
        self.pack = self.packs.iter().position(|p| p.path == row.path);
        self.return_to_picker();
        self.status = Some(format!("Saved the assignments into {}.", row.name));
        Ok(row.path)
    }

    /// No to "Save assignments and return...": back to the pack list
    /// without saving (owner, 2026-12-16); the pack's saved graphics
    /// come back.
    pub fn back_without_saving(&mut self) {
        crate::freeze_log::event(format_args!(
            "graphics editor: left the test arena without saving {} assignments",
            self.assigned_graphics.len()
        ));
        self.unsaved = false;
        self.graphics = None;
        self.return_to_picker();
    }

    /// The assignments, as the mode file writes them.
    fn assignment_list(&self) -> Vec<(Assignment, String)> {
        self.assigned_graphics
            .iter()
            .map(|(slot, asset)| (*slot, asset.choice()))
            .collect()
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
        let map_folder = self.folders.get(self.folder).map(|f| f.name.clone());
        let set = self.set.and_then(|i| self.sets.get(i));
        if self.is_killer_wasp() {
            self.wasp.as_ref()?.layout.as_ref()?;
            let rules = modes::wasp::rules::WaspRules {
                map: m.file.clone(),
                map_size: m.bytes.len() as u64,
                map_check: modes::baseduel::crc32(&m.bytes),
                map_folder,
                settings_folder: set.map(|s| s.folder.clone()),
                settings_file: set.map(|s| s.file_name.clone()),
                ..Default::default()
            };
            return Some(modes::wasp::rules::mode_text(name, &rules));
        }
        if self.is_team_versus() {
            let rules = modes::versus::VersusRules {
                map: m.file.clone(),
                map_size: m.bytes.len() as u64,
                map_check: modes::baseduel::crc32(&m.bytes),
                map_folder,
                settings_folder: set.map(|s| s.folder.clone()),
                settings_file: set.map(|s| s.file_name.clone()),
                ..self.versus.rules.clone()
            };
            return Some(modes::versus_rules::mode_text(name, &rules));
        }
        let mut rules = base_duel_rules(m, scan);
        // The settings file and maps folder go with the mode: the arena
        // builder locks them in (owner, 2026-12-15).
        rules.map_folder = map_folder;
        if let Some(set) = set {
            rules.settings_folder = Some(set.folder.clone());
            rules.settings_file = Some(set.file_name.clone());
        }
        Some(modes::baseduel::mode_text(name, &rules))
    }

    /// Save the scanned mode as `name` in `library/modes` of `base`.
    pub fn save(&mut self, base: &Path, name: &str) -> Result<PathBuf, String> {
        if let Some(why) = self.not_ready() {
            return Err(why.into());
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
        if let Some(why) = self.not_ready() {
            return Err(why.into());
        }
        // Graphics live in arena packs, not in modes (owner, 2026-12-16).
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

/// What the builder says when a map lacks regions Killer Wasp needs (they
/// are listed).
pub const WASP_PROBLEMS: &str = "This map isn't ready for Killer Wasp yet: see the red lines.";

/// The same for Team versus.
pub const VERSUS_PROBLEMS: &str = "Team versus can't be played on this map: see the red line.";

/// What the builder says when a map has no Base Duel points.
pub const NO_BASES: &str = "No base duel warp-in/tag points found on this map.";

#[cfg(test)]
mod tests {
    use super::*;
    use sim::settings::ShipKind;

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

    pub(super) fn base(name: &str) -> PathBuf {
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

    /// An arena pack `name` in `d`: SVS settings and map, a carry flag
    /// mode, and its own graphics `set`.
    pub(super) fn write_pack(
        d: &Path,
        name: &str,
        set: Option<Vec<(Assignment, String)>>,
    ) -> PathBuf {
        use crate::arena_builder::pack;
        let path = pack::path_for(d, name);
        let mut extended = BTreeMap::new();
        extended.insert("red/t.png".to_owned(), vec![1, 2]);
        pack::write(
            &path,
            &pack::ArenaPack {
                number: String::new(),
                name: name.into(),
                settings_name: "pub.conf".into(),
                settings: include_str!("../../../../assets/ships/svs.conf").into(),
                map_name: "svs.lvl".into(),
                map: include_bytes!("../../../../assets/maps/svs.lvl").to_vec(),
                mode_name: "vie-flags.mode".into(),
                mode: include_str!("../../../../assets/modes/vie-flags.mode").into(),
                graphics: None,
                from: [
                    "conf/pub/pub.conf".into(),
                    "Built-in/svs".into(),
                    "vie".into(),
                ],
                extended,
                assignments: set,
                crowns: false,
            },
        )
        .unwrap();
        path
    }

    fn taken() -> Vec<(Assignment, String)> {
        vec![(Assignment::FlagTaken, "red/t.png".to_owned())]
    }

    fn pack_editor(name: &str) -> (PathBuf, ModeBuilder) {
        let d = base(name);
        write_pack(&d, "Alpha", Some(taken()));
        write_pack(&d, "Beta", None);
        let b = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        (d, b)
    }

    #[test]
    fn editor_lists_packs_and_nothing_is_chosen() {
        let (_, b) = pack_editor("pack-list");
        let names: Vec<&str> = b.packs.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Alpha", "Beta"]);
        assert_eq!(
            b.packs[0].detail,
            "Standard VIE flag game, pub.conf, svs.lvl"
        );
        assert_eq!(b.pack, None);
        assert!(!b.can_edit_graphics());
    }

    #[test]
    fn choosing_a_pack_loads_its_assignments() {
        let (_, mut b) = pack_editor("pack-choose");
        b.choose_pack(0);
        assert_eq!(b.pack, Some(0));
        assert_eq!(
            b.assigned_graphic(Assignment::FlagTaken)
                .map(|a| a.choice()),
            Some("red/t.png".to_owned())
        );
        assert!(b.can_edit_graphics());
        assert!(!b.unsaved_graphics());
    }

    #[test]
    fn a_broken_pack_cant_be_chosen() {
        let (d, _) = pack_editor("pack-broken");
        let bad = crate::arena_builder::pack::path_for(&d, "Broken");
        std::fs::create_dir_all(bad.parent().unwrap()).unwrap();
        std::fs::write(&bad, b"not a zip").unwrap();
        let mut b = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        let i = b.packs.iter().position(|p| p.name == "Broken").unwrap();
        assert!(b.packs[i].problem.is_some());
        b.choose_pack(i);
        assert_eq!(b.pack, None);
        assert_eq!(b.status, b.packs[i].problem);
    }

    #[test]
    fn the_test_arena_is_the_pack() {
        let (d, mut b) = pack_editor("pack-preview");
        b.choose_pack(0);
        b.edit_graphics();
        let start = b.take_preview().expect("the test arena starts at once");
        assert_eq!(start.map_name, "svs.lvl");
        assert_eq!(
            start.pack,
            Some(crate::arena_builder::pack::path_for(&d, "Alpha"))
        );
        assert_eq!(start.assignments, Some(taken()));
        assert_eq!(start.extended.get("red/t.png"), Some(&vec![1, 2]));
    }

    #[test]
    fn saving_writes_the_pack_not_a_mode() {
        let (d, mut b) = pack_editor("pack-save");
        std::fs::create_dir_all(d.join("extended graphics/red")).unwrap();
        std::fs::write(d.join("extended graphics/red/won.png"), [9]).unwrap();
        b.choose_pack(1);
        b.edit_graphics();
        b.take_preview();
        b.set_graphic_choice(
            Assignment::FlagGameWon,
            graphics::Asset::from_choice("red/won.png"),
        )
        .unwrap();
        assert!(b.unsaved_graphics());
        b.save_assignments().unwrap();
        let p = crate::arena_builder::pack::read(&crate::arena_builder::pack::path_for(&d, "Beta"))
            .unwrap();
        assert_eq!(
            p.assignments,
            Some(vec![(Assignment::FlagGameWon, "red/won.png".to_owned())])
        );
        assert_eq!(p.extended.get("red/won.png"), Some(&vec![9]));
        assert!(!d.join("library/modes").exists(), "no game mode written");
        assert_eq!(
            b.status.as_deref(),
            Some("Saved the assignments into Beta.")
        );
        assert!(b.choosing && !b.unsaved_graphics());
        assert_eq!(b.pack, Some(1), "still chosen, its graphics reloaded");
        assert!(
            std::mem::take(&mut b.library_changed),
            "zone crates in memory are reloaded (review finding)"
        );
        assert!(b.assigned_graphic(Assignment::FlagGameWon).is_some());
    }

    #[test]
    fn base_duel_pack_offers_warp_in() {
        let d = base("pack-bd");
        let bdeg = include_bytes!("../../../../testdata/bdeg/bdeg.lvl");
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: bdeg.len() as u64,
            map_check: modes::baseduel::crc32(bdeg),
            bases: modes::bdscan::scan(&sim::map::TileMap::from_lvl(bdeg).unwrap()).bases,
            ..Default::default()
        };
        let path = write_pack(&d, "Duel", None);
        let mut p = crate::arena_builder::pack::read(&path).unwrap();
        p.mode = modes::baseduel::mode_text("BD", &rules);
        p.map = bdeg.to_vec();
        p.map_name = "bdeg.lvl".into();
        crate::arena_builder::pack::write(&path, &p).unwrap();
        let mut b = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        b.choose_pack(0);
        assert!(b.is_base_duel());
        assert!(!b.warp_in_tiles.is_empty());
        assert!(b.graphics_assignments().contains(&Assignment::WarpIn));
    }

    #[test]
    fn both_windows_open_with_nothing_chosen() {
        // Owner, 2026-12-15: no game mode, settings folder, settings file,
        // maps folder or map is picked on opening, even after earlier use;
        // the settings files and maps columns stay empty until a folder is
        // chosen.
        let d = base("nothing-chosen");
        let workspace = Workspace::GameModeBuilder;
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

    /// The graphics editor with a Base Duel pack "Duel" (bdeg) chosen;
    /// `deva/warp.png` is in the extended graphics folder.
    fn fork_in_editor(name: &str) -> (PathBuf, ModeBuilder) {
        let d = base(name);
        std::fs::create_dir_all(d.join("extended graphics/deva")).unwrap();
        std::fs::write(d.join("extended graphics/deva/warp.png"), [9, 9, 9]).unwrap();
        bd_pack(&d);
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        e.choose_pack(0);
        (d, e)
    }

    /// The pack "Duel": a Base Duel mode on bdeg, no graphics of its own.
    fn bd_pack(d: &Path) -> PathBuf {
        let bdeg = include_bytes!("../../../../testdata/bdeg/bdeg.lvl");
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: bdeg.len() as u64,
            map_check: modes::baseduel::crc32(bdeg),
            bases: modes::bdscan::scan(&sim::map::TileMap::from_lvl(bdeg).unwrap()).bases,
            ..Default::default()
        };
        let path = write_pack(d, "Duel", None);
        let mut p = crate::arena_builder::pack::read(&path).unwrap();
        p.mode = modes::baseduel::mode_text("BD", &rules);
        p.map = bdeg.to_vec();
        p.map_name = "bdeg.lvl".into();
        crate::arena_builder::pack::write(&path, &p).unwrap();
        path
    }

    /// The Duel pack's own graphics on disk.
    fn duel_graphics(d: &Path) -> Option<Vec<(Assignment, String)>> {
        crate::arena_builder::pack::read(&crate::arena_builder::pack::path_for(d, "Duel"))
            .unwrap()
            .assignments
    }

    #[test]
    fn clear_all_then_yes_stays_cleared() {
        let d = base("clear-stays");
        write_pack(&d, "Alpha", Some(taken()));
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        e.choose_pack(0);
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        draw::click(&mut e, draw::Click::ClearAllGraphics);
        draw::click(&mut e, draw::Click::ConfirmClearGraphics);
        assert!(e.assignment_list().is_empty());
        draw::click(&mut e, draw::Click::SaveGraphicsYes);
        let p =
            crate::arena_builder::pack::read(&crate::arena_builder::pack::path_for(&d, "Alpha"))
                .unwrap();
        assert_eq!(p.assignments, Some(vec![]));
        let mut e = ModeBuilder::new(&d, Workspace::ArenaGraphicsEditor);
        e.choose_pack(0);
        assert!(e.assignment_list().is_empty() && !e.unsaved_graphics());
        std::fs::remove_dir_all(d).unwrap();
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
        assert_eq!(duel_graphics(&d), None, "nothing saved yet");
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
    fn no_goes_back_to_the_pack_list_without_saving() {
        // Owner, 2026-12-16: [No] on "Save assignments and return to main
        // Arena Extended graphics editor window?" returns to the main
        // window; nothing is saved.
        let (d, mut e) = fork_in_editor("no");
        draw::click(&mut e, draw::Click::EditGraphics);
        e.take_preview().unwrap();
        e.set_graphic_choice(Assignment::WarpIn, Some(warp()))
            .unwrap();
        draw::click(&mut e, draw::Click::SaveGraphicsNo);
        assert!(e.choosing && e.graphics.is_none(), "the pack list");
        assert_eq!(e.pack, Some(0), "the pack still chosen");
        assert!(e.assigned_graphic(Assignment::WarpIn).is_none());
        assert!(!e.unsaved_graphics());
        assert_eq!(duel_graphics(&d), None, "nothing saved");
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
        assert_eq!(duel_graphics(&d), None, "nothing written on leaving");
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
    fn flies_with_the_chosen_settings() {
        let d = base("set");
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        let text = "[Spawn]\nTeam0-X=512\nTeam0-Y=512\n";
        std::fs::write(d.join("conf/bd/bdeg.conf"), text).unwrap();
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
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
        let mut b = opened(ModeBuilder::new(&d, Workspace::GameModeBuilder));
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
    fn killer_wasp_is_built_from_its_map() {
        let d = base("wasp");
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        assert_eq!(
            b.mode_names().collect::<Vec<_>>(),
            ["Base Duel", "Killer Wasp", "Team versus"]
        );
        b.choose_mode(1);
        pick_set(&mut b, "Built-in", "Killer Wasp");
        // A map without its regions: said, and neither flown nor saved.
        pick(&mut b, "bd", "bdeg");
        assert!(b.wasp.as_ref().is_some_and(|w| !w.problems.is_empty()));
        b.request_preview();
        assert!(b.take_preview().is_none());
        assert_eq!(b.status.as_deref(), Some(WASP_PROBLEMS));
        assert!(b.save(&d, "Wasps").is_err());
        // The game's own map: everything is there.
        pick(&mut b, "Built-in", "killer-wasp");
        assert_eq!(b.not_ready(), None);
        b.request_preview();
        let start = b.take_preview().expect("the arena to fly");
        assert_eq!(start.settings_name, "killer-wasp.conf");
        let file = b.save(&d, "Wasps").unwrap();
        let saved = modes::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
        let modes::ModeKind::KillerWasp(r) = saved.kind else {
            panic!("not Killer Wasp")
        };
        assert!(r.fits_map("killer-wasp.lvl", &start.map));
        assert_eq!(r.settings_file.as_deref(), Some("killer-wasp.conf"));
        // Back to Base Duel: nothing of it is left.
        b.choose_mode(0);
        assert!(b.wasp.is_none() && b.is_base_duel());
        let (g, _) = crate::game::Game::arena(&start, sim::settings::ShipKind::Spider).unwrap();
        assert!(g.mode.wasp().is_some_and(|w| w.layout().is_some()));
    }

    /// Team versus on one's own map (owner, 2026-12-31): the scan finds the
    /// start spots, the rules are clicked, played by and saved.
    #[test]
    fn team_versus_is_paired_with_a_map() {
        use super::draw::{click, Click};
        let rule = |key: &str| {
            let of = |k: &modes::versus_rules::Knob| k.key == key;
            modes::versus_rules::KNOBS.iter().position(of).unwrap()
        };
        let d = base("versus");
        // An arena of one's own: a box with two walls in it, no regions.
        let mut map = sim::map::TileMap::empty();
        for i in 0..=200 {
            for (x, y) in [
                (412 + i, 412),
                (412 + i, 612),
                (412, 412 + i),
                (612, 412 + i),
            ] {
                map.set(x, y, 1);
            }
        }
        std::fs::write(d.join("maps/bd/box.lvl"), map.to_lvl()).unwrap();
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        b.choose_mode(2);
        pick(&mut b, "bd", "box");
        assert_eq!(b.not_ready(), None);
        pick_set(&mut b, "Built-in", "Team versus");
        let Some(Ok(s)) = &b.versus.starts else {
            panic!("{:?}", b.versus.starts)
        };
        assert_eq!(s.pairs.len(), 4);
        for spot in s.pairs.iter().flat_map(|p| p.spots) {
            assert!((413..612).contains(&spot.x) && (413..612).contains(&spot.y));
        }
        b.request_preview();
        let start = b.take_preview().expect("the arena to fly");
        let (mut g, _) = crate::game::Game::arena(&start, ShipKind::Warbird).unwrap();
        // 2v2 with one life, set while flying.
        for _ in 0..2 {
            click(&mut b, Click::Rule(rule("pilots per team"), false));
            click(&mut b, Click::Rule(rule("lives"), false));
        }
        let rules = b.versus.take_rules().unwrap();
        assert_eq!((rules.size, rules.lives), (2, 1));
        assert!(b.versus.take_rules().is_none(), "only once");
        g.mode.versus_mut().unwrap().set_rules(rules);
        click(&mut b, Click::Spot(0, 1));
        let (x, y) = b.versus.take_look().unwrap();
        assert!(x > 512 && y > 512, "lower right");
        // Bots come by themselves, and both teams begin at opposite places.
        assert!(g.mode_command("?next"));
        let mut n = 0;
        while !g.mode_out.contains(&modes::Out::RoundStarted) {
            g.mode_out.clear();
            let left = n % 20 < 10;
            g.run_tick(sim::ship::Input {
                left,
                ..sim::ship::Input::NONE
            });
            n += 1;
            assert!(n < 6000, "never begins");
        }
        let teams: Vec<(u16, i64, i64)> = (g.world.players.iter())
            .filter(|p| !p.left && !p.spectating)
            .map(|p| {
                let t = |v: i64| v / sim::UNITS_PER_TILE;
                (p.frequency, t(p.ship.x), t(p.ship.y))
            })
            .collect();
        assert_eq!(teams.len(), 4, "{teams:?}");
        for a in &teams {
            for b in &teams {
                let far = (a.1 - b.1).abs().max((a.2 - b.2).abs());
                assert_eq!(far > 100, a.0 != b.0, "{teams:?}");
            }
        }
        // Saved for this map, with these rules.
        let file = b.save(&d, "My 2v2").unwrap();
        let saved = modes::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
        let modes::ModeKind::TeamVersus(r) = saved.kind else {
            panic!("not Team versus")
        };
        assert!(r.fits_map("box.lvl", &start.map));
        assert_eq!((r.size, r.lives), (2, 1));
        assert_eq!(r.settings_file.as_deref(), Some("versus.conf"));
        // Another time its rules can be taken over.
        let mut b = ModeBuilder::new(&d, Workspace::GameModeBuilder);
        b.choose_mode(2);
        click(&mut b, Click::RulesFrom);
        assert_eq!((b.versus.rules.size, b.versus.rules.lives), (2, 1));
        click(&mut b, Click::RulesFrom);
        assert_eq!(b.versus.rules, Default::default());
        std::fs::remove_dir_all(d).unwrap();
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
