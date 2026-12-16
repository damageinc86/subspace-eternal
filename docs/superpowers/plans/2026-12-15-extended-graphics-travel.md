# Extended graphics that travel with the game mode — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Extended graphics assigned in the Arena Extended graphics editor are saved in the game mode file, carried by arena packs and zone crates (with their PNGs), and drawn wherever the arena is played or edited; the editor gets the owner's new flow; the arena builder keeps Base Duel forks' settings edits; opened packs list only their own mode.

**Architecture:** Assignments become `graphic ...` lines in the mode text (`modes` crate). A pure, texture-free `ExtendedPlan` (slot → picture name, picture bytes, warp-in tiles) is built from a `Start` by `Game::arena` and stored on `Game`; `main.rs` turns it into textures (`ArenaGraphics`) whenever the plan changes and draws from that instead of from `ModeBuilder`. Packs store the PNGs under `extended/` in the zip; fresh arenas read them from the `extended graphics` folder.

**Tech Stack:** Rust workspace (`sim`, `modes`, `client` with macroquad). Tests: `cargo test --workspace`; lint: `cargo clippy --workspace --all-targets -- -D warnings`; `cargo fmt --all -- --check`.

**Spec:** `docs/superpowers/specs/2026-12-15-extended-graphics-travel-design.md`

## Global Constraints

- `sim` stays dependency-free; textures only in `client` drawing code (tests have no GL).
- Mode file lines (before `[Details]`): `graphic <slot-id> = <folder>/<file>` (Base Duel) and `graphic <slot-id> on <maps folder>/<map file> = <folder>/<file>` (other modes); picture paths relative to `extended graphics\`.
- In a `.arena` zip the PNGs live at `extended/<folder>/<file>`; a played pack uses only its own copies.
- Built-in modes and settings files are never overwritten; the original settings file is never replaced.
- Every list keeps mouse-wheel scrolling; every new event goes to the session log (`freeze_log::event`).
- CI clippy is newer than local: no `x % n == 0`, `map_or(true, ..)`, `chunks_exact(N)`, constant `assert!`.

## Review Focus

- A PNG named by a mode but missing on this PC: the arena still loads, other graphics draw, the editor and log say which is missing (Task 4, Task 5).
- A pack built on another PC (pictures only inside the pack): it draws its graphics with no `extended graphics` folder present (Task 2).
- Saving assignments for the plain "Base Duel" template or a built-in mode: an own copy is saved, the built-in is untouched (Task 5).
- A mode whose name holds a pack in a zone crate: Yes updates the crate's copy too, and a crate holding a pack of another mode is unchanged (Task 5).
- Leaving the editor with unsaved assignments by [Exit] or the hangar: asked first, nothing written on No (Task 5).

---

### Task 1: Assignments in the mode text

**Files:**
- Modify: `crates/modes/src/baseduel.rs` (`GraphicSlot::from_id`, `set_settings`), `crates/modes/src/lib.rs` (parse `graphic` lines, `Mode::extended`, `set_extended`)

**Interfaces:**
- Produces: `pub struct ExtendedGraphic { pub slot: baseduel::GraphicSlot, pub map: Option<String>, pub picture: String }`; `Mode.extended: Vec<ExtendedGraphic>`; `impl Mode { pub fn graphics_for(&self, map_key: &str) -> Vec<(GraphicSlot, String)> }` (Base Duel: entries with `map == None`; others: entries with `map == Some(map_key)`, any case); `pub fn set_extended(text: &str, map: Option<&str>, set: &[(GraphicSlot, String)]) -> String` (replaces that map's `graphic` lines, keeps others and `[Details]`); `GraphicSlot::from_id(&str) -> Option<GraphicSlot>`; `baseduel::set_settings(text: &str, folder: &str, file: &str) -> String`.

- [ ] **Step 1: Write the failing tests** in `lib.rs` tests:
  - `graphic_lines_round_trip`: text with `graphic warp-in = deva/warp.png` and `graphic round-result on bd/bdeg.lvl = gold/win.png` parses to two `ExtendedGraphic`s; `set_extended(text, None, &[(MatchStartCountdown, "red/red.digits.png")])` replaces only the unkeyed lines; `[Details]` lines survive; `graphics_for("BD/BDEG.LVL")` on a turf mode finds the keyed one.
  - `unknown_graphic_slot_is_an_error`: `graphic nonsense = a/b.png` → `Err` naming the line.
  - In `baseduel.rs`: `set_settings_rewrites_the_locked_settings_file` — `mode_text` with `settings folder = bd` / `settings = bdeg.conf` → `set_settings(.., "bd", "bdeg doors.conf")` parses to `settings_file == Some("bdeg doors.conf")`, bases unchanged.
- [ ] **Step 2: Run** `cargo test -p modes` — expect the new tests to fail to compile.
- [ ] **Step 3: Implement** the interfaces above (key = `graphic <id>[ on <map>]`, split at the first ` on `).
- [ ] **Step 4: Run** `cargo test -p modes` — all pass.
- [ ] **Step 5: Commit** `modes: extended graphics lines in the mode text`.

### Task 2: Packs and starts carry the pictures

**Files:**
- Modify: `crates/client/src/arena_builder/pack.rs` (`ArenaPack.extended`), `crates/client/src/arena_builder/mod.rs` (`Start.extended`, `start_from_bytes`, `to_pack`), `crates/client/src/arena_builder/picker.rs` (`start()` fills pictures), `crates/client/src/mode_builder/mod.rs` (`take_preview` fills pictures)
- Create: `crates/client/src/extended.rs`

**Interfaces:**
- Consumes: `Mode::graphics_for` (Task 1).
- Produces: `ArenaPack.extended: BTreeMap<String, Vec<u8>>` (key = picture name `folder/file`, stored as `extended/<key>`); `Start.extended: BTreeMap<String, Vec<u8>>`; `pub fn extended::map_key(start: &Start) -> String` (= `start.from[1]`, e.g. `bd/bdeg.lvl`); `pub fn extended::pictures_from_disk(base: &Path, mode: &modes::Mode, map_key: &str) -> (BTreeMap<String, Vec<u8>>, Vec<String>)` (missing files → warning text, skipped).

- [ ] **Step 1: Write the failing tests**:
  - `pack.rs`: `extended_pictures_round_trip` — a pack with `extended = {"deva/warp.png": [1,2,3]}` written and read back is equal; the zip holds `extended/deva/warp.png`.
  - `arena_builder/mod.rs`: `a_built_pack_carries_its_mode_pictures` — `Start` whose `mode_text` has `graphic warp-in = deva/warp.png` and `extended` holding that PNG → `build("A")` → `start_from_pack` has the same `extended`; `building_ignores_pictures_the_map_does_not_use` (a keyed line for another map is not copied).
  - `extended.rs`: `missing_pictures_are_skipped_with_a_warning`.
- [ ] **Step 2: Run** `cargo test -p client extended` — fail.
- [ ] **Step 3: Implement**; `to_pack` keeps only pictures named by `graphics_for(map_key)`.
- [ ] **Step 4: Run** `cargo test -p client` — pass (existing pack tests get `extended: BTreeMap::new()`).
- [ ] **Step 5: Commit** `Packs carry their mode's extended pictures`.

### Task 3: The game owns the plan; main draws from it

**Files:**
- Modify: `crates/client/src/extended.rs` (`ExtendedPlan`, `ArenaGraphics`), `crates/client/src/game.rs` (`Game.extended`, `Game::arena`), `crates/client/src/mode_builder/graphics.rs` (`Graphic::from_bytes`), `crates/client/src/main.rs` (draw sites)

**Interfaces:**
- Produces: `pub struct ExtendedPlan { pub id: u64, pub graphics: Vec<(GraphicSlot, String)>, pub pictures: BTreeMap<String, Vec<u8>>, pub warp_in: BTreeSet<(i64, i64)> }` with `ExtendedPlan::none()` and `ExtendedPlan::new(graphics, pictures, warp_in)` (fresh `id` from an `AtomicU64`); `Game.extended: ExtendedPlan` set by `Game::arena` from `start` (warp-in = both warp tiles of every Base Duel base); `pub struct ArenaGraphics` with `load(plan: &ExtendedPlan) -> (ArenaGraphics, Vec<String>)`, `id()`, `has(GraphicSlot) -> bool`, `draw_world(cam, tick)`, `draw_countdown(slot, seconds) -> bool`, `draw_result(slot, elapsed) -> bool` (same placement rules as today's `ModeBuilder` methods, which are removed); `Graphic::from_bytes(name: &str, bytes: &[u8]) -> Result<Graphic, String>`.

- [ ] **Step 1: Write the failing tests**: `game.rs` `arena_from_a_pack_has_its_extended_plan` (a Base Duel pack with a warp-in picture → `Game::arena` → `extended.graphics` has `WarpIn`, `warp_in` has 96 tiles for bdeg, `pictures` holds the PNG); `extended.rs` `each_plan_has_its_own_id`.
- [ ] **Step 2: Run** — fail.
- [ ] **Step 3: Implement**; in `main.rs` keep `let mut arena_gfx = ArenaGraphics::none()`, reload when `arena_gfx.id() != game.extended.id` (log warnings), and replace every `mode_builder…has_graphic / draw_graphic_* / draw_world_graphics` use with `arena_gfx`.
- [ ] **Step 4: Run** `cargo test --workspace`, then a screenshot of `SSR_MODE_BUILDER=bd/bdeg SSR_STARTBD=1` with a warp-in assigned shows it.
- [ ] **Step 5: Commit** `Extended graphics are drawn from the arena, everywhere`.

### Task 4: Arena builder keeps the fork's settings, shows its graphics

**Files:**
- Modify: `crates/client/src/arena_builder/mod.rs` (`save_named`), `crates/client/src/mode_editor/files.rs` (`replace_text`)

**Interfaces:**
- Consumes: `baseduel::set_settings` (Task 1).
- Produces: `pub fn files::replace_text(base: &Path, name: &str, text: &str) -> Result<PathBuf, String>` (own modes only; built-in → `Err`).

- [ ] **Step 1: Write the failing test** `save_as_moves_a_base_duel_fork_to_the_new_settings_file`: own mode "BD fork" (Base Duel, `settings folder = bd`, `settings = bdeg.conf`), arena opened on it with `conf/bd/bdeg.conf` on disk → `save_as("bdeg doors")` → `library/modes/BD fork.mode` parses with `settings_file == Some("bdeg doors.conf")`; `start.mode_text` the same; a built-in mode is left alone (no error, no change).
- [ ] **Step 2: Run** — fail. **Step 3: Implement.** **Step 4: Run** — pass.
- [ ] **Step 5: Commit** `Arena builder: a Base Duel fork follows its new settings file`.

### Task 5: The graphics editor's new flow and Save

**Files:**
- Modify: `crates/client/src/mode_builder/mod.rs`, `crates/client/src/mode_builder/draw.rs`, `crates/client/src/arena_builder/manage.rs` (`update_mode` takes pictures), `crates/client/src/main.rs` (live plan, leave question)

**Interfaces:**
- Consumes: Tasks 1–3.
- Produces: `ModeBuilder::edit_graphics()` (enters the test arena and opens the browser together); `ModeBuilder::take_live_plan() -> Option<ExtendedPlan>` (after any assign/clear while flying); `ModeBuilder::save_assignments() -> Result<PathBuf, String>`; `ModeBuilder::unsaved_graphics() -> bool`; draw `Click::{SaveGraphicsYes, SaveGraphicsNo}`, `SAVE_GRAPHICS_PROMPT = "Save assignments and return to main Arena Extended graphics editor window?"`; `manage::update_mode(base, mode_name, mode_text, pictures: &dyn Fn(&str) -> BTreeMap<String, Vec<u8>>) -> Result<Vec<String>, String>` (the `&str` is the pack's map key).

- [ ] **Step 1: Write the failing tests** (`mode_builder` tests, temp folders, bdeg map, a `deva/warp.png` in `extended graphics`):
  - `edit_extended_graphics_enters_the_arena_at_once`: after picking mode/settings/map, `click(EditGraphics)` → `take_preview()` is `Some`, browser open, no "Enter arena to test graphics assignments?" line in the layout.
  - `assigning_while_flying_refreshes_the_arena`: assign WarpIn → `take_live_plan()` has WarpIn; nothing written to disk yet.
  - `editor_buttons_are_clear_all_then_the_save_question`: layout lines in order `[ Clear All Assignments ]`, `SAVE_GRAPHICS_PROMPT`, `[ Yes ]`, `[ No ]`; no `[ Back ]`.
  - `yes_saves_into_the_mode_and_updates_its_packs`: own Base Duel fork + a pack and a zone crate holding it → Yes → mode file has `graphic warp-in = deva/warp.png`, the pack and the crate's pack copy have the line and `extended/deva/warp.png`, the editor is back at the main window.
  - `no_keeps_editing_unsaved`; `exit_with_unsaved_assignments_asks`.
  - `yes_on_a_template_or_built_in_saves_an_own_copy` (name `<mode> - <map stem>`, built-in untouched).
  - `old_side_folder_assignments_are_picked_up` (a `library/arena-graphics/maps/bd/bdeg.lvl.warp-in` file → WarpIn assigned on opening; nothing written there afterwards).
- [ ] **Step 2: Run** — fail. **Step 3: Implement** (assignments in memory until Yes; side folder read-only). **Step 4: Run** `cargo test --workspace` — pass; screenshot the editor window.
- [ ] **Step 5: Commit** `Graphics editor: enter at once, live refresh, Save assignments into the mode`.

### Task 6: Opened packs list only their own mode

**Files:**
- Modify: `crates/client/src/arena_builder/picker.rs` (`select_pack`)

- [ ] **Step 1: Write the failing test** `an_opened_pack_lists_only_its_own_mode`: open a pack → the draft picker's `modes` has exactly the pack's mode; settings and map columns still work; Base Duel stays locked.
- [ ] **Step 2: Run** — fail. **Step 3: Implement** (draft `modes` = that one entry, `current[0] = 0`). **Step 4: Run** — pass.
- [ ] **Step 5: Commit** `Opened arena packs list only their own game mode`.

### Task 7: The owner's flow end to end; docs; delivery

**Files:**
- Modify: `docs/DESIGN.md`, `docs/PROGRESS.md`; test in `crates/client/src/arena_builder/mod.rs`

- [ ] **Step 1: Write the test** `owners_flow_graphics_reach_the_zone`: fork settings beside the original → Base Duel fork saved on it → graphics assigned and saved (Yes) → arena builder on the fork builds a pack → pack added to a zone crate → `zonecrate` arena loaded through `start_from_bytes` → `Game::arena` → `extended.graphics` non-empty and pictures present, settings text has the door edit.
- [ ] **Step 2: Run** `cargo test --workspace`, clippy, fmt — all clean.
- [ ] **Step 3: Docs**: DESIGN (graphics in modes/packs, editor flow, fork follows settings, opened packs), PROGRESS entry.
- [ ] **Step 4: Commit and push**; wait for the **push** run; one fresh reviewer (opus) on the branch; fix Critical/Important; send the owner the push run's link.
