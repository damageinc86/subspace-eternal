//! Engineering > Arena builder (owner, 2026-12-09): choose a game mode, a
//! compatible settings file and a map, fly the arena live with the mode
//! running, adjust its arena settings, and build an `.arena` pack holding
//! its own copies of the three.
//! Design: `docs/superpowers/specs/2026-12-09-arena-builder-design.md`.

pub(crate) mod manage;
pub mod maps;
pub mod pack;
pub mod picker;
pub mod zip;

use crate::game::Game;
use crate::mode_editor::compat;
use crate::settings_panel::{Field, Host, Panel, Prompt};
use crate::ship_editor::conf_doc::ConfDoc;
use crate::ship_editor::info::Owner;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(crate) const SAVE_PACK_QUESTION: &str = "Saving new changes to an existing arena pack will update every instance of that pack in any zone crate that currently uses it.  Are you sure you want to save this pack?";

/// What the arena builder goes into the map with: the mode, the settings
/// and the map (copies), and the pack when one was opened.
#[derive(Clone, Debug)]
pub struct Start {
    /// The arena's hidden number (`pack::ArenaPack::number`).
    pub number: String,
    /// File names as they go into the pack ("vie-turf.mode", "pub.conf",
    /// "jav.lvl") and their contents.
    pub mode_name: String,
    pub mode_text: String,
    pub settings_name: String,
    pub settings_text: String,
    pub map_name: String,
    pub map: Vec<u8>,
    /// The pack these came from, if one was opened.
    pub pack: Option<PathBuf>,
    /// The mode's picture pack, when it came in a pack.
    pub graphics: Option<(String, crate::library::PackFiles)>,
    /// Where the settings, map and mode were copied from.
    pub from: [String; 3],
    /// The extended graphics' pictures (name `folder/file` → PNG).
    pub extended: BTreeMap<String, Vec<u8>>,
    /// A pack's own extended graphics list (owner, 2026-12-16); None for
    /// a fresh arena, whose graphics come from its mode's lines.
    pub assignments: Option<Vec<(modes::baseduel::GraphicSlot, String)>>,
}

/// The picture pack's files as they go into an `.arena` (pack.txt first).
fn graphics_files(p: &crate::library::PackFiles) -> BTreeMap<String, Vec<u8>> {
    let mut out = p.files.clone();
    out.insert(
        "pack.txt".into(),
        modes::pack::write_pack(&p.pack).into_bytes(),
    );
    out
}

/// What the builder starts with for an opened pack: its own copies.
pub fn start_from_pack(path: &Path) -> Result<Start, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("Couldn't read {}: {e}", path.display()))?;
    start_from_bytes(&bytes, Some(path))
}

/// [`start_from_pack`] for a pack's bytes (a pack inside a zone crate:
/// `path` None).
pub fn start_from_bytes(bytes: &[u8], path: Option<&Path>) -> Result<Start, String> {
    let p = pack::read_bytes(bytes)?;
    sim::map::TileMap::from_lvl(&p.map)
        .map_err(|_| format!("The map {} in this .arena can't be read.", p.map_name))?;
    let mode = modes::parse(&p.mode).map_err(|e| {
        format!(
            "The game mode {} in this .arena can't be read: {e}",
            p.mode_name
        )
    })?;
    if let modes::ModeKind::BaseDuel(r) = &mode.kind {
        if !r.fits_map(&p.map_name, &p.map) {
            return Err(format!(
                "This .arena's map doesn't match its Base Duel mode (built for {}).",
                r.map
            ));
        }
    }
    let assignments = Some(p.graphics_in_force());
    let graphics = match p.graphics {
        Some((name, mut files)) => {
            let txt = files
                .remove("pack.txt")
                .ok_or("The pictures in this .arena have no pack.txt.")?;
            let pack = modes::pack::parse_pack(&String::from_utf8_lossy(&txt))
                .map_err(|e| format!("The pictures in this .arena: pack.txt {e}"))?;
            Some((name, crate::library::PackFiles { pack, files }))
        }
        None => None,
    };
    Ok(Start {
        number: p.number,
        mode_name: p.mode_name,
        mode_text: p.mode,
        settings_name: p.settings_name,
        settings_text: p.settings,
        map_name: p.map_name,
        map: p.map,
        pack: path.map(Path::to_owned),
        graphics,
        from: p.from,
        extended: p.extended,
        assignments,
    })
}

/// Settings that change the kind of flag game: editing one restarts it.
const RESTARTS: [&str; 3] = ["FlagMode", "MaxFlags", "CarryFlags"];

/// The wait a new player has before seeing or touching flags.
const FLAG_WAIT: &str = "EnterGameFlaggingDelay";

/// An edit of the flag wait counts at once in the arena builder (owner,
/// 2026-12-16): your wait becomes the new value.
fn set_flag_wait(game: &mut Game, value: &str) {
    let ticks = value
        .trim()
        .parse::<i64>()
        .unwrap_or(0)
        .clamp(0, u32::MAX as i64) as u32;
    game.player_mut().flagging_delay = ticks;
    crate::freeze_log::event(format_args!("arena builder: flag wait now {ticks} ticks"));
}

/// The arena builder inside the map: the shared panel (arena sections),
/// the arena's mode, and its pack once built or opened.
pub struct ArenaBuilder {
    pub panel: Panel,
    pub start: Start,
    pub mode: modes::Mode,
    /// The pack being edited (set by Build arena pack or by opening one).
    pub pack: Option<PathBuf>,
    pub warnings: Vec<String>,
    /// The program folder (`arenas\` lives there).
    base: PathBuf,
    /// The name being typed is the new arena's (not a settings file's).
    naming_pack: bool,
    /// The settings file on disk this arena was forked from (never
    /// replaced by Save as).
    original_settings: Option<PathBuf>,
    /// A saved pack may have changed the zone crate library.
    pub library_changed: bool,
}

impl std::ops::Deref for ArenaBuilder {
    type Target = Panel;
    fn deref(&self) -> &Panel {
        &self.panel
    }
}

impl std::ops::DerefMut for ArenaBuilder {
    fn deref_mut(&mut self) -> &mut Panel {
        &mut self.panel
    }
}

impl ArenaBuilder {
    /// Open the builder on `start` (`warnings` from [`Game::arena`]);
    /// `base` is the program folder.
    pub fn open(start: Start, warnings: Vec<String>, base: &Path) -> ArenaBuilder {
        let mode = modes::parse(&start.mode_text).unwrap_or_else(|_| modes::Mode::none());
        let stem = start
            .settings_name
            .strip_suffix(".conf")
            .unwrap_or(&start.settings_name)
            .to_owned();
        let mut panel = Panel::new(stem, ConfDoc::parse(&start.settings_text), Owner::Arena);
        panel.composition_dirty = start.pack.as_deref().is_some_and(|path| {
            start_from_pack(path).map_or(true, |saved| {
                saved.mode_name != start.mode_name
                    || saved.mode_text != start.mode_text
                    || saved.settings_name != start.settings_name
                    || saved.settings_text != start.settings_text
                    || saved.map_name != start.map_name
                    || saved.map != start.map
                    || saved.from != start.from
            })
        });
        panel.lead = Some(("Game mode".into(), vec!["Flag", "Periodic"]));
        let first = panel.section_list().first().map_or(0, |r| r.index);
        panel.select(first);
        crate::freeze_log::event(format_args!(
            "arena builder opened: mode {}, settings {}, map {}{}",
            start.mode_name,
            start.settings_name,
            start.map_name,
            start
                .pack
                .as_ref()
                .map(|p| format!(", pack {}", p.display()))
                .unwrap_or_default()
        ));
        let mut b = ArenaBuilder {
            panel,
            start,
            mode,
            pack: None,
            warnings,
            base: base.to_owned(),
            naming_pack: false,
            original_settings: None,
            library_changed: false,
        };
        b.original_settings = settings_file_of(&b.start.from[0], base);
        b.pack = b.start.pack.clone();
        let mut notes = b.warnings.clone();
        if let Err(e) = b.fits() {
            notes.insert(0, e);
        }
        if !notes.is_empty() {
            b.panel.status = Some(notes.join(" "));
        }
        b
    }

    /// Whether the settings fit the arena's mode; the reason if not.
    pub fn fits(&self) -> Result<(), String> {
        match compat::summary(&compat::problems(&self.mode.kind, &self.panel.doc)) {
            None => Ok(()),
            Some(r) => Err(format!("These settings don't fit {}: {r}.", self.mode.name)),
        }
    }

    fn to_pack(&self, name: &str) -> pack::ArenaPack {
        let graphics = crate::extended::graphics_of(&self.mode, &self.start);
        pack::ArenaPack {
            number: self.start.number.clone(),
            name: name.to_owned(),
            settings_name: self.start.settings_name.clone(),
            settings: self.panel.doc.text(),
            map_name: self.start.map_name.clone(),
            map: self.start.map.clone(),
            mode_name: self.start.mode_name.clone(),
            mode: self.start.mode_text.clone(),
            graphics: self
                .start
                .graphics
                .as_ref()
                .map(|(n, p)| (n.clone(), graphics_files(p))),
            from: self.start.from.clone(),
            // The pack keeps its own graphics list (owner, 2026-12-16).
            extended: crate::extended::pictures_used(&graphics, &self.start.extended),
            assignments: Some(graphics),
        }
    }

    /// The pack's name (its folder's).
    fn pack_name(&self) -> String {
        self.pack
            .as_ref()
            .and_then(|p| p.file_stem())
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    /// Find the actual existing pack path, case-insensitively, so an
    /// approved replacement never creates a second differently cased folder.
    fn existing_pack(&self, name: &str) -> Result<Option<PathBuf>, String> {
        let entries = match pack::arenas_dir(&self.base).read_dir() {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("Couldn't read arena packs: {e}")),
        };
        for entry in entries {
            let entry = entry.map_err(|e| e.to_string())?;
            let existing = entry.file_name().to_string_lossy().into_owned();
            if existing.to_lowercase() != name.to_lowercase() {
                continue;
            }
            let path = entry.path().join(format!("{existing}.arena"));
            if path.is_file() {
                return Ok(Some(path));
            }
            // Never overwrite a directory or unrelated file.
            return Err("An arena with that name already exists.".into());
        }
        Ok(None)
    }

    /// Build a new pack without overwriting an existing one.
    pub fn build(&mut self, name: &str) -> Result<PathBuf, String> {
        self.build_named(name, false)
    }

    fn build_named(&mut self, name: &str, overwrite: bool) -> Result<PathBuf, String> {
        crate::ship_editor::sets::valid_name(name)
            .map_err(|e| e.replace("the set", "the arena"))?;
        let path = match self.existing_pack(name)? {
            Some(path) if overwrite => path,
            Some(_) => return Err("An arena with that name already exists.".into()),
            None => pack::path_for(&self.base, name),
        };
        self.fits()?;
        // Saved under another name it is another arena.
        if self.start.number.is_empty() || self.pack.as_ref() != Some(&path) {
            self.start.number = crate::zonecrate::new_number();
        }
        let actual_name = path.file_stem().and_then(|s| s.to_str()).unwrap_or(name);
        let p = self.to_pack(actual_name);
        if overwrite && path.is_file() {
            manage::save(&self.base, &path, &p)?;
            self.library_changed = true;
        } else {
            pack::write(&path, &p)?;
        }
        self.log_pack(if overwrite { "overwritten" } else { "built" }, &path, &p);
        self.pack = Some(path.clone());
        self.panel.mark_saved();
        self.panel.status = Some(format!("Saved the arena pack {actual_name}."));
        Ok(path)
    }

    fn save_named(&mut self, name: &str, overwrite: bool) -> Result<(), String> {
        crate::ship_editor::sets::valid_name(name)?;
        self.fits()?;
        let new_settings = format!("{name}.conf");
        // The new settings file also goes beside the file it was forked
        // from (owner, 2026-12-15), never over that original.
        let target = (!self.naming_pack).then(|| self.settings_target(name));
        if let (Some(t), Some(o)) = (&target, &self.original_settings) {
            if same_file(t, o) {
                return Err(format!(
                    "{new_settings} is the settings file this arena was made from: it is never replaced. Type a new name."
                ));
            }
        }
        let collision = if self.naming_pack {
            self.existing_pack(name)?.is_some()
        } else {
            self.start.settings_name.eq_ignore_ascii_case(&new_settings)
                || target.as_deref().is_some_and(file_exists_any_case)
        };
        if collision && !overwrite {
            self.panel.prompt = Some(Prompt::Overwrite);
            self.panel.typing = Some(Field::SaveAs(name.to_owned()));
            return Err("Confirm overwrite first.".into());
        }
        if self.naming_pack {
            if overwrite {
                self.build_named(name, true)?;
            } else {
                self.build(name)?;
            }
            self.naming_pack = false;
            return Ok(());
        }
        let target = target.expect("settings are being named");
        let old_name = self.start.settings_name.clone();
        let old_label = self.panel.name.clone();
        let old_from = self.start.from[0].clone();
        self.start.settings_name = new_settings;
        self.panel.name = name.to_owned();
        self.start.from[0] = told_as(&target, &self.base);
        let old_mode_text = self.start.mode_text.clone();
        let restore = |b: &mut Self| {
            b.start.settings_name = old_name.clone();
            b.panel.name = old_label.clone();
            b.start.from[0] = old_from.clone();
            b.start.mode_text = old_mode_text.clone();
        };
        if let Err(e) = self.write_settings_copy(&target) {
            restore(self);
            return Err(e);
        }
        if let Err(e) = self.fork_follows(&target) {
            restore(self);
            return Err(e);
        }
        let shown = target
            .strip_prefix(&self.base)
            .unwrap_or(&target)
            .display()
            .to_string();
        if self.pack.is_some() {
            if let Err(e) = self.rewrite() {
                restore(self);
                return Err(e);
            }
            self.panel.status = Some(format!(
                "The arena's settings file is now {name}.conf (also saved as {shown})."
            ));
        } else {
            // Retain the edited document and selected name even if the
            // player cancels this next dialog and resumes flying.
            self.naming_pack = true;
            self.panel.typing = Some(Field::SaveAs(String::new()));
            self.panel.status = Some(format!(
                "Saved {shown}; the arena will use {name}.conf. Now type a name for the arena."
            ));
        }
        Ok(())
    }

    /// Where Save as puts settings file `name`: beside the file the arena's
    /// settings came from, or for the game's built-in ones in a folder of
    /// its own in `conf\` (as the arena picker's copies).
    fn settings_target(&self, name: &str) -> PathBuf {
        match settings_file_of(&self.start.from[0], &self.base)
            .as_deref()
            .and_then(Path::parent)
        {
            Some(folder) => folder.join(format!("{name}.conf")),
            None => self
                .base
                .join("conf")
                .join(name)
                .join(format!("{name}.conf")),
        }
    }

    /// The owner's own Base Duel mode now locks in the settings file just
    /// saved at `target` (owner, 2026-12-15: the final pack built from the
    /// fork keeps these edits), and so does this arena's copy of it.
    /// Built-in modes and other kinds of mode are left alone.
    fn fork_follows(&mut self, target: &Path) -> Result<(), String> {
        if !matches!(self.mode.kind, modes::ModeKind::BaseDuel(_)) {
            return Ok(());
        }
        let file = target
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let folder = target
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.start.mode_text = modes::baseduel::set_settings(&self.start.mode_text, &folder, &file);
        let own = crate::mode_editor::files::list(&self.base)
            .into_iter()
            .find(|m| m.own.is_some() && m.name.eq_ignore_ascii_case(&self.mode.name));
        if let Some(entry) = own {
            let text = modes::baseduel::set_settings(&entry.text, &folder, &file);
            crate::mode_editor::files::overwrite(&self.base, &text, &entry.name)?;
            crate::freeze_log::event(format_args!(
                "game mode {} now uses settings {folder}/{file}",
                entry.name
            ));
        }
        Ok(())
    }

    /// The settings file on disk the arena uses now (`None`: the game's
    /// built-in settings, or the file is gone).
    fn settings_in_use(&self) -> Option<PathBuf> {
        settings_file_of(&self.start.from[0], &self.base)
    }

    /// Write the edits over the settings file in use (owner, 2026-12-16:
    /// asked first). Returns the file as shown to the player.
    fn overwrite_settings_file(&mut self) -> Result<String, String> {
        let target = self
            .settings_in_use()
            .ok_or("These are the game's built-in settings: use Save as instead.")?;
        self.fits()?;
        self.write_settings_copy(&target)?;
        Ok(target
            .strip_prefix(&self.base)
            .unwrap_or(&target)
            .display()
            .to_string())
    }

    fn write_settings_copy(&self, target: &Path) -> Result<(), String> {
        let fail = |e: std::io::Error| format!("Couldn't save {}: {e}", target.display());
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir).map_err(fail)?;
        }
        std::fs::write(target, self.panel.doc.text()).map_err(fail)?;
        crate::freeze_log::event(format_args!(
            "arena builder saved settings file {}",
            target.display()
        ));
        Ok(())
    }

    fn submit_name(&mut self, name: &str, overwrite: bool) -> Result<(), String> {
        let result = self.save_named(name, overwrite);
        if let Err(e) = &result {
            self.panel.status = Some(e.clone());
            self.panel.typing = Some(Field::SaveAs(name.to_owned()));
        }
        result
    }

    fn log_pack(&self, what: &str, path: &Path, p: &pack::ArenaPack) {
        crate::freeze_log::event(format_args!(
            "arena pack {what}: {} ({}, {}, {}{})",
            path.display(),
            p.settings_name,
            p.map_name,
            p.mode_name,
            p.graphics
                .as_ref()
                .map(|(g, _)| format!(", pictures {g}"))
                .unwrap_or_default()
        ));
    }

    /// Rewrite the open pack.
    fn rewrite(&mut self) -> Result<(), String> {
        let path = self.pack.clone().ok_or("No arena pack is open.")?;
        self.fits()?;
        let p = self.to_pack(&self.pack_name());
        manage::save(&self.base, &path, &p)?;
        self.library_changed = true;
        self.log_pack("saved", &path, &p);
        self.panel.mark_saved();
        Ok(())
    }
}

impl Host for ArenaBuilder {
    fn panel(&self) -> &Panel {
        &self.panel
    }

    fn panel_mut(&mut self) -> &mut Panel {
        &mut self.panel
    }

    fn extra_buttons(&self) -> Vec<(u8, &'static str, bool)> {
        Vec::new()
    }

    /// The arena's game mode, on the strip's second line.
    fn extra_label(&self) -> String {
        if self.pack.is_some() {
            format!("Game mode: {} (in this pack)", self.mode.name)
        } else {
            format!("Game mode: {}", self.mode.name)
        }
    }

    fn extra_pressed(&mut self, _game: &mut Game, _id: u8) {}

    fn save_label(&self) -> &'static str {
        if self.pack.is_some() {
            "Save pack"
        } else {
            "Build arena pack"
        }
    }

    fn save_as_label(&self) -> &'static str {
        "Save arena specific changes to new settings file?"
    }

    fn separate_save_as(&self) -> bool {
        true
    }

    fn overwrite_question(&self) -> &'static str {
        if self.naming_pack {
            "Overwrite existing arena pack?"
        } else {
            "Overwrite existing settings file?"
        }
    }

    fn confirm_overwrite(&mut self, name: &str) -> Result<(), String> {
        self.submit_name(name, true)
    }

    /// Owner, 2026-12-16: beside Save as, for a settings file of his own
    /// (not the game's built-in ones).
    fn overwrite_original_label(&self) -> Option<&'static str> {
        self.settings_in_use().map(|_| "Overwrite existing file?")
    }

    /// Owner, 2026-12-16: leaving with unsaved edits offers "Save
    /// (Overwrite existing file)" (no pack open yet).
    fn unsaved_save_overwrites(&self) -> bool {
        self.pack.is_none() && self.settings_in_use().is_some()
    }

    fn overwrite_original(&mut self) -> Result<(), String> {
        let result = self.overwrite_settings_file();
        self.panel.status = Some(match &result {
            // An open pack keeps its own copy until Save pack.
            Ok(shown) if self.pack.is_some() => format!(
                "Saved over {shown}. The arena pack still has the old settings: click Save pack."
            ),
            // Owner, 2026-12-16: nothing left unsaved (no asterisk, Exit
            // doesn't ask).
            Ok(shown) => {
                self.panel.mark_saved();
                format!("Saved over {shown}.")
            }
            Err(e) => e.clone(),
        });
        result.map(|_| ())
    }

    fn cancel_name_to_editor(&self) -> bool {
        true
    }

    fn name_prompt(&self) -> &'static str {
        if self.naming_pack {
            "Name of the arena:"
        } else {
            "Name of the new settings file (kept in the arena pack):"
        }
    }

    /// The mode's limits for its flag values.
    fn limits(&self, section: &str, key: &str) -> Option<(i64, i64)> {
        compat::SECTIONS
            .iter()
            .any(|s| s.eq_ignore_ascii_case(section))
            .then(|| compat::limits(&self.mode.kind, section, key))
    }

    fn changed(&mut self, game: &mut Game, section: &str, key: &str, old: &str, new: &str) {
        game.set_setting(section, key, new);
        crate::freeze_log::event(format_args!(
            "arena builder edit {section} {key} {old} -> {new}"
        ));
        if section.eq_ignore_ascii_case("Flag") && key.eq_ignore_ascii_case(FLAG_WAIT) {
            set_flag_wait(game, new);
        }
        if section.eq_ignore_ascii_case("Flag")
            && RESTARTS.iter().any(|k| k.eq_ignore_ascii_case(key))
        {
            game.restart_flag_game();
            self.panel.status = Some("Flag game restarted.".into());
            crate::freeze_log::event("arena builder: flag game restarted");
        }
    }

    fn section_chosen(&mut self, _game: &mut Game, _section: &str) {}

    fn save_confirmation(&self) -> Option<&'static str> {
        self.pack.is_some().then_some(SAVE_PACK_QUESTION)
    }

    /// Save pack, or (a new arena) ask for its name first.
    fn save(&mut self) -> Result<(), String> {
        if let Err(e) = self.fits() {
            self.panel.status = Some(e.clone());
            return Err(e);
        }
        if self.pack.is_none() {
            self.naming_pack = true;
            let leaving = self.panel.prompt.is_some();
            self.panel.typing = Some(Field::SaveAs(String::new()));
            self.panel.leave_after_save_as = leaving;
            let e = "Type a name for the arena.".to_owned();
            self.panel.status = Some(e.clone());
            return Err(e);
        }
        match self.rewrite() {
            Ok(()) => {
                self.panel.status = Some("Saved the arena pack.".into());
                Ok(())
            }
            Err(e) => {
                self.panel.status = Some(e.clone());
                Err(e)
            }
        }
    }

    /// The arena's name (after Build arena pack), or a new name for the
    /// arena's settings file, kept inside the pack and saved beside the
    /// file it was forked from (owner, 2026-12-15).
    fn save_as(&mut self, name: &str) -> Result<(), String> {
        self.submit_name(name, false)
    }

    fn reverted(&mut self, game: &mut Game, changed: &[(String, String)]) {
        if changed
            .iter()
            .any(|(s, k)| s.eq_ignore_ascii_case("Flag") && k.eq_ignore_ascii_case(FLAG_WAIT))
        {
            let back = self
                .panel
                .doc
                .get("Flag", FLAG_WAIT)
                .unwrap_or("0")
                .to_owned();
            set_flag_wait(game, &back);
        }
        crate::freeze_log::event("arena builder reverted");
    }

    /// Save as names the settings file, whatever was typed before.
    fn save_as_started(&mut self) {
        self.naming_pack = false;
    }
}

/// The settings file named by a pack's "from settings" (`from`), if it is
/// a file on disk (a path, or one relative to the program folder `base`).
fn settings_file_of(from: &str, base: &Path) -> Option<PathBuf> {
    let p = PathBuf::from(from);
    let p = if p.is_absolute() { p } else { base.join(p) };
    // An older pack tells the whole path, of a game that was moved since or
    // of another computer: then the part below the game folder counts.
    let here = || base.join(crate::lan::files::below_game_folder(from));
    [p, here()].into_iter().find(|p| p.is_file())
}

/// `file` as a pack names where it came from: below the program folder
/// `base`, so that it holds wherever the game is (and nobody who gets the
/// pack learns where that was).
pub fn told_as(file: &Path, base: &Path) -> String {
    match file.strip_prefix(base) {
        Ok(p) => p.to_string_lossy().replace('\\', "/"),
        Err(_) => file.display().to_string(),
    }
}

/// The same file: the same folder on disk (however the path is spelled,
/// `\` or `/`) and the same name in any letter case (Windows ignores it).
fn same_file(a: &Path, b: &Path) -> bool {
    let folder = |p: &Path| p.parent().and_then(|d| std::fs::canonicalize(d).ok());
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_lowercase());
    name(a).is_some() && name(a) == name(b) && folder(a).is_some() && folder(a) == folder(b)
}

/// Whether `path` names a file that exists, in any letter case.
fn file_exists_any_case(path: &Path) -> bool {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return false;
    };
    let low = name.to_string_lossy().to_lowercase();
    std::fs::read_dir(dir).is_ok_and(|rd| {
        rd.flatten()
            .any(|e| e.file_name().to_string_lossy().to_lowercase() == low)
    })
}

/// Take out the mode's warp spots that aren't open space on `map`, so
/// nobody is warped into a wall (Claude's call); one warning per spot.
pub fn drop_blocked_warps(mode: &mut modes::Mode, map: &sim::map::TileMap) -> Vec<String> {
    let modes::ModeKind::Turf(rules) = &mut mode.kind else {
        return Vec::new();
    };
    let mut warnings = Vec::new();
    for list in [&mut rules.first_warp, &mut rules.start_warp] {
        list.retain(|&(_, x, y)| {
            let open = !map.is_solid(x, y);
            if !open {
                warnings.push(format!("warp spot {x}, {y} is inside a wall on this map"));
            }
            open
        });
    }
    warnings
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::Game;
    use crate::settings_panel::panel::{self, PanelAction};
    use crate::settings_panel::{Host, Row};
    use sim::settings::ShipKind;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-ab-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn svs_start() -> Start {
        Start {
            number: String::new(),
            assignments: None,
            mode_name: "vie-flags.mode".into(),
            mode_text: include_str!("../../../../assets/modes/vie-flags.mode").into(),
            settings_name: "pub.conf".into(),
            settings_text: include_str!("../../../../assets/ships/svs.conf").into(),
            map_name: "svs.lvl".into(),
            map: include_bytes!("../../../../assets/maps/svs.lvl").to_vec(),
            pack: None,
            graphics: None,
            from: [
                "conf/pub/pub.conf".into(),
                "Built-in/svs".into(),
                "Standard VIE flag game".into(),
            ],
            extended: Default::default(),
        }
    }

    fn open(start: Start, base: &std::path::Path) -> (Game, ArenaBuilder) {
        let (g, w) = Game::arena(&start, ShipKind::Warbird).unwrap();
        (g, ArenaBuilder::open(start, w, base))
    }

    #[test]
    fn flag_values_stay_inside_the_mode() {
        let d = scratch("limits");
        let (mut g, mut b) = open(svs_start(), &d);
        b.set_value_in(&mut g, "Flag", "MaxFlags", "0").unwrap();
        b.set_value_in(&mut g, "Flag", "FlagMode", "2").unwrap();
        assert_eq!(b.panel.doc.get("Flag", "MaxFlags"), Some("1"));
        assert_eq!(b.panel.doc.get("Flag", "FlagMode"), Some("0"));
        assert_eq!(b.fits(), Ok(()));
        assert!(b
            .set_value_in(&mut g, "Warbird", "MaximumSpeed", "1")
            .is_err());
    }

    /// A start whose mode names a warp-in picture (and one for another
    /// map), with the pictures in hand.
    fn start_with_pictures() -> Start {
        let mut s = svs_start();
        s.mode_text = modes::set_extended(
            &s.mode_text,
            Some("Built-in/svs"),
            &[(
                modes::baseduel::GraphicSlot::FlagClaimed,
                "deva/claim.png".into(),
            )],
        );
        s.mode_text = modes::set_extended(
            &s.mode_text,
            Some("jav/other.lvl"),
            &[(
                modes::baseduel::GraphicSlot::FlagTaken,
                "deva/other.png".into(),
            )],
        );
        s.extended.insert("deva/claim.png".into(), vec![7, 7]);
        s.extended.insert("deva/other.png".into(), vec![8]);
        s
    }

    #[test]
    fn building_a_pack_carries_the_modes_graphics() {
        // Owner, 2026-12-16: graphics live in the pack; a mode's old
        // lines for this map become the pack's own list.
        let d = scratch("carry-graphics");
        let (_, mut b) = open(start_with_pictures(), &d);
        let path = b.build("A").unwrap();
        let p = pack::read(&path).unwrap();
        assert_eq!(
            p.assignments,
            Some(vec![(
                modes::baseduel::GraphicSlot::FlagClaimed,
                "deva/claim.png".to_owned()
            )])
        );
        assert_eq!(p.extended.get("deva/claim.png"), Some(&vec![7, 7]));
    }

    /// A pack in `d` whose own list is FlagTaken → deva/own.png, opened in
    /// the arena builder.
    fn pack_with_own_graphics(d: &Path) -> (Game, ArenaBuilder, PathBuf) {
        let (_, mut b) = open(svs_start(), d);
        let path = b.build("Own").unwrap();
        let mut p = pack::read(&path).unwrap();
        p.assignments = Some(vec![(
            modes::baseduel::GraphicSlot::FlagTaken,
            "deva/own.png".into(),
        )]);
        p.extended.insert("deva/own.png".into(), vec![5]);
        pack::write(&path, &p).unwrap();
        let start = start_from_pack(&path).unwrap();
        let (g, b) = open(start, d);
        (g, b, path)
    }

    fn own_graphics() -> Option<Vec<(modes::baseduel::GraphicSlot, String)>> {
        Some(vec![(
            modes::baseduel::GraphicSlot::FlagTaken,
            "deva/own.png".to_owned(),
        )])
    }

    #[test]
    fn save_pack_and_save_as_keep_the_graphics() {
        let d = scratch("keep-graphics");
        let (mut g, mut b, path) = pack_with_own_graphics(&d);
        assert_eq!(b.start.assignments, own_graphics());
        b.set_value_in(&mut g, "Flag", "FlagReward", "2000")
            .unwrap();
        b.save().unwrap();
        let p = pack::read(&path).unwrap();
        assert_eq!(p.assignments, own_graphics());
        assert_eq!(p.extended.get("deva/own.png"), Some(&vec![5]));
        b.save_as("other").unwrap();
        let p = pack::read(&path).unwrap();
        assert_eq!(p.assignments, own_graphics());
        assert_eq!(p.extended.get("deva/own.png"), Some(&vec![5]));
    }

    #[test]
    fn re_saving_the_mode_leaves_pack_graphics_alone() {
        let d = scratch("mode-resave");
        let (_, _, path) = pack_with_own_graphics(&d);
        let mode = pack::read(&path).unwrap().mode;
        let name = modes::parse(&mode).unwrap().name;
        let changed = manage::update_mode(&d, &name, &format!("{mode}\n; new")).unwrap();
        assert_eq!(changed.len(), 1);
        assert_eq!(pack::read(&path).unwrap().assignments, own_graphics());
    }

    #[test]
    fn re_saving_the_mode_keeps_an_old_packs_graphics() {
        // Review finding: an older pack (no graphics.txt) shows its mode
        // copy's lines; re-saving that mode without them must not lose them.
        let d = scratch("mode-resave-old");
        let (_, mut b) = open(start_with_pictures(), &d);
        let path = b.build("Old").unwrap();
        let mut p = pack::read(&path).unwrap();
        let before = p.graphics_in_force();
        assert!(!before.is_empty());
        p.assignments = None;
        pack::write(&path, &p).unwrap();
        let name = modes::parse(&p.mode).unwrap().name;
        let plain = modes::set_extended(&p.mode, Some("Built-in/svs"), &[]);
        manage::update_mode(&d, &name, &plain).unwrap();
        let after = pack::read(&path).unwrap();
        assert_eq!(after.graphics_in_force(), before);
    }

    #[test]
    fn renaming_a_pack_keeps_its_graphics() {
        let d = scratch("rename-graphics");
        let (_, _, path) = pack_with_own_graphics(&d);
        manage::rename(&d, &path, "Renamed").unwrap();
        let p = pack::read(&pack::path_for(&d, "Renamed")).unwrap();
        assert_eq!(p.assignments, own_graphics());
        assert_eq!(p.extended.get("deva/own.png"), Some(&vec![5]));
    }

    #[test]
    fn a_built_pack_carries_its_mode_pictures() {
        let d = scratch("pictures");
        let (_, mut b) = open(start_with_pictures(), &d);
        let path = b.build("A").unwrap();
        let start = start_from_pack(&path).unwrap();
        assert_eq!(start.extended.get("deva/claim.png"), Some(&vec![7, 7]));
        assert!(start.mode_text.contains("deva/claim.png"));
    }

    #[test]
    fn building_ignores_pictures_the_map_does_not_use() {
        let d = scratch("pictures-other");
        let (_, mut b) = open(start_with_pictures(), &d);
        let path = b.build("A").unwrap();
        assert!(!start_from_pack(&path)
            .unwrap()
            .extended
            .contains_key("deva/other.png"));
    }

    #[test]
    fn building_a_pack_copies_and_leaves_originals() {
        let d = scratch("build");
        let (mut g, mut b) = open(svs_start(), &d);
        assert_eq!(b.save_label(), "Build arena pack");
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        let path = b.build("My arena").unwrap();
        assert_eq!(path, pack::path_for(&d, "My arena"));
        let p = pack::read(&path).unwrap();
        assert_eq!(p.name, "My arena");
        assert!(p.settings.contains("DoorMode=3"));
        assert_eq!(p.settings_name, "pub.conf");
        assert_eq!(p.map, svs_start().map);
        assert_eq!(p.mode, svs_start().mode_text);
        assert!(!b.panel.dirty());
        assert_eq!(b.save_label(), "Save pack");
        let (_, mut other) = open(svs_start(), &d);
        assert_eq!(
            other.build("my ARENA"),
            Err("An arena with that name already exists.".into())
        );
        assert!(other.build("a/b").is_err());
    }

    #[test]
    fn save_as_new_settings_file_goes_in_the_pack_and_next_to_its_original() {
        // Owner, 2026-12-15: the new settings file is also put beside the
        // file it was forked from, so the settings folder shows it.
        let d = scratch("saveas");
        std::fs::create_dir_all(d.join("conf/pub")).unwrap();
        let original = d.join("conf/pub/pub.conf");
        let text = include_str!("../../../../assets/ships/svs.conf");
        std::fs::write(&original, text).unwrap();
        let mut start = svs_start();
        start.from[0] = original.display().to_string();
        let (mut g, mut b) = open(start, &d);
        b.build("A").unwrap();
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        b.save_as("pub turf").unwrap();
        assert_eq!(
            pack::read(&pack::path_for(&d, "A")).unwrap().settings_name,
            "pub turf.conf"
        );
        let copy = std::fs::read_to_string(d.join("conf/pub/pub turf.conf")).unwrap();
        assert!(copy.contains("DoorMode=3"), "the edited settings");
        assert_eq!(
            std::fs::read_to_string(&original).unwrap(),
            text,
            "original untouched"
        );
        // The original is never replaced, however its path is spelled.
        assert!(same_file(
            &d.join("conf").join("pub").join("PUB.conf"),
            &d.join("conf/pub/pub.conf")
        ));
        assert!(b.save_as("PUB").unwrap_err().contains("never replaced"));
        assert_eq!(std::fs::read_to_string(&original).unwrap(), text);
        assert!(b.save_as("bad/name").is_err());
    }

    #[test]
    fn save_as_moves_a_base_duel_fork_to_the_new_settings_file() {
        // Owner, 2026-12-15: the final pack built from the fork keeps the
        // arena builder's door/spawn edits.
        let d = scratch("fork-follows");
        std::fs::create_dir_all(d.join("conf/bd")).unwrap();
        let original = d.join("conf/bd/bdeg.conf");
        std::fs::write(&original, include_str!("../../../../assets/ships/svs.conf")).unwrap();
        let bdeg = include_bytes!("../../../../testdata/bdeg/bdeg.lvl");
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: bdeg.len() as u64,
            map_check: modes::baseduel::crc32(bdeg),
            bases: modes::bdscan::scan(&sim::map::TileMap::from_lvl(bdeg).unwrap()).bases,
            settings_folder: Some("bd".into()),
            settings_file: Some("bdeg.conf".into()),
            ..Default::default()
        };
        let text = modes::baseduel::mode_text("BD fork", &rules);
        crate::mode_editor::files::create(&d, &text, "BD fork").unwrap();
        let start = Start {
            number: String::new(),
            assignments: None,
            mode_name: "BD fork.mode".into(),
            mode_text: text,
            settings_name: "bdeg.conf".into(),
            settings_text: include_str!("../../../../assets/ships/svs.conf").into(),
            map_name: "bdeg.lvl".into(),
            map: bdeg.to_vec(),
            pack: None,
            graphics: None,
            from: [
                original.display().to_string(),
                "bd/bdeg.lvl".into(),
                d.join("library/modes/BD fork.mode").display().to_string(),
            ],
            extended: Default::default(),
        };
        let (_, mut b) = open(start, &d);
        b.build("Duel").unwrap();
        b.save_as("bdeg doors").unwrap();
        let saved = std::fs::read_to_string(d.join("library/modes/BD fork.mode")).unwrap();
        let modes::ModeKind::BaseDuel(r) = modes::parse(&saved).unwrap().kind else {
            panic!("not Base Duel")
        };
        assert_eq!(r.settings_folder.as_deref(), Some("bd"));
        assert_eq!(r.settings_file.as_deref(), Some("bdeg doors.conf"));
        assert_eq!(b.start.mode_text, saved, "the pack's copy too");
    }

    #[test]
    fn save_as_leaves_a_built_in_mode_alone() {
        let d = scratch("builtin-mode-alone");
        let (_, mut b) = open(svs_start(), &d);
        b.build("A").unwrap();
        let before = b.start.mode_text.clone();
        b.save_as("pub doors").unwrap();
        assert_eq!(b.start.mode_text, before);
        assert!(!d.join("library/modes").exists());
    }

    #[test]
    fn save_as_from_built_in_settings_makes_its_own_folder() {
        // Built-in settings have no file: the copy gets a folder in conf\
        // as the arena picker's copies do.
        let d = scratch("saveas-builtin");
        let mut start = svs_start();
        start.from[0] = "SVS (built in)".into();
        let (_, mut b) = open(start, &d);
        b.build("A").unwrap();
        b.save_as("my svs").unwrap();
        assert!(d.join("conf/my svs/my svs.conf").is_file());
    }

    #[test]
    fn save_as_onto_another_file_beside_it_asks_first() {
        let d = scratch("saveas-collide");
        std::fs::create_dir_all(d.join("conf/pub")).unwrap();
        let original = d.join("conf/pub/pub.conf");
        std::fs::write(&original, include_str!("../../../../assets/ships/svs.conf")).unwrap();
        std::fs::write(d.join("conf/pub/other.conf"), "old").unwrap();
        let mut start = svs_start();
        start.from[0] = original.display().to_string();
        let (mut g, mut b) = open(start, &d);
        b.build("A").unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::SaveAs);
        type_name(&mut b, &mut g, "other");
        assert_eq!(b.prompt, Some(Prompt::Overwrite));
        assert_eq!(
            std::fs::read_to_string(d.join("conf/pub/other.conf")).unwrap(),
            "old"
        );
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteYes);
        assert_ne!(
            std::fs::read_to_string(d.join("conf/pub/other.conf")).unwrap(),
            "old"
        );
        assert_eq!(
            pack::read(&pack::path_for(&d, "A")).unwrap().settings_name,
            "other.conf"
        );
    }

    #[test]
    fn saving_an_opened_pack_rewrites_it() {
        let d = scratch("reopen");
        let (mut g, mut b) = open(svs_start(), &d);
        let path = b.build("A").unwrap();
        let start = start_from_pack(&path).unwrap();
        assert_eq!(start.pack.as_deref(), Some(path.as_path()));
        let (mut g2, mut b2) = open(start, &d);
        b2.set_value_in(&mut g2, "Misc", "BounceFactor", "20")
            .unwrap();
        b2.save().unwrap();
        assert!(pack::read(&path)
            .unwrap()
            .settings
            .contains("BounceFactor=20"));
        let _ = (&mut g, &mut b);
    }

    #[test]
    fn save_pack_confirmation_no_keeps_edits_yes_updates_every_crate() {
        use crate::zonecrate::{self, ArenaSource, ZoneArena};
        let d = scratch("shared-save");
        let (mut g, mut b) = open(svs_start(), &d);
        let path = b.build("A").unwrap();
        let before = std::fs::read(&path).unwrap();
        let a = ZoneArena {
            name: "a".into(),
            source: ArenaSource::Pack(before.clone()),
        };
        let other = ZoneArena {
            name: "svs".into(),
            source: ArenaSource::Builtin("svs".into()),
        };
        std::fs::create_dir_all(d.join("crates")).unwrap();
        let main = d.join("crates/main.crate");
        let sub = d.join("crates/sub.crate");
        std::fs::write(
            &main,
            zonecrate::write_zone("Main", &[a.clone(), other.clone()]),
        )
        .unwrap();
        std::fs::write(&sub, zonecrate::write_zone("Sub", &[other, a])).unwrap();
        let before_main = std::fs::read(&main).unwrap();
        let before_sub = std::fs::read(&sub).unwrap();
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::Save);
        assert_eq!(b.prompt, Some(Prompt::ConfirmSave(SAVE_PACK_QUESTION)));
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveNo);
        assert!(b.prompt.is_none());
        assert!(b.dirty());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        assert_eq!(std::fs::read(&main).unwrap(), before_main);
        assert_eq!(std::fs::read(&sub).unwrap(), before_sub);
        panel::apply(&mut b, &mut g, panel::Hit::Save);
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes);
        assert!(!b.dirty());
        assert!(b.library_changed);
        let saved = std::fs::read(&path).unwrap();
        assert!(pack::read_bytes(&saved)
            .unwrap()
            .settings
            .contains("DoorMode=3"));
        for (crate_path, index) in [(&main, 0), (&sub, 1)] {
            let c = zonecrate::read_zone(&std::fs::read(crate_path).unwrap()).unwrap();
            assert_eq!(c.arenas[index].source, ArenaSource::Pack(saved.clone()));
        }
        b.set_value_in(&mut g, "Door", "DoorMode", "4").unwrap();
        assert!(!b.request_leave());
        panel::apply(&mut b, &mut g, panel::Hit::PromptSave);
        assert_eq!(b.prompt, Some(Prompt::ConfirmSave(SAVE_PACK_QUESTION)));
        assert_eq!(
            panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveNo),
            PanelAction::None
        );
        assert!(b.dirty() && !b.leave_after_save_as);
        assert!(!b.request_leave());
        panel::apply(&mut b, &mut g, panel::Hit::PromptSave);
        assert_eq!(
            panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes),
            PanelAction::Exit
        );
    }

    #[test]
    fn unfit_reopened_pack_refuses_to_save() {
        let d = scratch("unfit");
        let mut start = svs_start();
        start.settings_text = start.settings_text.replace("FlagMode=0", "FlagMode=1");
        start.pack = Some(pack::path_for(&d, "A"));
        let (_, mut b) = open(start, &d);
        assert!(b
            .panel
            .status
            .as_deref()
            .unwrap()
            .contains("FlagMode is 1, needs 0"));
        let e = b.save().unwrap_err();
        assert!(e.contains("FlagMode is 1, needs 0"), "{e}");
    }

    fn type_name(b: &mut ArenaBuilder, g: &mut Game, name: &str) -> PanelAction {
        let chars: Vec<char> = name.chars().collect();
        panel::type_keys(b, g, &chars, 0, true, false)
    }

    #[test]
    fn overwrite_no_preserves_name_and_live_edits_yes_replaces_existing_pack() {
        let d = scratch("overwrite-pack");
        let (_, mut original) = open(svs_start(), &d);
        let path = original.build("Existing").unwrap();
        let before = std::fs::read(&path).unwrap();
        let (mut g, mut b) = open(svs_start(), &d);
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::Save);
        type_name(&mut b, &mut g, "existing");
        assert_eq!(b.prompt, Some(Prompt::Overwrite));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteNo);
        assert_eq!(b.typing, Some(Field::SaveAs("existing".into())));
        assert!(b.dirty());
        panel::type_keys(&mut b, &mut g, &[], 0, false, true);
        assert!(b.typing.is_none());
        assert!(b.prompt.is_none());
        assert!(b.dirty());
        assert!(b.doc.text().contains("DoorMode=3"));
        assert_eq!(std::fs::read(&path).unwrap(), before);
        panel::apply(&mut b, &mut g, panel::Hit::Save);
        type_name(&mut b, &mut g, "existing");
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteYes);
        assert_eq!(b.pack.as_deref(), Some(path.as_path()));
        assert!(pack::read(&path).unwrap().settings.contains("DoorMode=3"));
        assert!(!b.dirty());
    }

    #[test]
    fn settings_collision_no_allows_suffix_and_cancel_keeps_edits() {
        let d = scratch("overwrite-settings");
        let (mut g, mut b) = open(svs_start(), &d);
        let path = b.build("A").unwrap();
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::SaveAs);
        type_name(&mut b, &mut g, "PUB");
        assert_eq!(b.prompt, Some(Prompt::Overwrite));
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteNo);
        assert_eq!(b.typing, Some(Field::SaveAs("PUB".into())));
        type_name(&mut b, &mut g, "2");
        assert_eq!(pack::read(&path).unwrap().settings_name, "PUB2.conf");
        b.set_value_in(&mut g, "Door", "DoorMode", "4").unwrap();
        assert!(!b.request_leave());
        panel::apply(&mut b, &mut g, panel::Hit::PromptSaveAs);
        type_name(&mut b, &mut g, "pub2");
        assert_eq!(b.prompt, Some(Prompt::Overwrite));
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteNo);
        panel::type_keys(&mut b, &mut g, &[], 0, false, true);
        assert!(b.prompt.is_none());
        assert!(b.typing.is_none());
        assert!(b.dirty());
        assert!(b.doc.text().contains("DoorMode=4"));
        assert!(pack::read(&path).unwrap().settings.contains("DoorMode=3"));
    }

    #[test]
    fn save_as_after_a_cancelled_build_names_the_settings_file() {
        let d = scratch("stale");
        let (mut g, mut b) = open(svs_start(), &d);
        let _ = b.save(); // Build arena pack: asks the arena's name...
        panel::type_keys(&mut b, &mut g, &[], 0, false, true); // ...Esc
        panel::apply(&mut b, &mut g, panel::Hit::SaveAs);
        assert_eq!(
            b.name_prompt(),
            "Name of the new settings file (kept in the arena pack):"
        );
        type_name(&mut b, &mut g, "newset");
        assert_eq!(b.start.settings_name, "newset.conf");
        assert!(!pack::arenas_dir(&d).exists(), "no arena was built");
        // A new arena has no pack yet: next it asks the arena's name.
        assert_eq!(b.name_prompt(), "Name of the arena:");
    }

    #[test]
    fn save_as_on_leaving_a_new_arena_keeps_the_edits() {
        let d = scratch("leave-saveas");
        let (mut g, mut b) = open(svs_start(), &d);
        b.set_value_in(&mut g, "Door", "DoorMode", "3").unwrap();
        assert!(!b.panel.request_leave());
        panel::apply(&mut b, &mut g, panel::Hit::PromptSaveAs);
        assert_eq!(
            type_name(&mut b, &mut g, "s2"),
            PanelAction::None,
            "not gone yet"
        );
        assert_eq!(b.name_prompt(), "Name of the arena:");
        assert_eq!(type_name(&mut b, &mut g, "A"), PanelAction::Exit);
        let p = pack::read(&pack::path_for(&d, "A")).unwrap();
        assert_eq!(p.settings_name, "s2.conf");
        assert!(p.settings.contains("DoorMode=3"));
    }

    #[test]
    fn pack_with_a_wrong_map_for_its_base_duel_mode_is_refused() {
        let bdeg = include_bytes!("../../../../testdata/bdeg/bdeg.lvl").to_vec();
        let rules = modes::baseduel::BaseDuelRules {
            map: "bdeg.lvl".into(),
            map_size: bdeg.len() as u64,
            map_check: modes::baseduel::crc32(&bdeg),
            bases: vec![],
            ..Default::default()
        };
        let mut start = svs_start();
        start.mode_name = "bd.mode".into();
        start.mode_text = modes::baseduel::mode_text("BD", &rules);
        start.map_name = "bdeg.lvl".into();
        start.map = bdeg;
        let bytes = |s: &Start| {
            let p = pack::ArenaPack {
                number: String::new(),
                assignments: None,
                name: "bd".into(),
                settings_name: s.settings_name.clone(),
                settings: s.settings_text.clone(),
                map_name: s.map_name.clone(),
                map: s.map.clone(),
                mode_name: s.mode_name.clone(),
                mode: s.mode_text.clone(),
                graphics: None,
                from: s.from.clone(),
                extended: Default::default(),
            };
            let f = scratch("bd-pack").join("bd.arena");
            pack::write(&f, &p).unwrap();
            std::fs::read(&f).unwrap()
        };
        let good = bytes(&start);
        assert!(start_from_bytes(&good, None).is_ok());
        start.map = include_bytes!("../../../../assets/maps/svs.lvl").to_vec();
        let bad = bytes(&start);
        assert_eq!(
            start_from_bytes(&bad, None).unwrap_err(),
            "This .arena's map doesn't match its Base Duel mode (built for bdeg.lvl)."
        );
    }

    #[test]
    fn packs_with_a_bad_mode_or_map_show_why() {
        let d = scratch("badparts");
        let (_, mut b) = open(svs_start(), &d);
        let path = b.build("A").unwrap();
        let mut p = pack::read(&path).unwrap();
        p.mode = "kind = racing\n".into();
        pack::write(&path, &p).unwrap();
        let e = start_from_pack(&path).unwrap_err();
        assert!(e.contains("game mode"), "{e}");
        assert!(pack::list(&d)[0].problem.is_some());
        p.mode = svs_start().mode_text;
        p.map = b"BM\xff\xff\xff\x7f".to_vec();
        pack::write(&path, &p).unwrap();
        assert!(start_from_pack(&path).unwrap_err().contains("map"));
    }

    #[test]
    fn mode_label_and_order() {
        let d = scratch("label");
        let (_, b) = open(svs_start(), &d);
        let list = b.panel.section_list();
        assert!(
            list[0].label.starts_with("Game mode - Flag"),
            "{}",
            list[0].label
        );
        assert!(
            list[1].label.starts_with("Game mode - Periodic"),
            "{}",
            list[1].label
        );
        assert!(list[0].label.chars().count() <= 24, "fits the section list");
        assert_eq!(b.extra_label(), "Game mode: Standard VIE flag game");
        assert_eq!(b.panel.section_name(), "Flag");
        let mut start = svs_start();
        start.pack = Some(pack::path_for(&d, "A"));
        let (_, b) = open(start, &d);
        assert_eq!(
            b.extra_label(),
            "Game mode: Standard VIE flag game (in this pack)"
        );
        assert!(b
            .panel
            .rows()
            .iter()
            .any(|r| matches!(r, Row::Value { locked: None, .. })));
    }

    #[test]
    fn changing_max_flags_restarts_the_flag_game() {
        let d = scratch("restart");
        let (mut g, mut b) = open(svs_start(), &d);
        g.player_mut().points = 300;
        b.set_value_in(&mut g, "Flag", "FlagReward", "2000")
            .unwrap();
        assert_eq!(g.player().points, 300, "other values don't restart");
        b.set_value_in(&mut g, "Flag", "MaxFlags", "5").unwrap();
        assert_eq!(g.player().points, 0);
        assert_eq!(b.panel.status.as_deref(), Some("Flag game restarted."));
    }

    #[test]
    fn flag_wait_edits_take_effect_at_once() {
        // Owner, 2026-12-16: changing EnterGameFlaggingDelay in the arena
        // builder changes the wait you are in right away.
        let d = scratch("flagwait");
        let (mut g, mut b) = open(svs_start(), &d);
        assert!(g.player().flagging_delay > 10_000, "SVS: 2 minutes");
        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "0")
            .unwrap();
        assert_eq!(g.player().flagging_delay, 0, "flags show now");
        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "300")
            .unwrap();
        assert_eq!(g.player().flagging_delay, 300);
        b.revert(&mut g);
        assert_eq!(g.player().flagging_delay, 12000, "Revert puts it back too");
    }

    /// An arena forked from `conf/pub/pub.conf` in scratch folder `d`.
    fn from_own_file(d: &std::path::Path) -> (Game, ArenaBuilder, PathBuf) {
        std::fs::create_dir_all(d.join("conf/pub")).unwrap();
        let original = d.join("conf/pub/pub.conf");
        std::fs::write(&original, include_str!("../../../../assets/ships/svs.conf")).unwrap();
        let mut start = svs_start();
        start.from[0] = original.display().to_string();
        let (g, b) = open(start, d);
        (g, b, original)
    }

    #[test]
    fn overwrite_existing_file_asks_then_saves_over_the_settings_file() {
        // Owner, 2026-12-16: "Overwrite existing file?" beside the Save as
        // button, then "Overwrite existing file? [Yes] [No]".
        let d = scratch("overwrite");
        let (mut g, mut b, original) = from_own_file(&d);
        let text = std::fs::read_to_string(&original).unwrap();
        let layout = panel::Layout { w: 760.0, h: 600.0 };
        let buttons = layout.buttons(&b);
        let save_as = buttons.iter().find(|x| x.0 == panel::Hit::SaveAs).unwrap();
        let over = buttons
            .iter()
            .find(|x| x.0 == panel::Hit::OverwriteOriginal)
            .expect("the button is there");
        assert_eq!(over.4, "Overwrite existing file?");
        assert_eq!(over.2, save_as.2, "same row");
        assert!(over.1 > save_as.1 + save_as.3, "to the right of Save as");

        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "0")
            .unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteOriginal);
        assert_eq!(
            b.panel.prompt,
            Some(crate::settings_panel::Prompt::ConfirmOverwriteOriginal(
                "Overwrite existing file?"
            ))
        );
        assert_eq!(
            std::fs::read_to_string(&original).unwrap(),
            text,
            "asks first"
        );
        // No: nothing written, the edit is kept.
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveNo);
        assert_eq!(b.panel.prompt, None);
        assert_eq!(std::fs::read_to_string(&original).unwrap(), text);
        assert_eq!(b.panel.doc.get("Flag", "EnterGameFlaggingDelay"), Some("0"));
        // Yes: written over the file.
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteOriginal);
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes);
        let now = std::fs::read_to_string(&original).unwrap();
        assert!(now.contains("EnterGameFlaggingDelay=0"), "saved");
        assert!(!now.contains("EnterGameFlaggingDelay=12000"));
        assert!(b.panel.status.as_deref().unwrap().contains("pub.conf"));
    }

    #[test]
    fn after_overwrite_nothing_is_left_unsaved() {
        // Owner, 2026-12-16: Exit still asked about unsaved changes and the
        // name kept its asterisk after Yes.
        let d = scratch("overwrite-clean");
        let (mut g, mut b, _) = from_own_file(&d);
        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "0")
            .unwrap();
        assert!(b.panel.dirty());
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteOriginal);
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes);
        assert!(!b.panel.dirty(), "no asterisk");
        assert_eq!(
            panel::apply(&mut b, &mut g, panel::Hit::Exit),
            PanelAction::Exit,
            "Exit leaves without asking"
        );
    }

    #[test]
    fn after_overwrite_an_open_pack_still_needs_save_pack() {
        // The pack keeps its own copy: it changes only with Save pack.
        let d = scratch("overwrite-pack");
        let (mut g, mut b, _) = from_own_file(&d);
        b.build("A").unwrap();
        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "0")
            .unwrap();
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteOriginal);
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes);
        assert!(b.panel.dirty(), "the pack's copy is still the old one");
        assert!(b.panel.status.as_deref().unwrap().contains("Save pack"));
    }

    #[test]
    fn unsaved_save_button_overwrites_the_existing_file_and_leaves() {
        // Owner, 2026-12-16: "Save (S)" becomes "Save (Overwrite existing
        // file)"; the other choices stay.
        let d = scratch("unsaved-overwrite");
        let (mut g, mut b, original) = from_own_file(&d);
        b.set_value_in(&mut g, "Flag", "EnterGameFlaggingDelay", "0")
            .unwrap();
        assert_eq!(
            panel::apply(&mut b, &mut g, panel::Hit::Exit),
            PanelAction::None
        );
        let labels: Vec<&str> = panel::unsaved_buttons(&b).iter().map(|x| x.0).collect();
        assert_eq!(
            labels,
            [
                "Save (Overwrite existing file)",
                "Save as (A)",
                "Discard (D)",
                "Cancel (Esc)"
            ]
        );
        // Every label fits its button, narrow panel or wide.
        for w in [420.0, 504.0, 804.0] {
            let layout = panel::Layout { w, h: 600.0 };
            let (px, py, pw, ph) = layout.unsaved_prompt(&b);
            assert!(px >= 0.0 && px + pw <= w);
            for (i, (label, hit)) in panel::unsaved_buttons(&b).iter().enumerate() {
                let (bx, by, bw, bh) = layout.unsaved_button(&b, i);
                assert!(label.len() as f32 * 8.0 <= bw, "{label} at {w}");
                assert!(by >= py && by + bh <= py + ph);
                assert_eq!(layout.hit(&b, bx + 2.0, by + 2.0), Some(hit.clone()));
            }
        }
        assert_eq!(
            panel::apply(&mut b, &mut g, panel::Hit::PromptSave),
            PanelAction::Exit
        );
        assert!(std::fs::read_to_string(&original)
            .unwrap()
            .contains("EnterGameFlaggingDelay=0"));
    }

    #[test]
    fn unsaved_save_keeps_its_name_for_an_open_pack_or_built_in_settings() {
        let d = scratch("unsaved-pack");
        let (mut g, mut b, _) = from_own_file(&d);
        b.build("A").unwrap();
        b.set_value_in(&mut g, "Flag", "FlagReward", "2000")
            .unwrap();
        assert_eq!(panel::unsaved_buttons(&b)[0].0, "Save (S)");
        let (_g, b) = open(svs_start(), &scratch("unsaved-builtin"));
        assert_eq!(panel::unsaved_buttons(&b)[0].0, "Save (S)");
    }

    #[test]
    fn overwrite_button_fits_a_narrow_panel_on_its_own_row() {
        let d = scratch("overwrite-narrow");
        let (_g, b, _) = from_own_file(&d);
        let layout = panel::Layout { w: 420.0, h: 600.0 };
        let buttons = layout.buttons(&b);
        let save_as = buttons.iter().find(|x| x.0 == panel::Hit::SaveAs).unwrap();
        let over = buttons
            .iter()
            .find(|x| x.0 == panel::Hit::OverwriteOriginal)
            .unwrap();
        assert!(over.2 > save_as.2, "a row below");
        assert!(over.1 >= 0.0 && over.1 + over.3 <= 420.0);
        assert!(save_as.1 >= 0.0 && save_as.1 + save_as.3 <= 420.0);
        // The list starts below both rows.
        assert_eq!(
            layout.hit(&b, over.1 + 2.0, over.2 + 2.0),
            Some(panel::Hit::OverwriteOriginal)
        );
    }

    #[test]
    fn no_overwrite_button_for_built_in_settings() {
        let d = scratch("overwrite-builtin");
        let (_g, b) = open(svs_start(), &d);
        let layout = panel::Layout { w: 760.0, h: 600.0 };
        assert!(!layout
            .buttons(&b)
            .iter()
            .any(|x| x.0 == panel::Hit::OverwriteOriginal));
    }

    #[test]
    fn overwrite_refuses_settings_that_do_not_fit_the_mode() {
        let d = scratch("overwrite-fit");
        let (mut g, mut b, original) = from_own_file(&d);
        let text = std::fs::read_to_string(&original).unwrap();
        b.panel.doc.set("Flag", "FlagMode", "2");
        panel::apply(&mut b, &mut g, panel::Hit::OverwriteOriginal);
        panel::apply(&mut b, &mut g, panel::Hit::ConfirmSaveYes);
        assert_eq!(std::fs::read_to_string(&original).unwrap(), text);
        assert!(b.panel.status.as_deref().unwrap().contains("don't fit"));
    }

    /// A map: a wall tile at (1, 1), nothing else.
    fn wall_map() -> sim::map::TileMap {
        let v: u32 = 1 | (1 << 12) | (1 << 24);
        sim::map::TileMap::from_lvl(&v.to_le_bytes()).unwrap()
    }

    #[test]
    fn warps_in_walls_are_dropped_with_a_warning() {
        let mut m = modes::parse(
            "kind = turf\nfirst warp 0 = 1 1\nfirst warp 1 = 5 5\nstart warp 0 = 5 6\nstart warp 1 = 1 1\n",
        )
        .unwrap();
        let w = drop_blocked_warps(&mut m, &wall_map());
        assert_eq!(
            w,
            [
                "warp spot 1, 1 is inside a wall on this map",
                "warp spot 1, 1 is inside a wall on this map"
            ]
        );
        let modes::ModeKind::Turf(r) = &m.kind else {
            panic!()
        };
        assert_eq!(r.first_warp, [(1, 5, 5)]);
        assert_eq!(r.start_warp, [(0, 5, 6)]);
        let mut none = modes::Mode::none();
        assert!(drop_blocked_warps(&mut none, &wall_map()).is_empty());
    }
}
