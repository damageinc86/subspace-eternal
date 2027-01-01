//! Add Zone deploys existing crate files to Local Zones. The Storage
//! Depot's builder creates, edits, and deletes crates in the same folder.

mod draw;

use crate::arena_builder::pack::{self, PackFolder};
use crate::ui::TextColour;
use crate::zonecrate::{arena_name, ArenaSource, ZoneArena, BUILTIN_ARENAS};
use std::path::{Path, PathBuf};

/// A filled arena line: the main arena or subarena `n`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
    Main,
    Sub(usize),
}

/// What the next arena picked becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Main,
    NewSub,
    Replace(Slot),
}

/// What a click on a piece of text does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    /// Start a blank crate draft.
    New,
    /// Built-in arena `n` of [`BUILTIN_ARENAS`] for `Target`.
    Builtin(Target, usize),
    /// "Load .arena pack" (or "Replace arena"): the right column offers
    /// the packs for `Target`.
    Browse(Target),
    Folder(usize),
    Pack(usize),
    /// Back from a folder's packs to the folders.
    Back,
    Remove(Slot),
    Export,
    /// Highlight existing crate `n`.
    Existing(usize),
    /// Load the highlighted crate into the draft.
    Edit(usize),
    /// Put existing crate `n` on the Local Zones list.
    Deploy(usize),
    /// Storage Depot: delete an existing stored crate after confirmation.
    Delete(usize),
    ConfirmDelete(bool),
    ConfirmOverwrite(bool),
}

/// One piece of text on a row (pieces of a row sit left to right).
#[derive(Clone, Debug, PartialEq)]
pub struct Cell {
    pub text: String,
    pub colour: TextColour,
    pub hit: Option<Hit>,
    name_field: bool,
}

/// A row of a column.
pub type Row = Vec<Cell>;

/// The window closed: a zone was written (its library key), or nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Done {
    /// An existing crate was added to Local Zones (its library key).
    Deployed(String),
    /// Storage-only changes refresh the library but never open Zones.
    Stored(String),
    Deleted(String),
    Close,
}

/// A user-owned zone file already in the shared crates folder.
#[derive(Clone, Debug)]
pub struct Existing {
    /// The file's name without `.crate`, as on disk.
    pub file: String,
    path: PathBuf,
    packaged: bool,
    pub zone: Result<crate::zonecrate::ZoneCrate, String>,
}

/// Every custom zone file in the shared crates folder, by name.
fn existing(base: &Path) -> Vec<Existing> {
    let Ok(rd) = std::fs::read_dir(base.join("crates")) else {
        return Vec::new();
    };
    let builtins = crate::library::Library::builtin();
    let mut out: Vec<Existing> = rd
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("crate"))
        })
        .filter_map(|p| {
            if !p.is_file() {
                return None;
            }
            let file = p.file_stem()?.to_string_lossy().into_owned();
            if builtins.crates.contains_key(&file.to_lowercase()) {
                return None;
            }
            let mut packaged = false;
            let zone = std::fs::read(&p)
                .map_err(|e| e.to_string())
                .and_then(|bytes| {
                    packaged = crate::zonecrate::is_zip(&bytes);
                    if crate::zonecrate::is_zip(&bytes) {
                        crate::zonecrate::read_zone(&bytes)
                    } else {
                        crate::zonecrate::parse(&String::from_utf8_lossy(&bytes))
                    }
                });
            Some(Existing {
                file,
                path: p,
                packaged,
                zone,
            })
        })
        .collect();
    out.sort_by_key(|e| e.file.to_lowercase());
    out
}

/// The keys of one frame.
#[derive(Clone, Debug, Default)]
pub struct Keys {
    pub text: Vec<char>,
    pub backspaces: u32,
    pub enter: bool,
    pub esc: bool,
}

pub struct AddZone {
    base: PathBuf,
    building: bool,
    deployed: std::collections::BTreeSet<String>,
    delete_prompt: Option<usize>,
    selected: Option<usize>,
    draft_open: bool,
    overwrite_prompt: bool,
    pub existing: Vec<Existing>,
    /// The zone file loaded for changing (exporting may replace it).
    pub editing: Option<String>,
    pub name: String,
    pub main: Option<ZoneArena>,
    pub subs: Vec<ZoneArena>,
    pub target: Option<Target>,
    folders: Vec<PackFolder>,
    /// The folder whose packs the right column shows.
    pub folder: Option<usize>,
    /// Typing the zone file's name (Export); Enter writes it.
    pub prompt: Option<String>,
    /// The last thing to tell the player (a refusal, a problem).
    pub message: Option<String>,
    /// First row shown in each column, and how many rows fit (the drawing
    /// sets it).
    scroll: [usize; 3],
    pub rows_visible: usize,
    /// Window size (drawing).
    size: (f32, f32),
}

/// Longest zone name.
const NAME_MAX: usize = 40;
/// Blank row, Create heading, Zone name label, and the draft name.
const DRAFT_ROWS: usize = 4;

fn cell(text: impl Into<String>, colour: TextColour, hit: Option<Hit>) -> Cell {
    Cell {
        text: text.into(),
        colour,
        hit,
        name_field: false,
    }
}

impl AddZone {
    /// The Local Zones deployment window.
    pub fn new(base: &Path) -> Self {
        Self::open(base, false)
    }

    pub fn crate_builder(base: &Path) -> Self {
        Self::open(base, true)
    }

    fn open(base: &Path, building: bool) -> Self {
        let (deployed, message) = if building {
            (Default::default(), None)
        } else {
            match crate::library::deployed_zones(base) {
                Ok(keys) => (keys, None),
                Err(e) => (Default::default(), Some(e)),
            }
        };
        Self {
            base: base.to_owned(),
            building,
            deployed,
            delete_prompt: None,
            selected: None,
            draft_open: false,
            overwrite_prompt: false,
            existing: existing(base),
            editing: None,
            name: String::new(),
            main: None,
            subs: Vec::new(),
            target: None,
            folders: if building {
                pack::folders(base)
            } else {
                Vec::new()
            },
            folder: None,
            prompt: None,
            message,
            scroll: [0; 3],
            rows_visible: 10,
            size: (600.0, 340.0),
        }
    }

    fn deploy(&self, i: usize) -> Result<String, String> {
        let entry = self.existing.get(i).ok_or("No crate selected.")?;
        let key = entry.file.to_lowercase();
        let (library, _) = crate::library::Library::load_from(&self.base);
        let zone = if let Some(bytes) = library.zone_files.get(&key) {
            crate::zonecrate::read_zone(bytes)
        } else if let Some(text) = library.crates.get(&key) {
            crate::zonecrate::parse(text)
        } else {
            Err("The file is missing or unreadable.".into())
        };
        zone.and_then(|zone| crate::zonecrate::check(&zone, &library))
            .map_err(|e| format!("Couldn't deploy {}.crate: {e}", entry.file))?;
        crate::library::set_removed(&self.base, &key, false)?;
        Ok(key)
    }

    fn reset_draft(&mut self) {
        self.draft_open = false;
        self.overwrite_prompt = false;
        self.editing = None;
        self.name.clear();
        self.main = None;
        self.subs.clear();
        self.target = None;
        self.folder = None;
        self.prompt = None;
        self.scroll = [0; 3];
    }

    fn delete_name(&self) -> Option<&str> {
        self.existing
            .get(self.delete_prompt?)
            .map(|e| e.file.as_str())
    }

    fn delete_confirmed(&mut self) -> Result<String, String> {
        let i = self.delete_prompt.take().ok_or("No crate selected.")?;
        let entry = self.existing.get(i).ok_or("No crate selected.")?;
        let key = entry.file.to_lowercase();
        if crate::library::Library::builtin().crates.contains_key(&key) {
            return Err("Built-in zones cannot be deleted here.".into());
        }
        std::fs::remove_file(&entry.path)
            .map_err(|e| format!("Couldn't delete {}.crate: {e}", entry.file))?;
        if self
            .editing
            .as_ref()
            .is_some_and(|name| name.eq_ignore_ascii_case(&entry.file))
        {
            // Keep the current draft, but it no longer edits an existing file.
            self.editing = None;
        }
        self.selected = None;
        self.existing = existing(&self.base);
        self.message = Some(format!("Deleted {key}.crate. Arena packs are unchanged."));
        Ok(key)
    }

    fn arena_at(&self, s: Slot) -> Option<&ZoneArena> {
        match s {
            Slot::Main => self.main.as_ref(),
            Slot::Sub(i) => self.subs.get(i),
        }
    }

    /// Put `a` where `target` says; a name another line already has is
    /// refused (the line being replaced doesn't count).
    fn place(&mut self, target: Target, a: ZoneArena) {
        let except = match target {
            Target::Replace(s) => Some(s),
            Target::Main => Some(Slot::Main),
            Target::NewSub => None,
        };
        let taken = self
            .main
            .iter()
            .map(|m| (Slot::Main, m))
            .chain(self.subs.iter().enumerate().map(|(i, s)| (Slot::Sub(i), s)))
            .any(|(s, x)| Some(s) != except && x.name.to_lowercase() == a.name.to_lowercase());
        if taken {
            self.message = Some(format!(
                "There's already an arena called {} in this zone.",
                a.name
            ));
            return;
        }
        self.message = None;
        match target {
            Target::Main | Target::Replace(Slot::Main) => self.main = Some(a),
            Target::NewSub => self.subs.push(a),
            Target::Replace(Slot::Sub(i)) => {
                if let Some(s) = self.subs.get_mut(i) {
                    *s = a;
                }
            }
        }
        // Adding subarenas keeps the packs open for the next one.
        if target != Target::NewSub {
            self.target = None;
            self.folder = None;
        }
    }

    /// Built-in arena `n` for `target`.
    pub fn pick_builtin(&mut self, target: Target, n: usize) {
        if let Some((key, name)) = BUILTIN_ARENAS.get(n) {
            self.place(
                target,
                ZoneArena {
                    name: (*name).into(),
                    source: ArenaSource::Builtin((*key).into()),
                    copy_of: None,
                },
            );
        }
    }

    /// Pack `n` of the open folder for the current target.
    pub fn pick_pack(&mut self, n: usize) {
        let (Some(target), Some(f)) = (self.target, self.folder) else {
            return;
        };
        let Some(p) = self.folders.get(f).and_then(|f| f.packs.get(n)).cloned() else {
            return;
        };
        if let Some(why) = p.problem {
            self.message = Some(format!("{} can't be used: {why}", p.name));
            return;
        }
        // Read and checked now: the file may have changed since the folder
        // was opened.
        let bytes = match std::fs::read(&p.path) {
            Ok(b) => b,
            Err(e) => {
                self.message = Some(format!("Couldn't read {}: {e}", p.name));
                return;
            }
        };
        if let Err(why) = crate::arena_builder::start_from_bytes(&bytes, None) {
            self.folders[f].packs[n].problem = Some(why.clone());
            self.message = Some(format!("{} can't be used: {why}", p.name));
            return;
        }
        self.place(
            target,
            ZoneArena {
                name: arena_name(&p.name),
                source: ArenaSource::Pack(bytes),
                copy_of: None,
            },
        );
    }

    /// The right column offers the packs (and, replacing, the built-ins).
    pub fn browse(&mut self, t: Target) {
        self.target = Some(t);
        self.folder = None;
        self.scroll[2] = 0;
        self.message = None;
    }

    pub fn open_folder(&mut self, i: usize) {
        if let Some(f) = self.folders.get_mut(i) {
            pack::check_packs(f);
            self.folder = Some(i);
            self.scroll[2] = 0;
        }
    }

    pub fn back(&mut self) {
        self.folder = None;
        self.scroll[2] = 0;
    }

    /// Empty a line: the main arena's choices come back; a subarena goes.
    pub fn remove(&mut self, s: Slot) {
        match s {
            Slot::Main => self.main = None,
            Slot::Sub(i) if i < self.subs.len() => {
                self.subs.remove(i);
            }
            Slot::Sub(_) => {}
        }
        self.target = None;
        self.folder = None;
        self.message = None;
    }

    /// Load existing zone file `i` to change it.
    fn load(&mut self, i: usize) {
        let Some(e) = self.existing.get(i) else {
            return;
        };
        match &e.zone {
            Ok(_) if !e.packaged => {
                // Never silently convert a legacy single-arena text crate.
                self.message = Some(format!(
                    "{} is a legacy crate. It can be redeployed or deleted without conversion.",
                    e.file
                ));
            }
            Ok(c) => {
                self.draft_open = true;
                self.name = c.name.clone();
                self.main = c.arenas.first().cloned();
                self.subs = c.arenas.iter().skip(1).cloned().collect();
                self.editing = Some(e.file.clone());
                self.target = None;
                self.folder = None;
                self.prompt = None;
                self.message = Some(format!(
                    "Changing {}: build the crate again to save your edits.",
                    e.file
                ));
            }
            Err(why) => self.message = Some(format!("{} can't be read: {why}", e.file)),
        }
    }

    /// A zone needs a name and a main arena to be exported.
    pub fn can_export(&self) -> bool {
        !self.name.trim().is_empty() && self.main.is_some()
    }

    /// "Export zone .crate file": ask for the file's name.
    pub fn start_export(&mut self) {
        if self.can_export() {
            let name = self.name.trim();
            let original = self
                .editing
                .as_ref()
                .and_then(|file| self.existing.iter().find(|entry| entry.file == *file));
            // Preserve a distinct filename unless the user changes the zone name.
            let unchanged = original.filter(|entry| {
                entry
                    .zone
                    .as_ref()
                    .is_ok_and(|zone| zone.name.trim() == name)
            });
            self.prompt =
                Some(unchanged.map_or_else(|| name.to_owned(), |entry| entry.file.clone()));
            self.message = None;
        } else {
            self.message = Some("Type the zone's name and choose its main arena first.".into());
        }
    }

    /// The zone's arenas, main first.
    pub fn arenas(&self) -> Vec<ZoneArena> {
        self.main.iter().chain(&self.subs).cloned().collect()
    }

    fn matches_edited_file(&self, file: &str) -> bool {
        self.editing
            .as_ref()
            .is_some_and(|name| name.to_lowercase() == file.to_lowercase())
    }

    /// Write a crate, allowing replacement of the edited file after confirmation.
    fn export(&mut self, confirmed: bool) -> Result<String, String> {
        let file = self.prompt.clone().unwrap_or_default();
        if file.trim().is_empty() {
            return Err("Type a name for the zone file.".into());
        }
        crate::mode_editor::files::valid_name(&file)?;
        // The built-in zones' crate names belong to them (a saved SVS
        // lineup is written as crates\svs.crate).
        if crate::library::Library::builtin()
            .crates
            .contains_key(&file.to_lowercase())
        {
            return Err(format!(
                "{file} is a built-in zone's name. Pick another name."
            ));
        }
        let dir = self.base.join("crates");
        let own = self.matches_edited_file(&file);
        if own && !confirmed {
            return Err("Confirm before overwriting the existing crate.".into());
        }
        let taken = !own
            && std::fs::read_dir(&dir).ok().is_some_and(|rd| {
                rd.flatten().any(|e| {
                    let p = e.path();
                    p.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("crate"))
                        && p.file_stem().is_some_and(|s| {
                            s.to_string_lossy().to_lowercase() == file.to_lowercase()
                        })
                })
            });
        if taken {
            return Err(format!(
                "A zone file called {file} already exists. Pick another name."
            ));
        }
        let bytes = crate::zonecrate::write_zone(self.name.trim(), &self.arenas());
        // Changed, it is still the same zone: scores are known by its number.
        let old = (self.existing.iter())
            .find(|e| own && e.file.to_lowercase() == file.to_lowercase())
            .and_then(|e| std::fs::read(&e.path).ok())
            .and_then(|b| crate::zonecrate::number_of(&b));
        let number = old.unwrap_or_else(crate::zonecrate::new_number);
        let bytes = crate::zonecrate::with_number(&bytes, &number)?;
        let fail = |e: std::io::Error| format!("Couldn't save {file}.crate: {e}");
        std::fs::create_dir_all(&dir).map_err(fail)?;
        // Changing a loaded zone writes over its own file (any case).
        let path = if own {
            self.existing
                .iter()
                .find(|e| e.file.to_lowercase() == file.to_lowercase())
                .map_or_else(|| dir.join(format!("{file}.crate")), |e| e.path.clone())
        } else {
            dir.join(format!("{file}.crate"))
        };
        let tmp = dir.join(format!("{file}.crate.tmp"));
        std::fs::write(&tmp, bytes).map_err(fail)?;
        // New depot crates must be hidden before the library can discover
        // them. Editing an existing crate preserves its deployment state.
        if !own {
            if let Err(e) = crate::library::store_zone(&self.base, &file) {
                let _ = std::fs::remove_file(&tmp);
                return Err(e);
            }
        }
        std::fs::rename(&tmp, &path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            fail(e)
        })?;
        Ok(file.to_lowercase())
    }

    /// Developer option `SSR_ADD_ZONE=demo` (screenshots): a zone half
    /// made, SVS main, the first good pack of the last folder and Trench
    /// Wars as subarenas, that folder still open.
    pub fn demo(&mut self) {
        self.draft_open = true;
        self.name = "My zone".into();
        self.pick_builtin(Target::Main, 0);
        self.pick_builtin(Target::NewSub, 1);
        if let Some(f) = self.folders.len().checked_sub(1) {
            self.browse(Target::NewSub);
            self.open_folder(f);
            if let Some(p) = self.folders[f]
                .packs
                .iter()
                .position(|p| p.problem.is_none())
            {
                self.pick_pack(p);
            }
        }
    }

    /// A filled arena line: its name and the two clickable texts.
    fn filled(&self, s: Slot) -> Row {
        let a = self.arena_at(s).expect("filled line");
        let lit = self.target == Some(Target::Replace(s));
        vec![
            cell(
                format!("  {}", a.name),
                if lit {
                    TextColour::Yellow
                } else {
                    TextColour::Green
                },
                None,
            ),
            cell(
                "Replace arena",
                TextColour::Blue,
                Some(Hit::Browse(Target::Replace(s))),
            ),
            cell("Remove arena", TextColour::Red, Some(Hit::Remove(s))),
        ]
    }

    /// The choices for `t`: the built-ins and "Load .arena pack".
    fn choices(&self, t: Target) -> Vec<Row> {
        let mut rows: Vec<Row> = BUILTIN_ARENAS
            .iter()
            .enumerate()
            .map(|(i, (_, n))| {
                vec![cell(
                    format!("  {n}"),
                    TextColour::White,
                    Some(Hit::Builtin(t, i)),
                )]
            })
            .collect();
        let lit = self.target == Some(t);
        rows.push(vec![cell(
            "  Load .arena pack",
            if lit {
                TextColour::Yellow
            } else {
                TextColour::White
            },
            Some(Hit::Browse(t)),
        )]);
        rows
    }

    /// Each column's rows (0 name, 1 arenas, 2 packs).
    pub fn columns(&self) -> [Vec<Row>; 3] {
        let head = |t: &str| vec![cell(t, TextColour::Pink, None)];
        let blank = || vec![cell("", TextColour::White, None)];
        // Both windows list the same crate files.
        let mut name = vec![head("Existing Zone Crate files")];
        if self.existing.is_empty() {
            name.push(vec![cell("  (none yet)", TextColour::White, None)]);
        }
        for (i, e) in self.existing.iter().enumerate() {
            let selected = self.selected == Some(i);
            let colour = if selected {
                TextColour::Yellow
            } else if e.zone.is_err() {
                TextColour::Red
            } else {
                TextColour::Green
            };
            let row = if self.building {
                let mut row = vec![cell(
                    format!("  {}", e.file),
                    colour,
                    Some(Hit::Existing(i)),
                )];
                if selected {
                    row.push(cell("Edit", TextColour::Blue, Some(Hit::Edit(i))));
                }
                row.push(cell("Delete", TextColour::Red, Some(Hit::Delete(i))));
                row
            } else {
                let action = if self.deployed.contains(&e.file.to_lowercase()) {
                    "Redeploy"
                } else {
                    "Deploy"
                };
                vec![
                    cell(format!("  {}", e.file), colour, None),
                    cell(action, TextColour::Blue, Some(Hit::Deploy(i))),
                ]
            };
            name.push(row);
        }
        if !self.building {
            return [name, Vec::new(), Vec::new()];
        }
        name.push(blank());
        let mut create = head("Create Zone Crate");
        create.push(cell("[New]", TextColour::Blue, Some(Hit::New)));
        name.push(create);
        name.push(vec![cell("Zone name", TextColour::White, None)]);
        name.push(vec![Cell {
            name_field: true,
            ..cell(self.name.clone(), TextColour::Yellow, None)
        }]);
        let mut arenas = vec![head("Main arena")];
        if self.main.is_some() {
            arenas.push(self.filled(Slot::Main));
        } else {
            arenas.extend(self.choices(Target::Main));
        }
        arenas.push(blank());
        arenas.push(head("Select subarenas"));
        arenas.extend(self.choices(Target::NewSub));
        if !self.subs.is_empty() {
            arenas.push(blank());
            arenas.push(head("Subarenas"));
            for i in 0..self.subs.len() {
                arenas.push(self.filled(Slot::Sub(i)));
            }
        }
        let mut packs = Vec::new();
        match self.target {
            None => {
                packs.push(head("Your arenas"));
                packs.push(vec![cell(
                    "Click Load .arena pack",
                    TextColour::White,
                    None,
                )]);
            }
            Some(t) => {
                let title = match t {
                    Target::Main => "Choose the main arena".to_owned(),
                    Target::NewSub => "Add a subarena".to_owned(),
                    Target::Replace(s) => format!(
                        "Replace {} with",
                        self.arena_at(s).map_or("", |a| a.name.as_str())
                    ),
                };
                packs.push(head(&title));
                if let Target::Replace(_) = t {
                    packs.extend(self.choices(t).into_iter().take(BUILTIN_ARENAS.len()));
                }
                match self.folder.and_then(|f| self.folders.get(f)) {
                    None if self.folders.is_empty() => packs.push(vec![cell(
                        "No packs in the arenas folder",
                        TextColour::Red,
                        None,
                    )]),
                    None => {
                        for (i, f) in self.folders.iter().enumerate() {
                            packs.push(vec![cell(
                                format!("  [{}]", f.name),
                                TextColour::Green,
                                Some(Hit::Folder(i)),
                            )]);
                        }
                    }
                    Some(f) => {
                        packs.push(vec![cell(
                            "  < Back to folders",
                            TextColour::Blue,
                            Some(Hit::Back),
                        )]);
                        for (i, p) in f.packs.iter().enumerate() {
                            packs.push(match &p.problem {
                                None => vec![cell(
                                    format!("  {}", p.name),
                                    TextColour::White,
                                    Some(Hit::Pack(i)),
                                )],
                                Some(why) => vec![cell(
                                    format!("  {} ({why})", p.name),
                                    TextColour::Red,
                                    Some(Hit::Pack(i)),
                                )],
                            });
                        }
                    }
                }
            }
        }
        [name, arenas, packs]
    }

    /// The rows of column `c` in view.
    pub fn visible(&self, c: usize) -> Vec<Row> {
        let all = &self.columns()[c];
        let fixed = if self.building && c == 0 && self.rows_visible > DRAFT_ROWS {
            DRAFT_ROWS
        } else {
            0
        };
        let (list, draft) = all.split_at(all.len() - fixed);
        let capacity = self.rows_visible - fixed;
        // A column that got shorter keeps its last rows in view.
        let first = self.scroll[c].min(list.len().saturating_sub(capacity));
        list.iter()
            .skip(first)
            .take(capacity)
            .chain(draft)
            .cloned()
            .collect()
    }

    /// The mouse wheel over column `c`: `rows` down (negative: up).
    pub fn wheel(&mut self, c: usize, rows: i32) {
        let Some(n) = self.columns().get(c).map(Vec::len) else {
            return;
        };
        let max = n.saturating_sub(self.rows_visible);
        self.scroll[c] = (self.scroll[c] as i64 + rows as i64).clamp(0, max as i64) as usize;
    }

    /// A click on `h`.
    pub fn click(&mut self, h: Hit) -> Option<Done> {
        if !self.building {
            if let Hit::Deploy(i) = h {
                match self.deploy(i) {
                    Ok(key) => return Some(Done::Deployed(key)),
                    Err(e) => self.message = Some(e),
                }
            }
            return None;
        }
        if self.overwrite_prompt {
            return match h {
                Hit::ConfirmOverwrite(yes) => {
                    self.overwrite_prompt = false;
                    if yes {
                        self.finish_export(true)
                    } else {
                        None
                    }
                }
                _ => None,
            };
        }
        if self.delete_prompt.is_some() {
            match h {
                Hit::ConfirmDelete(true) => match self.delete_confirmed() {
                    Ok(key) => return Some(Done::Deleted(key)),
                    Err(e) => self.message = Some(e),
                },
                Hit::ConfirmDelete(false) => self.delete_prompt = None,
                _ => {}
            }
            return None;
        }
        if self.prompt.is_some() {
            return None;
        }
        match h {
            Hit::New => {
                let crate_list_scroll = self.scroll[0];
                self.reset_draft();
                self.draft_open = true;
                self.selected = None;
                self.scroll[0] = crate_list_scroll;
                self.message = None;
            }
            Hit::Builtin(t, i) => self.pick_builtin(t, i),
            Hit::Browse(t) => self.browse(t),
            Hit::Folder(i) => self.open_folder(i),
            Hit::Pack(i) => self.pick_pack(i),
            Hit::Back => self.back(),
            Hit::Remove(s) => self.remove(s),
            Hit::Export => self.start_export(),
            Hit::Existing(i) if self.existing.get(i).is_some() => self.selected = Some(i),
            Hit::Edit(i) if self.selected == Some(i) => self.load(i),
            Hit::Delete(i) if self.existing.get(i).is_some() => self.delete_prompt = Some(i),
            Hit::Deploy(_)
            | Hit::Delete(_)
            | Hit::ConfirmDelete(_)
            | Hit::ConfirmOverwrite(_)
            | Hit::Existing(_)
            | Hit::Edit(_) => {}
        }
        None
    }

    fn finish_export(&mut self, confirmed: bool) -> Option<Done> {
        match self.export(confirmed) {
            Ok(key) => {
                self.existing = existing(&self.base);
                self.selected = None;
                self.reset_draft();
                self.message = Some(format!(
                    "Saved {key}.crate in Storage Depot. Deploy from Add Zone when needed."
                ));
                Some(Done::Stored(key))
            }
            Err(e) => {
                self.message = Some(e);
                None
            }
        }
    }

    /// One frame of keys: typing the name or the file name, Enter, Esc.
    pub fn keys(&mut self, k: &Keys) -> Option<Done> {
        if !self.building {
            return k.esc.then_some(Done::Close);
        }
        if self.delete_prompt.is_some() {
            // Escape / Enter cancel by default; only an explicit Yes deletes.
            if k.esc || k.enter {
                self.delete_prompt = None;
            }
            return None;
        }
        if self.overwrite_prompt {
            if k.esc {
                self.overwrite_prompt = false;
            }
            return None;
        }
        let typing = self
            .prompt
            .as_mut()
            .or(self.draft_open.then_some(&mut self.name));
        if let Some(typing) = typing {
            for &c in &k.text {
                if !c.is_control() && typing.chars().count() < NAME_MAX {
                    typing.push(c);
                }
            }
            for _ in 0..k.backspaces {
                typing.pop();
            }
        }
        if k.esc {
            if self.prompt.is_some() {
                self.prompt = None;
            } else if self.target.is_some() {
                self.target = None;
                self.folder = None;
            } else {
                return Some(Done::Close);
            }
        }
        if k.enter && !k.esc {
            if let Some(file) = &self.prompt {
                if self.matches_edited_file(file) {
                    self.overwrite_prompt = true;
                } else {
                    return self.finish_export(false);
                }
            } else if self.draft_open {
                self.start_export();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ssr-addzone-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("arenas/mine")).unwrap();
        for p in ["Alpha", "Beta"] {
            std::fs::write(
                d.join(format!("arenas/mine/{p}.arena")),
                pack::sample_bytes(p),
            )
            .unwrap();
        }
        std::fs::write(d.join("arenas/mine/Broken.arena"), b"junk").unwrap();
        d
    }

    fn names(z: &AddZone) -> Vec<String> {
        z.arenas().into_iter().map(|a| a.name).collect()
    }

    /// Pack `name` of the folder "mine" for `t`.
    fn pick(z: &mut AddZone, t: Target, name: &str) {
        z.browse(t);
        z.open_folder(0);
        let i = z.folders[0]
            .packs
            .iter()
            .position(|p| p.name == name)
            .unwrap();
        z.pick_pack(i);
    }

    #[test]
    fn main_then_subarenas_in_order() {
        let mut z = AddZone::crate_builder(&scratch("order"));
        z.pick_builtin(Target::Main, 0);
        pick(&mut z, Target::NewSub, "Beta");
        z.pick_builtin(Target::NewSub, 1);
        pick(&mut z, Target::NewSub, "Alpha");
        assert_eq!(names(&z), ["svs", "beta", "trench", "alpha"]);
        // Adding subarenas keeps the folder open for the next one.
        assert_eq!((z.target, z.folder), (Some(Target::NewSub), Some(0)));
    }

    #[test]
    fn replace_keeps_the_place() {
        let mut z = AddZone::crate_builder(&scratch("replace"));
        z.pick_builtin(Target::Main, 0);
        pick(&mut z, Target::NewSub, "Alpha");
        z.pick_builtin(Target::NewSub, 1);
        pick(&mut z, Target::Replace(Slot::Sub(0)), "Beta");
        assert_eq!(names(&z), ["svs", "beta", "trench"]);
        z.browse(Target::Replace(Slot::Main));
        z.pick_builtin(Target::Replace(Slot::Main), 1);
        assert!(z.message.is_some(), "Trench Wars is already a subarena");
        assert_eq!(names(&z), ["svs", "beta", "trench"]);
        pick(&mut z, Target::Replace(Slot::Main), "Alpha");
        assert_eq!(names(&z), ["alpha", "beta", "trench"]);
        assert_eq!(z.target, None);
        // Replacing a line by the same name is fine.
        pick(&mut z, Target::Replace(Slot::Sub(0)), "Beta");
        assert_eq!(z.message, None);
    }

    #[test]
    fn remove_main_brings_back_the_choices() {
        let mut z = AddZone::crate_builder(&scratch("remove"));
        z.pick_builtin(Target::Main, 0);
        z.pick_builtin(Target::NewSub, 1);
        let has_choices = |z: &AddZone| {
            z.columns()[1]
                .iter()
                .any(|r| r[0].hit == Some(Hit::Browse(Target::Main)))
        };
        assert!(!has_choices(&z));
        assert!(z.columns()[1]
            .iter()
            .any(|r| r.iter().any(|c| c.text == "Replace arena") && r[0].text == "  svs"));
        z.remove(Slot::Main);
        assert!(has_choices(&z));
        z.remove(Slot::Sub(0));
        assert!(z.arenas().is_empty());
    }

    #[test]
    fn duplicate_names_are_refused() {
        let mut z = AddZone::crate_builder(&scratch("dupes"));
        z.pick_builtin(Target::Main, 0);
        z.pick_builtin(Target::NewSub, 0);
        assert_eq!(
            z.message.as_deref(),
            Some("There's already an arena called svs in this zone.")
        );
        assert_eq!(names(&z), ["svs"]);
    }

    #[test]
    fn broken_packs_cant_be_picked() {
        let mut z = AddZone::crate_builder(&scratch("broken"));
        pick(&mut z, Target::Main, "Broken");
        assert!(z.main.is_none());
        assert!(z
            .message
            .as_deref()
            .unwrap()
            .starts_with("Broken can't be used: "));
        let rows = &z.columns()[2];
        assert!(rows
            .iter()
            .any(|r| r[0].colour == TextColour::Red && r[0].text.starts_with("  Broken (")));
    }

    #[test]
    fn export_needs_a_name_and_a_main_arena() {
        let mut z = AddZone::crate_builder(&scratch("needs"));
        z.click(Hit::New);
        z.start_export();
        assert!(z.prompt.is_none() && z.message.is_some());
        z.keys(&Keys {
            text: "My zone".chars().collect(),
            ..Default::default()
        });
        assert!(!z.can_export());
        z.pick_builtin(Target::Main, 0);
        assert!(z.can_export());
        z.start_export();
        assert_eq!(z.prompt.as_deref(), Some("My zone"));
    }

    #[test]
    fn export_writes_a_zone_that_reads_back() {
        let d = scratch("export");
        let mut z = AddZone::crate_builder(&d);
        z.name = "My zone".into();
        z.pick_builtin(Target::Main, 0);
        pick(&mut z, Target::NewSub, "Alpha");
        z.start_export();
        let arenas = z.arenas();
        let done = z.keys(&Keys {
            enter: true,
            ..Default::default()
        });
        assert_eq!(done, Some(Done::Stored("my zone".into())));
        let bytes = std::fs::read(d.join("crates/My zone.crate")).unwrap();
        let c = crate::zonecrate::read_zone(&bytes).unwrap();
        assert_eq!(c.name, "My zone");
        assert_eq!(c.arenas, arenas);
        assert!(!d.join("crates/My zone.crate.tmp").exists());
    }

    #[test]
    fn export_never_overwrites() {
        let d = scratch("overwrite");
        std::fs::create_dir_all(d.join("crates")).unwrap();
        std::fs::write(d.join("crates/MY ZONE.crate"), b"name = old\n").unwrap();
        let mut z = AddZone::crate_builder(&d);
        z.name = "My zone".into();
        z.pick_builtin(Target::Main, 0);
        z.start_export();
        let enter = Keys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(z.keys(&enter), None);
        assert_eq!(
            z.message.as_deref(),
            Some("A zone file called My zone already exists. Pick another name.")
        );
        assert_eq!(
            std::fs::read(d.join("crates/MY ZONE.crate")).unwrap(),
            b"name = old\n"
        );
        // A bad name is refused too, and the prompt stays.
        z.prompt = Some("bad/name".into());
        assert_eq!(z.keys(&enter), None);
        assert!(z.prompt.is_some() && z.message.is_some());
    }

    #[test]
    fn built_in_zone_names_are_refused() {
        let d = scratch("builtin-name");
        let mut z = AddZone::crate_builder(&d);
        z.name = "My zone".into();
        z.pick_builtin(Target::Main, 0);
        for name in ["SVS", "trench"] {
            z.prompt = Some(name.into());
            assert!(z.export(false).is_err(), "{name}");
        }
        assert!(!d.join("crates/SVS.crate").exists());
    }

    #[test]
    fn arena_names_are_lowercase_without_spaces() {
        let d = scratch("names");
        std::fs::write(
            d.join("arenas/mine/Flag Rush.arena"),
            pack::sample_bytes("x"),
        )
        .unwrap();
        std::fs::write(
            d.join("arenas/mine/flagrush.arena"),
            pack::sample_bytes("y"),
        )
        .unwrap();
        let mut z = AddZone::crate_builder(&d);
        pick(&mut z, Target::Main, "Flag Rush");
        assert_eq!(names(&z), ["flagrush"]);
        pick(&mut z, Target::NewSub, "flagrush");
        assert_eq!(
            z.message.as_deref(),
            Some("There's already an arena called flagrush in this zone.")
        );
    }

    #[test]
    fn windows_device_names_are_refused() {
        let mut z = AddZone::crate_builder(&scratch("device"));
        z.name = "My zone".into();
        z.pick_builtin(Target::Main, 0);
        for name in ["CON", "nul", "Com1", "lpt9", "aux", "PRN"] {
            z.prompt = Some(name.into());
            let e = z.export(false).unwrap_err();
            assert!(e.contains("Windows"), "{name}: {e}");
        }
        z.prompt = Some("console".into());
        assert!(z.export(false).is_ok());
    }

    #[test]
    fn scroll_stays_in_range_when_a_column_shrinks() {
        let mut z = AddZone::crate_builder(&scratch("shrink"));
        z.rows_visible = 4;
        z.pick_builtin(Target::Main, 0);
        pick(&mut z, Target::NewSub, "Alpha");
        pick(&mut z, Target::NewSub, "Beta");
        z.wheel(1, 50);
        z.remove(Slot::Sub(1));
        z.remove(Slot::Sub(0));
        // 7 rows now: the last 4 show, none blank.
        let v = z.visible(1);
        assert_eq!(v.len(), 4);
        assert_eq!(v[3][0].text, "  Load .arena pack");
    }

    #[test]
    fn a_pack_spoiled_after_opening_is_refused() {
        let d = scratch("spoiled");
        let mut z = AddZone::crate_builder(&d);
        z.browse(Target::Main);
        z.open_folder(0);
        std::fs::write(d.join("arenas/mine/Alpha.arena"), b"junk").unwrap();
        let i = z.folders[0]
            .packs
            .iter()
            .position(|p| p.name == "Alpha")
            .unwrap();
        z.pick_pack(i);
        assert!(z.main.is_none());
        assert!(z
            .message
            .as_deref()
            .unwrap()
            .starts_with("Alpha can't be used: "));
    }

    #[test]
    fn packs_are_checked_when_their_folder_opens() {
        let z = AddZone::crate_builder(&scratch("lazy"));
        assert!(
            z.folders[0].packs.iter().all(|p| p.problem.is_none()),
            "not read yet"
        );
        let mut z = z;
        z.browse(Target::Main);
        z.open_folder(0);
        let broken: Vec<&str> = z.folders[0]
            .packs
            .iter()
            .filter(|p| p.problem.is_some())
            .map(|p| p.name.as_str())
            .collect();
        assert_eq!(broken, ["Broken"]);
    }

    /// A zone file "Old one.crate" (svs + Alpha) and an old text crate.
    fn with_existing(name: &str) -> PathBuf {
        let d = scratch(name);
        std::fs::create_dir_all(d.join("crates")).unwrap();
        let alpha = ZoneArena {
            name: "alpha".into(),
            source: ArenaSource::Pack(pack::sample_bytes("alpha")),
            copy_of: None,
        };
        let svs = ZoneArena {
            name: "svs".into(),
            source: ArenaSource::Builtin("svs".into()),
            copy_of: None,
        };
        std::fs::write(
            d.join("crates/Old one.crate"),
            crate::zonecrate::write_zone("Old zone", &[svs, alpha]),
        )
        .unwrap();
        std::fs::write(d.join("crates/text.crate"), "name = T\nmap = svs\n").unwrap();
        d
    }

    #[test]
    fn add_zone_only_lists_crates_and_their_deployment_actions() {
        let d = with_existing("listed");
        let mut z = AddZone::new(&d);
        let [rows, middle, right] = z.columns();
        assert!(middle.is_empty() && right.is_empty());
        assert_eq!(
            rows.iter().map(|r| r[0].text.as_str()).collect::<Vec<_>>(),
            ["Existing Zone Crate files", "  Old one", "  text"]
        );
        assert_eq!(rows[1][0].hit, None);
        assert_eq!(rows[1][1].text, "Redeploy");
        assert_eq!(rows[1][1].hit, Some(Hit::Deploy(0)));
        assert_eq!(z.click(Hit::Existing(0)), None);
        assert_eq!(z.click(Hit::Export), None);
        assert!(!z.can_export());
    }

    #[test]
    fn a_zone_file_loads_for_editing() {
        let d = with_existing("load");
        let path = d.join("crates/Old one.crate");
        let numbered = crate::zonecrate::with_number(&std::fs::read(&path).unwrap(), "abc");
        std::fs::write(&path, numbered.unwrap()).unwrap();
        let mut z = AddZone::crate_builder(&d);
        z.click(Hit::Existing(0));
        assert!(z.name.is_empty() && z.main.is_none());
        assert_eq!(z.columns()[0][1][0].colour, TextColour::Yellow);
        assert_eq!(z.columns()[0][1][1].hit, Some(Hit::Edit(0)));
        assert_eq!(z.columns()[0][1][2].hit, Some(Hit::Delete(0)));
        z.click(Hit::Edit(0));
        assert_eq!(z.name, "Old zone");
        assert_eq!(names(&z), ["svs", "alpha"]);
        assert_eq!(z.editing.as_deref(), Some("Old one"));
        // Export puts it back in the same file (it is the zone being edited).
        z.pick_builtin(Target::NewSub, 1);
        z.start_export();
        assert_eq!(z.prompt.as_deref(), Some("Old one"));
        let enter = Keys {
            enter: true,
            ..Default::default()
        };
        let path = z.base.join("crates/Old one.crate");
        let original = std::fs::read(&path).unwrap();
        assert_eq!(z.keys(&enter), None);
        assert!(z.overwrite_prompt);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(z.keys(&enter), None, "Enter never confirms an overwrite");
        z.click(Hit::ConfirmOverwrite(false));
        assert_eq!(z.prompt.as_deref(), Some("Old one"));
        assert_eq!(z.keys(&enter), None);
        assert_eq!(
            z.click(Hit::ConfirmOverwrite(true)),
            Some(Done::Stored("old one".into()))
        );
        let bytes = std::fs::read(z.base.join("crates/Old one.crate")).unwrap();
        let c = crate::zonecrate::read_zone(&bytes).unwrap();
        assert_eq!(c.arenas.len(), 3);
        // Still the same zone to its players' scores.
        assert_eq!(crate::zonecrate::number_of(&bytes).as_deref(), Some("abc"));
        // Another file's name is still refused.
        z.prompt = Some("text".into());
        assert!(z.export(false).is_err());
    }

    #[test]
    fn crate_filename_can_be_changed_after_declining_overwrite() {
        let d = with_existing("rename");
        let mut z = AddZone::crate_builder(&d);
        let original = d.join("crates/Old one.crate");
        let bytes = std::fs::read(&original).unwrap();
        z.click(Hit::Existing(0));
        z.click(Hit::Edit(0));
        z.click(Hit::Export);
        let enter = Keys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(z.keys(&enter), None);
        assert!(z.overwrite_prompt);
        z.click(Hit::ConfirmOverwrite(false));
        z.keys(&Keys {
            backspaces: 3,
            ..Default::default()
        });
        assert_eq!(z.prompt.as_deref(), Some("Old "));
        z.keys(&Keys {
            text: "copy".chars().collect(),
            ..Default::default()
        });
        assert_eq!(z.keys(&enter), Some(Done::Stored("old copy".into())));
        assert!(d.join("crates/Old copy.crate").is_file());
        assert_eq!(std::fs::read(&original).unwrap(), bytes);
    }

    #[test]
    fn new_opens_a_blank_active_draft() {
        let mut z = AddZone::crate_builder(&with_existing("new"));
        let typing = Keys {
            text: "Sample".chars().collect(),
            ..Default::default()
        };
        z.keys(&typing);
        assert!(z.name.is_empty());
        z.rows_visible = 5;
        assert!(z
            .visible(0)
            .iter()
            .flatten()
            .any(|c| c.hit == Some(Hit::New)));
        z.click(Hit::Existing(0));
        z.click(Hit::Edit(0));
        z.click(Hit::New);
        assert!(z.draft_open && z.name.is_empty() && z.main.is_none());
        assert!(z.selected.is_none() && z.editing.is_none());
        z.keys(&typing);
        z.keys(&Keys {
            backspaces: 3,
            ..Default::default()
        });
        assert_eq!(z.name, "Sam");
    }

    #[test]
    fn redeploy_puts_a_zone_back_unchanged() {
        let d = with_existing("redeploy");
        let path = d.join("crates/Old one.crate");
        let original = std::fs::read(&path).unwrap();
        std::fs::write(d.join("crates/removed.txt"), "; old format\nold one\n").unwrap();
        let mut z = AddZone::new(&d);
        let lib = crate::library::Library::load_from(&d).0;
        assert!(!crate::zone_crates(&lib).iter().any(|(k, _)| k == "old one"));
        assert_eq!(z.columns()[0][1][1].text, "Redeploy");
        assert_eq!(
            z.click(Hit::Deploy(0)),
            Some(Done::Deployed("old one".into()))
        );
        assert_eq!(std::fs::read(path).unwrap(), original);
        let lib = crate::library::Library::load_from(&d).0;
        assert!(crate::zone_crates(&lib).iter().any(|(k, _)| k == "old one"));
    }

    #[test]
    fn depot_builds_crate_without_deploying_and_add_zone_can_deploy_it() {
        let d = scratch("depot-build");
        let mut z = AddZone::crate_builder(&d);
        z.name = "Stored zone".into();
        z.pick_builtin(Target::Main, 0);
        pick(&mut z, Target::NewSub, "Alpha");
        z.start_export();
        let enter = Keys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(z.keys(&enter), Some(Done::Stored("stored zone".into())));
        assert!(d.join("crates/Stored zone.crate").is_file());
        assert!(z.name.is_empty() && z.main.is_none());
        let (lib, _) = crate::library::Library::load_from(&d);
        assert!(lib.zone_files.contains_key("stored zone"));
        assert!(!crate::zone_crates(&lib)
            .iter()
            .any(|(k, _)| k == "stored zone"));
        assert!(z.existing.iter().any(|e| e.file == "Stored zone"));
        assert!(z.columns()[0]
            .iter()
            .flatten()
            .all(|c| !matches!(c.hit, Some(Hit::Deploy(_)))));
        assert_eq!(z.click(Hit::Deploy(0)), None);
        let mut add = AddZone::new(&d);
        assert_eq!(add.columns()[0][1][1].text, "Deploy");
        assert_eq!(
            add.click(Hit::Deploy(0)),
            Some(Done::Deployed("stored zone".into()))
        );
        assert_eq!(AddZone::new(&d).columns()[0][1][1].text, "Redeploy");
        let (lib, _) = crate::library::Library::load_from(&d);
        assert!(crate::zone_crates(&lib)
            .iter()
            .any(|(k, _)| k == "stored zone"));
    }

    #[test]
    fn a_newly_imported_crate_waits_for_deployment() {
        let d = scratch("import");
        assert!(AddZone::new(&d).existing.is_empty());
        std::fs::write(
            d.join("crates/Imported.crate"),
            "name = Imported\nmap = svs\nships = svs\nmode = none\n",
        )
        .unwrap();
        let lib = crate::library::Library::load_from(&d).0;
        assert!(!crate::zone_crates(&lib)
            .iter()
            .any(|(key, _)| key == "imported"));
        let mut add = AddZone::new(&d);
        assert_eq!(add.columns()[0][1][1].text, "Deploy");
        assert_eq!(
            add.click(Hit::Deploy(0)),
            Some(Done::Deployed("imported".into()))
        );
    }

    #[test]
    fn depot_deletion_requires_yes_and_leaves_source_arena_packs() {
        let d = with_existing("depot-delete");
        let path = d.join("crates/Old one.crate");
        let mut z = AddZone::crate_builder(&d);
        z.name = "Unsaved draft".into();
        z.pick_builtin(Target::Main, 0);
        assert_eq!(z.click(Hit::Delete(0)), None);
        assert_eq!(z.delete_name(), Some("Old one"));
        assert!(path.exists());
        z.click(Hit::ConfirmDelete(false));
        assert!(path.exists());
        z.click(Hit::Delete(0));
        z.keys(&Keys {
            esc: true,
            ..Default::default()
        });
        assert!(path.exists());
        z.click(Hit::Delete(0));
        assert_eq!(
            z.click(Hit::ConfirmDelete(true)),
            Some(Done::Deleted("old one".into()))
        );
        assert!(!path.exists());
        assert_eq!(z.existing.len(), 1);
        assert_eq!(z.existing[0].file, "text");
        assert!(d.join("crates/text.crate").exists());
        assert!(d.join("arenas/mine/Alpha.arena").exists());
        assert_eq!(z.name, "Unsaved draft");
        assert!(z.main.is_some());
    }

    #[test]
    fn deployed_and_stored_crates_share_one_file_in_both_windows() {
        let d = scratch("shared-crates");
        let mut add = AddZone::crate_builder(&d);
        add.name = "Shared zone".into();
        add.pick_builtin(Target::Main, 0);
        add.start_export();
        let enter = Keys {
            enter: true,
            ..Default::default()
        };
        assert_eq!(add.keys(&enter), Some(Done::Stored("shared zone".into())));
        crate::library::set_removed(&d, "shared zone", false).unwrap();
        let path = d.join("crates/Shared zone.crate");
        let original = std::fs::read(&path).unwrap();
        let mut depot = AddZone::crate_builder(&d);
        assert_eq!(depot.existing.len(), 1);
        assert_eq!(depot.existing[0].file, "Shared zone");

        // A duplicate filename, even with different case, must be refused.
        depot.name = "shared ZONE".into();
        depot.pick_builtin(Target::Main, 1);
        depot.start_export();
        assert_eq!(depot.keys(&enter), None);
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert_eq!(AddZone::new(&d).existing.len(), 1);

        // Leave the failed filename prompt before selecting a crate to edit.
        depot.keys(&Keys {
            esc: true,
            ..Default::default()
        });
        depot.click(Hit::Existing(0));
        depot.click(Hit::Edit(0));
        depot.pick_builtin(Target::NewSub, 1);
        depot.start_export();
        depot.prompt = Some("shared ZONE".into());
        assert_eq!(depot.keys(&enter), None);
        assert_eq!(
            depot.click(Hit::ConfirmOverwrite(true)),
            Some(Done::Stored("shared zone".into()))
        );
        assert_eq!(depot.existing.len(), 1);
        let edited = std::fs::read(&path).unwrap();
        assert_eq!(
            crate::zonecrate::read_zone(&edited).unwrap().arenas.len(),
            2
        );
        assert!(!crate::library::Library::load_from(&d)
            .0
            .removed
            .contains("shared zone"));
        let mut add = AddZone::new(&d);
        assert_eq!(add.existing.len(), 1);
        assert_eq!(
            add.click(Hit::Deploy(0)),
            Some(Done::Deployed("shared zone".into()))
        );
        assert_eq!(std::fs::read(&path).unwrap(), edited);

        // Removing from Local Zones leaves the shared file in both menus.
        crate::library::set_removed(&d, "shared zone", true).unwrap();
        let mut depot = AddZone::crate_builder(&d);
        assert_eq!(depot.existing.len(), 1);
        assert_eq!(AddZone::new(&d).existing.len(), 1);
        depot.click(Hit::Delete(0));
        assert_eq!(
            depot.click(Hit::ConfirmDelete(true)),
            Some(Done::Deleted("shared zone".into()))
        );
        assert!(!path.exists());
        assert!(AddZone::new(&d).existing.is_empty());
    }

    #[test]
    fn legacy_custom_crates_are_discoverable_but_reserved_names_are_protected() {
        let d = with_existing("legacy-shared");
        let path = d.join("crates/text.crate");
        std::fs::write(
            &path,
            "name = Legacy\nmap = svs\nships = svs\nmode = none\n",
        )
        .unwrap();
        std::fs::write(d.join("crates/svs.crate"), b"reserved").unwrap();
        let mut add = AddZone::new(&d);
        let mut depot = AddZone::crate_builder(&d);
        assert_eq!(add.existing.len(), 2);
        assert_eq!(depot.existing.len(), 2);
        assert_eq!(depot.existing[1].file, "text");
        assert_eq!(
            add.click(Hit::Deploy(1)),
            Some(Done::Deployed("text".into()))
        );
        depot.click(Hit::Existing(1));
        depot.click(Hit::Edit(1));
        assert!(depot.editing.is_none());
        assert!(depot.main.is_none());
        depot.click(Hit::Delete(1));
        assert_eq!(
            depot.click(Hit::ConfirmDelete(true)),
            Some(Done::Deleted("text".into()))
        );
        assert!(!path.exists());
        assert!(d.join("crates/svs.crate").exists());
    }

    #[test]
    fn long_lists_scroll_with_the_wheel() {
        let mut z = AddZone::crate_builder(&scratch("wheel"));
        z.rows_visible = 4;
        z.pick_builtin(Target::Main, 0);
        for _ in 0..3 {
            pick(&mut z, Target::NewSub, "Alpha");
            pick(&mut z, Target::NewSub, "Beta");
        }
        // Main arena, its line, blank, heading, 6 choices, blank, heading,
        // 2 subarenas (the rest were refused as duplicates).
        let n = z.columns()[1].len();
        assert_eq!(n, 14);
        z.wheel(1, 50);
        assert_eq!(z.visible(1).len(), 4);
        assert_eq!(z.visible(1)[3][0].text, "  beta");
        z.wheel(1, -50);
        assert_eq!(z.visible(1)[0][0].text, "Main arena");
        z.wheel(9, 1);
    }

    #[test]
    fn a_crate_whose_only_arena_was_deleted_can_still_be_edited() {
        use crate::arena_builder::{manage, pack};
        let base = std::env::temp_dir().join(format!("ssr-empty-crate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let path = pack::path_for(&base, "Old arena");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, pack::sample_bytes("Old arena")).unwrap();
        std::fs::create_dir_all(base.join("crates")).unwrap();
        let only = ZoneArena {
            name: "oldarena".into(),
            source: ArenaSource::Pack(std::fs::read(&path).unwrap()),
            copy_of: None,
        };
        std::fs::write(
            base.join("crates/only.crate"),
            crate::zonecrate::write_zone("Only", &[only]),
        )
        .unwrap();
        manage::remove(&base, &path).unwrap();
        let mut depot = AddZone::crate_builder(&base);
        let i = (depot.existing.iter())
            .position(|e| e.file == "only")
            .unwrap();
        depot.click(Hit::Existing(i));
        depot.click(Hit::Edit(i));
        assert_eq!(depot.editing.as_deref(), Some("only"));
        assert!(depot.main.is_none());
    }
}
