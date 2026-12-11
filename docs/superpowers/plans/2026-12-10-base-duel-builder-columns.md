# Game Mode Builder: Three Columns Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** The Game mode builder chooses mode, settings file and map in three columns, flies the scanned map with the chosen settings, and saves with `[ Save mode as... ]`.

**Spec:** `docs/superpowers/specs/2026-12-10-base-duel-design.md`, section "Change 2026-12-10 ... three columns".

## Global Constraints
- Settings list = the arena picker's (`arena_builder::picker::load_sets`, made `pub(crate)`): Built-in SVS and Trench Wars, then `conf\` folders' `.conf` files.
- Wheel scrolls every list; `cargo fmt`, clippy `-D warnings`, `cargo test --workspace` green.

## Review Focus
1. No settings file chosen: Scan refuses with "Choose a settings file and a map first." (test).
2. A settings file whose spawn is outside the map or in a wall: the game's own spawn rules apply (no new code).

### Task 1: Settings in the builder, three columns, Save mode as...
**Files:** `crates/client/src/mode_builder/mod.rs` (fields `sets: Vec<SetRef>`, `set_folder: usize`, `set: Option<usize>`, `choosing: bool`; `pub fn set_folders(&self) -> Vec<String>`, `pub fn sets_in_folder(&self) -> Vec<usize>`, `pub fn choose_set(&mut self, i: usize)`; `update` uses the chosen set's text and file name), `crates/client/src/mode_builder/draw.rs` (choosing page: three columns centred; flying page: the left panel with `[ Save mode as... ]`, `[ Exit ]`, `[ Change ]`), `crates/client/src/arena_builder/picker.rs` (`pub(crate) fn load_sets`), `crates/client/src/main.rs` (`SSR_MODE_BUILDER=<conf folder>/<set>,<maps folder>/<map>`).

- [ ] **Step 1: Failing tests** (`mode_builder/mod.rs`): `flies_with_the_chosen_settings` (a `conf/bd/bdeg.conf` with `[Spawn] Team0-X=512 ...` in the temp program dir; choose it and `bdeg`; the `Start` from `update` has `settings_name == "bdeg.conf"` and that text); `scan_needs_settings_and_a_map` (status "Choose a settings file and a map first."); `change_reopens_the_columns` (after the scan `choosing == false`; `Click::Change` sets it true); draw.rs: the flying page has a line `[ Save mode as... ]`.
- [ ] **Step 2: Run** `cargo test -p client mode_builder` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → PASS; check by eye on a virtual screen (both pages).
- [ ] **Step 5: Commit**; DESIGN.md line updated; push.
