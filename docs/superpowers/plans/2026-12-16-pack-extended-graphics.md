# Extended graphics in the arena pack — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Arena Extended graphics editor picks an arena pack, flies it, and saves the graphics assignments into that pack (never into a game mode).

**Architecture:** Packs gain a `graphics.txt` (unkeyed `graphic <slot> = <picture>` lines, or `graphic none = none`) and `ArenaPack.assignments`. `Start` carries a pack's assignments; `ExtendedPlan::for_arena` prefers them over the mode's lines. The graphics editor (`ModeBuilder` with `Workspace::ArenaGraphicsEditor`) replaces its three columns with a pack list and saves through `manage::save`, so zone crate copies follow.

**Tech Stack:** Rust workspace (`crates/modes`, `crates/client`), macroquad UI, zip packs.

**Spec:** `docs/superpowers/specs/2026-12-16-pack-extended-graphics-design.md`

## Global Constraints

- Never create or write a game mode file from the graphics editor.
- Re-saving a game mode, Save pack, Save as new settings file, and pack rename must never change a pack's assignments.
- A cleared set is saved as one `graphic none = none` line and stays cleared.
- Old packs (no `graphics.txt`) use their mode copy's `graphic` lines for the pack's map (`from map`, i.e. `p.from[1]`); nothing already made is lost.
- Fresh (non-pack) arenas, including the Game mode builder's test, keep using the mode's `graphic` lines.
- Every list moves with the mouse wheel; nothing is selected when the window opens.
- Log events with `crate::freeze_log::event`.
- CI's clippy is newer than local: use `is_none_or`, `is_multiple_of`, `as_chunks` (see HANDOFF).

## Review Focus

1. A zone crate holding the pack is played after graphics are saved → it shows the new graphics (test in Task 4).
2. A picture assigned earlier was later deleted from `extended graphics\` → saving keeps the pack's own copy instead of dropping it (Task 4).
3. Pack opened in the arena builder, then Save pack / Save as new settings file → graphics unchanged (Task 3).
4. `graphics.txt` names an event the pack's mode doesn't have → not drawn (Task 3); dropped on the next save.
5. No arena packs at all → the editor says how to make one instead of an empty window (Task 6).

---

### Task 1: The graphics list format (`modes`)

**Files:**
- Modify: `crates/modes/src/lib.rs`

**Interfaces:**
- Produces: `pub fn graphics_list_text(set: &[(baseduel::GraphicSlot, String)]) -> String` and `pub fn parse_graphics_list(text: &str) -> Vec<(baseduel::GraphicSlot, String)>`.

- [ ] **Step 1: Write the failing test** `graphics_list_round_trips` in `lib.rs` tests:

```rust
let set = vec![(GraphicSlot::FlagTaken, "red/taken.png".to_owned())];
let t = graphics_list_text(&set);
assert_eq!(t, "graphic flag-taken = red/taken.png\n");
assert_eq!(parse_graphics_list(&t), set);
assert_eq!(graphics_list_text(&[]), "graphic none = none\n");
assert!(parse_graphics_list("graphic none = none\n").is_empty());
assert!(parse_graphics_list("; c\ngraphic bogus = a.png\n").is_empty());
```

- [ ] **Step 2: Run** `cargo test -p modes graphics_list` — FAIL (not defined).
- [ ] **Step 3: Implement** both: text = `set_extended("", None, set)` with a trailing newline; parse = unkeyed `graphic` lines via `graphic_key`, `GraphicSlot::from_id`, skipping `none` and unknown ids.
- [ ] **Step 4: Run** `cargo test -p modes` — PASS.
- [ ] **Step 5: Commit** "modes: graphics list text for arena packs".

### Task 2: Packs carry `graphics.txt`

**Files:**
- Modify: `crates/client/src/arena_builder/pack.rs` (struct, `files`, `read_bytes`, `sample_bytes`), every `ArenaPack { .. }` literal (`grep -rn "ArenaPack {" crates/client/src`).

**Interfaces:**
- Consumes: Task 1.
- Produces: `ArenaPack.assignments: Option<Vec<(GraphicSlot, String)>>`; `impl ArenaPack { pub fn graphics_in_force(&self) -> Vec<(GraphicSlot, String)> }` — `assignments` if Some, else the mode copy's `graphics_for(&self.from[1])` (empty if the mode doesn't parse).

- [ ] **Step 1: Failing tests** in `pack.rs`:
  - `graphics_txt_round_trips`: a pack with `assignments: Some(vec![(FlagTaken, "red/t.png")])` → `read_bytes(&encode(&p))` equals `p`; the zip lists `graphics.txt`.
  - `cleared_set_stays_cleared`: `assignments: Some(vec![])` round-trips to `Some(vec![])`.
  - `old_pack_uses_its_modes_lines`: `assignments: None`, mode text with `graphic flag-taken on red/redstar.lvl = red/t.png`, `from[1] = "red/redstar.lvl"` → `graphics_in_force()` is that one line; `encode` writes no `graphics.txt`.
- [ ] **Step 2: Run** `cargo test -p client pack::` — FAIL.
- [ ] **Step 3: Implement**: `files` adds `("graphics.txt", graphics_list_text(..))` when `Some`; `read_bytes` sets `Some(parse_graphics_list(..))` when the file exists, else `None`. Other literals get `assignments: None`.
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** "Arena packs keep their own extended graphics list".

### Task 3: Arenas from packs draw the pack's graphics; the arena builder keeps them

**Files:**
- Modify: `crates/client/src/arena_builder/mod.rs` (`Start`, `start_from_bytes`, `to_pack`), `crates/client/src/extended.rs` (`for_arena`, new helper), every `Start { .. }` literal.

**Interfaces:**
- Consumes: Task 2.
- Produces: `Start.assignments: Option<Vec<(GraphicSlot, String)>>` (Some for packs); `pub fn extended::graphics_of(mode: &modes::Mode, start: &Start) -> Vec<(GraphicSlot, String)>` = `start.assignments` (filtered to `mode.kind.graphic_slots()`, Base Duel included) else `mode.graphics_for(&map_key(start))`; `pub fn extended::pictures_used(list: &[(GraphicSlot, String)], have: &BTreeMap<String, Vec<u8>>) -> BTreeMap<String, Vec<u8>>`.

- [ ] **Step 1: Failing tests** (arena_builder tests unless noted):
  - `pack_assignments_win_over_the_modes_lines` (extended.rs): mode has `graphic flag-taken on k = a.png`, start has `assignments: Some(vec![(FlagClaimed, "b.png")])` → `graphics_of` is the FlagClaimed line.
  - `unknown_events_are_not_drawn` (extended.rs): a Free play mode with `assignments: Some(vec![(WarpIn, "w.png")])` → `graphics_of` is empty.
  - `building_a_pack_carries_the_modes_graphics`: start's mode text has `graphic flag-taken on <from[1]> = red/t.png`, `start.extended` holds `red/t.png` → after `build("A")`, `pack::read` gives `assignments == Some(vec![(FlagTaken, "red/t.png")])` and `extended` holds the PNG.
  - `save_pack_and_save_as_keep_the_graphics`: open a pack with assignments, edit a value, `save()` (Yes on the confirmation) and `save_as("other")` → pack still has the same assignments and pictures.
  - `re_saving_the_mode_leaves_pack_graphics_alone`: `manage::update_mode(base, name, new_text)` → pack's assignments unchanged.
  - `renaming_a_pack_keeps_its_graphics`: `manage::rename` → renamed pack has the assignments.
- [ ] **Step 2: Run** `cargo test -p client` — the new tests FAIL.
- [ ] **Step 3: Implement**: `start_from_bytes` sets `assignments: Some(p.graphics_in_force())`; fresh starts `None`; `for_arena` uses `graphics_of`; `to_pack` writes `assignments: Some(graphics_of(..))` and `extended: pictures_used(..)` (replacing `used_pictures` there).
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** "Arenas from packs draw the pack's own graphics".

### Task 4: Saving graphics into a pack (and its zone crate copies)

**Files:**
- Modify: `crates/client/src/arena_builder/manage.rs` (add `save_pack_graphics`, remove `update_mode_graphics` and its tests).

**Interfaces:**
- Consumes: Tasks 2–3.
- Produces: `pub fn save_pack_graphics(base: &Path, path: &Path, set: &[(GraphicSlot, String)], pictures: &BTreeMap<String, Vec<u8>>) -> Result<(), String>` — reads the pack, sets `assignments = Some(set)`, `extended = pictures_used(set, pack.extended ∪ pictures)`, saves with `manage::save`.

- [ ] **Step 1: Failing tests**:
  - `graphics_go_into_the_pack_and_its_crate_copies`: a pack also embedded in a zone crate (as existing `manage` tests build one) → after `save_pack_graphics`, both the pack and the crate's copy read back with the set and the PNG.
  - `a_deleted_picture_keeps_the_packs_copy`: pack already holds `red/t.png`; `pictures` is empty → after saving the same set the pack still holds `red/t.png`.
  - `no_mode_file_is_written`: `library/modes` has the same files before and after.
- [ ] **Step 2: Run** `cargo test -p client manage::` — FAIL.
- [ ] **Step 3: Implement** `save_pack_graphics`; delete `update_mode_graphics`.
- [ ] **Step 4: Run** `cargo test -p client` — PASS (fix callers in Task 5's code by stubbing if needed; Task 5 replaces them).
- [ ] **Step 5: Commit** "Save extended graphics into an arena pack".

### Task 5: The graphics editor works on a pack

**Files:**
- Modify: `crates/client/src/mode_builder/mod.rs` (state, `new`, `choose_pack`, `take_preview`, `save_assignments`, `is_base_duel`, rewrite its graphics-editor tests).

**Interfaces:**
- Consumes: Tasks 2–4; `pack::folders`, `arena_builder::start_from_pack`.
- Produces: `pub struct PackRow { pub name: String, pub path: PathBuf, pub detail: String, pub problem: Option<String> }` (`detail` = "<mode name> · <settings file> · <map file>"); `ModeBuilder.packs: Vec<PackRow>`, `ModeBuilder.pack: Option<usize>`; `pub fn choose_pack(&mut self, i: usize)`; `save_assignments(&mut self) -> Result<PathBuf, String>` returning the pack path.

- [ ] **Step 1: Failing tests** (replace the old mode-saving graphics editor tests):
  - `editor_lists_packs_and_nothing_is_chosen`: two packs in a scratch `arenas\` → `packs.len() == 2`, `pack == None`, `existing_modes` empty.
  - `choosing_a_pack_loads_its_assignments`: pack with `(FlagTaken, "red/t.png")` → `assigned_graphic(FlagTaken)` is that picture; `can_edit_graphics()`.
  - `a_broken_pack_cant_be_chosen`: problem row → `choose_pack` leaves `pack == None` and sets `status` to the problem.
  - `the_test_arena_is_the_pack`: after `edit_graphics()`, `take_preview()` gives the pack's settings/map/mode text, `pack == Some(path)`, and `assignments == Some(current list)`.
  - `saving_writes_the_pack_not_a_mode`: assign, `save_assignments()` → pack reads back the set; no file added under `library/modes`; `status` is "Saved the assignments into <pack>."; back to the list (`choosing`).
  - `base_duel_pack_offers_warp_in`: a Base Duel pack (bdeg testdata) → `is_base_duel()`, warp-in tiles non-empty.
- [ ] **Step 2: Run** `cargo test -p client mode_builder` — FAIL.
- [ ] **Step 3: Implement**: graphics workspace loads `packs` from `pack::folders` (folder order, then pack order), not `existing_modes`; `choose_pack` reads the `Start`, parses the mode, sets `mode_picked`, `graphic_slots` (`kind.graphic_slots()`), `scan` (Base Duel bases or default), `warp_in_tiles`, `assigned_graphics` (`Asset::from_choice`), clears `unsaved`, logs "graphics editor: pack <name> chosen"; `take_preview` in the graphics workspace returns the pack `Start` with `assignments = Some(assignment_list())` and `extended` = pack pictures ∪ `assignment_pictures()`; `save_assignments` calls `save_pack_graphics`, reloads that pack's row, logs "graphics editor saved N assignments into pack <name>". Remove the "<mode> - <map>" copy path and the linked-mode fill-in for this workspace.
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** "Arena Extended graphics editor works on arena packs".

### Task 6: The pack list window

**Files:**
- Modify: `crates/client/src/mode_builder/draw.rs` (graphics-workspace picker layout, `Click::Pack(usize)`, wheel), `crates/client/src/main.rs` (`SSR_GRAPHICS_EDITOR=<pack name>` dev option).

**Interfaces:**
- Consumes: Task 5.
- Produces: `Click::Pack(usize)`.

- [ ] **Step 1: Failing tests** in draw.rs:
  - `pack_rows_are_clickable`: layout with two packs → `hit` on the second row's name gives `Click::Pack(1)`; `click` chooses it.
  - `edit_graphics_shows_once_a_pack_is_chosen`: no `EditGraphics` hit before choosing, one after.
  - `wheel_scrolls_the_pack_list`: 60 packs → wheel down moves the first shown row.
  - `no_packs_says_how_to_make_one`: empty `arenas\` → a line "No arena packs yet: build one in the Arena builder."
  - `broken_pack_row_is_red`.
- [ ] **Step 2: Run** `cargo test -p client mode_builder::draw` — FAIL.
- [ ] **Step 3: Implement**: in `layout_at`, graphics workspace + `choosing` → title, "Arena packs:" heading, per pack a name line (yellow when chosen, red with problem when broken) and an indented detail line, scrolled by `scroll[0]`; then status, `[ Edit Extended Graphics ]` when `can_edit_graphics()`, Exit. Dev option opens the named pack and presses Edit.
- [ ] **Step 4: Run** `cargo test --workspace` and `cargo clippy --workspace --all-targets -- -D warnings` — PASS, no warnings.
- [ ] **Step 5: Screenshots** at `SSR_WINDOW=1200x650` and `1920x1080`: the list (`SSR_MENU` path or dev option without Edit) and the test arena with the browser; remove test files from `target/debug` afterwards.
- [ ] **Step 6: Commit** "Pack list for the Arena Extended graphics editor".

### Task 7: Docs, CI, delivery

**Files:**
- Modify: `docs/DESIGN.md` (rewrite "Extended graphics travel with the game mode" to this design; note the 2026-12-16 change), `docs/PROGRESS.md`, `.github/workflows/ci.yml` (append `|| github.ref == 'refs/heads/pack-extended-graphics'` to both `if:` lines).

- [ ] **Step 1:** Update the docs and CI lines.
- [ ] **Step 2: Run** `cargo fmt --all -- --check`, full tests, clippy — PASS.
- [ ] **Step 3: Commit and push** with `git -c push.negotiate=true push`.
- [ ] **Step 4:** Wait for the **push** run (not the pull_request run) to pass; give the owner its link and the artifact name `subspace-eternal-v0.0.1-windows-x86_64`.
- [ ] **Step 5:** Whole-branch review by one fresh reviewer; fix Critical/Important; open the PR (`gh api .../pulls`), check `mergeable`, give the owner the link.
