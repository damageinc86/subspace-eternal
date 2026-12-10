# Arena Builder Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Engineering → Arena builder: choose a game mode, a compatible settings file and a map, fly the arena live with the mode running, adjust arena settings in the shared settings panel, and build a self-contained `.arena` pack; the settings editor becomes "Ship settings editor" and both editors gray out each other's sections.

**Architecture:** The settings editor's panel is cut out into `client/src/settings_panel/` (state + layout + drawing + input), driven through a `Host` trait. `ShipEditor` and the new `ArenaBuilder` are its two hosts; `main.rs` holds one `Editor` enum. The arena's game is built like a zone's (map, settings, mode runner, pictures) without bots. Packs are zip files written by a small store-only zip writer (reader also inflates, via the existing `miniz_oxide`).

**Tech Stack:** Rust, macroquad, `miniz_oxide` (already a client dependency), crates `sim`, `modes`.

**Spec:** `docs/superpowers/specs/2026-12-09-arena-builder-design.md`

## Global Constraints

- Owner is not a programmer: all on-screen text is plain language.
- `sim` stays dependency-free and deterministic; nothing in `sim` changes physics.
- The `conf\` file and map an arena starts from are never written by the builder; "Save as new settings file" saves inside the pack only.
- Defaults for missing settings are SubSpace/Continuum's (`ship_editor::info::default_value`).
- Compatibility = `mode_editor::compat::problems` (any value the game can read is acceptable).
- Names: settings-set rules (`sets::valid_name`), case ignored when checking a name is free.
- Folders next to the game: `maps\<folder>\*.lvl`, `arenas\<name>\<name>.arena`, `conf\`.
- Engineering order: "Ship settings editor", "Arena builder", "Game mode editor", "Bot editor", then the rest.
- Session log (`freeze_log::event`): builder opened; mode/settings/map/pack chosen; compatible copy made (values changed); pack built/saved (path, contents); save as new settings file; flag game restarted.
- fmt, clippy `-D warnings`, all tests green; the settings editor's existing tests keep passing (moved, not weakened).

## Review Focus

1. A `maps` folder that doesn't exist, is empty, or holds a non-`.lvl` or broken `.lvl` file: the first window still works; broken maps show red with a reason and can't be chosen. Test in Task 4.
2. A pack zipped by Windows' own "Send to → Compressed folder" (deflated entries) opens. Test in Task 3.
3. A crash or full disk while saving a pack never leaves a half-written `.arena`: write to `<name>.arena.tmp`, then rename. Test in Task 3 (the temp file is gone and the old pack intact when writing fails).
4. A reopened pack whose settings don't fit its mode (edited by hand) opens with the reason shown and Save refused. Test in Task 6.
5. Ship settings: the arena sections are grayed, but Brick settings stay editable. Test in Task 2.

---

### Task 1: Cut the shared settings panel out of the settings editor

A move with no behaviour change. Existing `ship_editor` tests move with the code and keep passing unchanged in substance.

**Files:**
- Create: `crates/client/src/settings_panel/mod.rs` (state, rows, sections, typing, prompt), `crates/client/src/settings_panel/panel.rs` (moved from `ship_editor/panel.rs`: Layout, Hit, apply, type_keys, prompt_keys, draw)
- Modify: `crates/client/src/ship_editor/mod.rs` (ShipEditor = Panel + its ship-only parts), `crates/client/src/main.rs`

**Interfaces:**
- Produces:
```rust
// settings_panel/mod.rs
pub struct Panel { pub name: String, pub doc: ConfDoc, saved: ConfDoc, sections: Vec<String>,
    pub section: usize, pub search: String, pub typing: Option<Field>, pub status: Option<String>,
    pub prompt: Option<Prompt>, pub scroll: usize, pub section_scroll: usize,
    pub drag: Option<ValueId>, pub leave_after_save_as: bool }
pub enum Field { Search, Value(ValueId, String), SaveAs(String) }   // moved
pub type ValueId = (String, String);                                 // moved
pub enum Prompt { Unsaved }                                          // moved
pub struct SectionRow { .. }  pub enum Row { Heading(String), Value { .., locked: Option<&'static str> } } // moved
impl Panel {
    pub fn new(name: String, doc: ConfDoc) -> Panel;
    pub fn section_name(&self) -> &str;
    pub fn section_list(&self) -> Vec<SectionRow>;
    pub fn rows(&self) -> Vec<Row>;
    pub fn select(&mut self, index: usize) -> Option<String>;    // the chosen section's name
    /// Clamp/convert typed text and write it into `doc`; Some((old, new)) when it changed.
    pub fn set_value(&mut self, section: &str, key: &str, text: &str, limits: Option<(i64, i64)>) -> Result<Option<(String, String)>, String>;
    pub fn dirty(&self) -> bool;  pub fn mark_saved(&mut self);  pub fn revert(&mut self);
}
pub enum Button { Revert, Save, SaveAs, Exit, Extra(u8) }
pub trait Host {
    fn panel(&self) -> &Panel;
    fn panel_mut(&mut self) -> &mut Panel;
    /// Extra top-strip buttons: (id, label, lit), e.g. the target modes.
    fn extra_buttons(&self) -> Vec<(u8, &'static str, bool)>;
    fn extra_pressed(&mut self, game: &mut Game, id: u8);
    fn save_label(&self) -> &'static str;          // "Save"
    fn save_as_label(&self) -> &'static str;       // "Save as"
    /// Narrower limits than the game reads, for `key` (None: the game's).
    fn limits(&self, section: &str, key: &str) -> Option<(i64, i64)>;
    /// `key` of `section` just changed in the doc: apply it to `game`.
    fn changed(&mut self, game: &mut Game, section: &str, key: &str);
    fn section_chosen(&mut self, game: &mut Game, section: &str);
    fn save(&mut self) -> Result<(), String>;
    fn save_as(&mut self, name: &str) -> Result<(), String>;
}
// settings_panel/panel.rs: same functions as before, taking `&mut dyn Host` (draw: `&dyn Host`).
```
- `ShipEditor { pub panel: Panel, pub file: PathBuf, pub targets: Targets }` implements `Host` (changed = today's `game.set_setting` + `apply_start_value` / `grant_for_setting` / `grant_for_arena_setting`; section_chosen = change ship; extra buttons = target modes; save/save_as = today's).

- [ ] **Step 1:** Move the code and its tests; fix paths (`ed.doc` → `ed.panel.doc` etc. in tests).
- [ ] **Step 2: Run** `cargo test -p client ship_editor settings_panel` — every moved test passes (same count as before: compare `cargo test -p client 2>&1 | grep "test result"` before and after: 316 passed).
- [ ] **Step 3:** fmt, clippy clean. **Commit** `Settings panel: shared by settings editors (no change in behaviour)`.

### Task 2: Section owners; Ship settings editor

**Files:** Modify `ship_editor/info.rs`, `settings_panel/mod.rs`, `hangar/panels.rs`, `ship_editor/picker.rs` (title text).

**Interfaces:**
- Produces: `pub enum Owner { Ships, Arena }`; `info::owner_of(section: &str) -> Owner` (Ships, Weapons, Abilities groups → Ships; everything else → Arena; `Brick` → Ships); `Panel::new(name, doc, owner: Owner)`; rows of sections not owned get `locked: Some("- edited in arena builder")` (Ships panel) or `Some("- edited in ship settings")` (Arena panel); `set_value` on them returns `Err("Edited in the arena builder.")` / `Err("Edited in ship settings.")`.

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn ship_settings_gray_the_arena_sections() {
    assert_eq!(info::owner_of("Warbird"), Owner::Ships);
    assert_eq!(info::owner_of("Bomb"), Owner::Ships);
    assert_eq!(info::owner_of("Brick"), Owner::Ships);
    for s in ["Flag", "Periodic", "Door", "Misc", "Prize", "PrizeWeight", "Spawn", "Latency", "Unknown"] {
        assert_eq!(info::owner_of(s), Owner::Arena, "{s}");
    }
    let mut p = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Ships);
    assert_eq!(p.set_value("Flag", "FlagReward", "1500", None), Err("Edited in the arena builder.".into()));
    assert!(p.set_value("Brick", "BrickSpan", "12", None).is_ok());
    // rows of Door carry the note:
    let door = p.section_list().iter().find(|r| r.label.contains("Door")).unwrap().index;
    p.select(door);
    assert!(p.rows().iter().all(|r| !matches!(r, Row::Value { locked: None, .. })));
    let mut a = Panel::new("t".into(), ConfDoc::parse(SVS), Owner::Arena);
    assert_eq!(a.set_value("Warbird", "MaximumSpeed", "1", None), Err("Edited in ship settings.".into()));
}
```
plus in `hangar/panels.rs`: `station_entries(0)[..4] == ["Ship settings editor", "Arena builder", "Game mode editor", "Bot editor"]` (update the old index tests).
- [ ] **Step 2: Run** — FAIL. **Step 3:** implement (locked rows as in the earlier lock: gray, note line, no clicks). Remove the old `flag_settings_are_edited_here_until_the_arena_builder` test (superseded). **Step 4:** checks green. **Step 5: Commit** `Ship settings editor: arena sections are edited in the arena builder`.

### Task 3: Arena packs

**Files:** Create `crates/client/src/arena_builder/mod.rs` (for now `pub mod pack;`), `arena_builder/pack.rs`, `arena_builder/zip.rs`. Modify `main.rs` (`mod arena_builder;`).

**Interfaces:**
- Produces:
```rust
// zip.rs
pub fn write(files: &[(String, Vec<u8>)]) -> Vec<u8>;              // stored entries, CRC-32
pub fn read(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String>; // stored and deflated entries
// pack.rs
pub struct ArenaPack { pub name: String,
    pub settings_name: String, pub settings: String,   // "pub.conf"
    pub map_name: String, pub map: Vec<u8>,            // "jav.lvl"
    pub mode_name: String, pub mode: String,           // "vie-turf.mode"
    pub graphics: Option<(String, BTreeMap<String, Vec<u8>>)>, // picture pack name -> files (pack.txt + pictures)
    pub from: [String; 3] }                             // where settings, map, mode came from
pub fn arenas_dir(base: &Path) -> PathBuf;                         // base/arenas
pub fn path_for(base: &Path, name: &str) -> PathBuf;               // base/arenas/<name>/<name>.arena
pub fn write(path: &Path, p: &ArenaPack) -> Result<(), String>;    // via <path>.tmp then rename
pub fn read(path: &Path) -> Result<ArenaPack, String>;
pub struct PackEntry { pub name: String, pub path: PathBuf, pub problem: Option<String> }
pub fn list(base: &Path) -> Vec<PackEntry>;                        // sorted by name
```
`arena.txt` lines: `name = `, `settings = `, `map = `, `mode = `, `graphics = ` (if any), `from settings = `, `from map = `, `from mode = `. Picture files live under `graphics/<pack>/`.

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn pack_round_trips() { /* write then read an ArenaPack with graphics; equal */ }
#[test] fn windows_zipped_pack_opens() {
    // A deflated entry, as Windows' "Compressed (zipped) folder" makes: build it in the test
    // with miniz_oxide::deflate::compress_to_vec and a hand-made local header (method 8).
    // read() returns the original bytes.
}
#[test] fn failed_save_leaves_the_old_pack() {
    // write a pack; make <path>.tmp a directory so writing the temp file fails;
    // write() is Err; the old pack still reads; no stray file but the blocking dir.
}
#[test] fn list_marks_broken_packs() {
    // arenas/good/good.arena (valid), arenas/bad/bad.arena (garbage), arenas/empty/ (no pack):
    // names ["bad", "good"]; bad has problem Some(..); empty is not listed.
}
#[test] fn missing_parts_are_named() {
    // a zip without arena.txt -> Err("This .arena has no arena.txt.")
    // arena.txt naming a map not in the zip -> Err("The map jav.lvl is missing from this .arena.")
}
```
- [ ] **Step 2: Run** — FAIL. **Step 3: Implement** (CRC-32: the standard 0xEDB88320 table; zip local headers + central directory + end record; read via the central directory). **Step 4:** checks green. **Step 5: Commit** `Arena packs: .arena files (zip) with their own copies`.

### Task 4: The maps folder

**Files:** Create `crates/client/src/arena_builder/maps.rs`.

**Interfaces:**
- Produces:
```rust
pub struct MapEntry { pub name: String, pub file: String, pub bytes: Vec<u8>, pub problem: Option<String> }
pub struct MapFolder { pub name: String, pub maps: Vec<MapEntry> }
pub fn maps_dir(base: &Path) -> PathBuf;                 // base/maps
pub fn folders(base: &Path) -> Vec<MapFolder>;           // "Built-in" first (svs, trench), then subfolders by name
```
- [ ] **Step 1: Write failing test** `maps_folder_lists_folders_and_broken_maps`: no `maps` dir → only "Built-in" with ["svs", "trench"]; `maps/jav/a.lvl` (copy of built-in trench bytes), `maps/jav/b.lvl` (garbage), `maps/jav/readme.txt`, `maps/empty/` → folders ["Built-in", "empty", "jav"]; jav maps ["a", "b"], b.problem == Some("This map can't be read.") (use `sim::map::TileMap::from_lvl`); readme not listed.
- [ ] **Steps 2–5:** run (FAIL), implement, checks green, **commit** `Arena builder: maps folder`.

### Task 5: The arena's game

**Files:** Modify `crates/client/src/game.rs`; `arena_builder/mod.rs`.

**Interfaces:**
- Produces:
```rust
// arena_builder/mod.rs
pub struct Start { pub mode_name: String, pub mode_text: String, pub settings_name: String,
    pub settings_text: String, pub map_name: String, pub map: Vec<u8>,
    pub pack: Option<PathBuf>, pub graphics: Option<(String, crate::library::PackFiles)>,
    pub from: [String; 3] }
/// Remove the mode's warp spots that aren't open space on `map`; warnings like
/// "warp spot 285, 482 is inside a wall on this map".
pub fn drop_blocked_warps(mode: &mut modes::Mode, map: &sim::map::TileMap) -> Vec<String>;
// game.rs
impl Game {
    /// The arena builder's game: the map, every setting, the mode running; no bots.
    pub fn arena(start: &Start, kind: ShipKind) -> Result<(Game, Vec<String>), String>; // warnings
    /// Start the flag game, the mode and the scores again.
    pub fn restart_flag_game(&mut self);
}
```
- [ ] **Step 1: Write failing tests**

```rust
#[test] fn arena_game_runs_the_mode_without_bots() {
    // Start from built-in trench settings + trench map + trench-turf mode:
    // Game::arena ok; no warnings; g.mode_info.name == "Trench Wars turf"; no bots; player alive after ticks.
}
#[test] fn warps_in_walls_are_dropped_with_a_warning() {
    // trench-turf mode on the built-in svs map: warnings mention "inside a wall";
    // the dropped spots are gone from the mode's TurfRules.
}
#[test] fn restarting_the_flag_game_clears_scores() {
    // give the player points, restart_flag_game(): points 0, mode runner fresh (not playing).
}
```
- [ ] **Steps 2–5:** run (FAIL), implement (`from_crate`'s map/cfg/mode/runner steps without the lineup; spawns from the settings as zones do), checks green, **commit** `Arena builder: the arena's game, mode running`.

### Task 6: The arena builder editor (panel host)

**Files:** Modify `arena_builder/mod.rs`; remove `#![allow(dead_code)]` from `mode_editor/compat.rs` once used.

**Interfaces:**
- Consumes: Tasks 1–5; `mode_editor::compat::{problems, summary, limits}`.
- Produces:
```rust
pub struct ArenaBuilder { pub panel: Panel, pub start: Start, pub mode: modes::Mode,
    /// Set by Build arena pack (new arena) or by opening one.
    pub pack: Option<PathBuf>, pub warnings: Vec<String> }
impl ArenaBuilder {
    pub fn open(start: Start, warnings: Vec<String>) -> ArenaBuilder;   // Panel owner Arena; status shows unfit reason / warnings
    pub fn fits(&self) -> Result<(), String>;                           // problems summary
    pub fn build(&mut self, base: &Path, name: &str) -> Result<PathBuf, String>; // new pack
}
impl Host for ArenaBuilder { /* save_label "Build arena pack" (new) / "Save pack" (opened);
   save_as_label "Save as new settings file"; limits = compat::limits for Flag/Periodic;
   changed: game.set_setting, and restart_flag_game when MaxFlags, CarryFlags or FlagMode changed;
   save (opened pack) rewrites the pack; save (new) starts typing the arena's name (Field::SaveAs
   reused with a "Name of the arena:" prompt) then build(); save_as(name): settings_name = name.conf,
   and rewrite the pack if one is open; never touches conf\ */ }
```
The Flag and Periodic sections are listed first under the label "Game mode - <mode name>" (a reopened pack's: "<name> (in this pack)").

- [ ] **Step 1: Write failing tests**

```rust
#[test] fn flag_values_stay_inside_the_mode() {
    // Standard VIE + SVS: set MaxFlags "0" -> stored "1"; FlagMode "2" -> "0"; fits() Ok.
}
#[test] fn building_a_pack_copies_and_leaves_originals() {
    // conf/pub/pub.conf + map: change Door setting, build(base, "My arena"):
    // arenas/My arena/My arena.arena reads back with the edited value; pub.conf unchanged;
    // build again with "my ARENA" -> Err (taken).
}
#[test] fn save_as_new_settings_file_stays_in_the_pack() {
    // after build, save_as("pub turf"): pack's settings_name == "pub turf.conf"; conf/ has no "pub turf".
}
#[test] fn unfit_reopened_pack_refuses_to_save() {
    // pack whose settings have FlagMode=1 with mode vie-flags: open -> status mentions "FlagMode is 1, needs 0";
    // save() Err with that reason.
}
#[test] fn mode_label_and_order() {
    // section_list()[0].label starts with "Game mode - Standard VIE flag game"; Flag and Periodic first.
}
#[test] fn changing_max_flags_restarts_the_flag_game() { /* via Host::changed on a Game::arena game */ }
```
- [ ] **Steps 2–5:** run (FAIL), implement, checks green, **commit** `Arena builder: the editor`.

### Task 7: The first window

**Files:** Create `arena_builder/picker.rs`.

**Interfaces:**
- Produces:
```rust
pub enum PickerResult { Launch(Start), Close }
pub struct Picker { /* modes, sets, folders, packs, column, choices, page */ }
impl Picker {
    pub fn new(base: &Path, conf: &Path) -> Picker;
    pub fn handle(&mut self, key: EditorKey) -> Option<PickerResult>;
    pub fn type_char(&mut self, c: char); pub fn backspace(&mut self);
    pub fn compatible(&self) -> Vec<usize>; pub fn incompatible(&self) -> Vec<(usize, String)>;
    pub fn copy_compatible(&mut self, set: usize, name: &str) -> Result<(), String>; // writes conf/<name>, says which values changed
    pub fn lines(&self) -> Vec<Line>; pub fn hit_local(&self, x: f32, y: f32) -> Option<Hit>;
    pub fn click(&mut self, hit: Hit) -> Option<PickerResult>; pub fn draw(&self, font: &BitmapFont);
    pub fn help_line(&self) -> String;
}
```
Columns: Game modes | Settings files (Compatible / Incompatible with reason and "[Create new compatible copy?]") | Map folders | Maps. Bottom: "[ Edit the arena settings of this map with this mode and settings file? ]" lit when all chosen, then Yes/No; "[ Open/edit existing .arena pack ]" opens a pack list page (broken packs red). Built-in sets "(built in)". Bot editor look (reuse `mode_editor::draw`'s `Line`, `wrap`, `scroll` helpers — make them `pub(crate)`).

- [ ] **Step 1: Write failing tests** `choosing_all_four_lights_the_button` (Launch carries the chosen mode/settings/map texts), `compatible_copy_from_the_first_window` (message "Made tw vie: FlagMode 2 -> 0, MaxFlags 0 -> 1, CarryFlags 0 -> 1"; appears under Compatible, chosen; bad/taken name refused, nothing written), `incompatible_files_cannot_launch`, `opening_a_pack_launches_with_its_copies` (Start.pack is Some, texts from the pack), `every_line_fits_the_window`.
- [ ] **Steps 2–5:** run (FAIL), implement, checks green, **commit** `Arena builder: first window`.

### Task 8: Wiring, docs

**Files:** Modify `hangar/panels.rs`, `hangar/mod.rs`, `join.rs`, `main.rs`, `docs/DESIGN.md`, `docs/PROGRESS.md`.

**Interfaces:**
- Produces: `PanelResult::OpenArenaBuilder`, `HangarEvent::OpenArenaBuilder`; `Join::arena(ship: ShipKind, start: Start) -> Join` and `Join::arena_start(&self) -> Option<&Start>`; in `main.rs` `enum Editor { Ship(ShipEditor), Arena(ArenaBuilder) }` with `fn host(&mut self) -> &mut dyn Host` replacing `ship_editor: Option<ShipEditor>` everywhere; the arena's tiles texture from its map; picture pack from `Start.graphics` when present; `SSR_ARENA_BUILDER=<mode key>,<conf name>,<folder>/<map>` starts inside the builder.

- [ ] **Step 1: Write failing test** in `hangar/panels.rs`: `arena_builder_entry_opens_it` (line 1 → `OpenArenaBuilder`, line 2 → `OpenModeEditor`, line 3 → `OpenBotEditor`; click and keys).
- [ ] **Step 2:** run (FAIL). **Step 3:** implement the wiring; DESIGN.md "Arena builder" section rewritten as built (link the spec and this plan); "Ship settings editor" section: arena sections grayed; PROGRESS.md entry.
- [ ] **Step 4:** fmt, clippy, all tests; xvfb screenshots: `SSR_ARENA_BUILDER=vie-flags,<a test conf>,Built-in/svs` and the first window from the hangar (Engineering → Arena builder). Look at both.
- [ ] **Step 5: Commit** `Arena builder: Engineering entry and wiring`.
