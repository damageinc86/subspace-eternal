# Game Mode Editor Trim Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the Game mode editor about modes only, keep the compatibility rules for the arena builder, make `[Flag]`/`[Periodic]` editable again in the settings editor, then start branch `arena-builder` from the result.

**Architecture:** Remove the compatibility lists, compatible copies and flag panel from `ModeEditor` and its drawing; keep `modes::compat` and `mode_editor::compat` (tested, marked as kept for the arena builder); remove the settings editor's lock.

**Tech Stack:** Rust, existing client crate.

**Spec:** `docs/superpowers/specs/2026-12-09-game-mode-editor-design.md`, section "Revision: modes only; compatibility moves to the arena builder".

## Global Constraints

- Owner chose "trim it now"; the owner then asked for a branch `arena-builder` holding this session's work.
- No file on the owner's disk changes format; existing modes, crates and settings files keep working.
- fmt, clippy `-D warnings` and all tests stay green (CI).

## Review Focus

1. After the trim, the Game mode editor still makes, renames, re-describes and deletes own modes by keys and mouse — existing `mode_editor` tests stay and pass.
2. A settings file's `[Flag]` value can be edited and saved in the settings editor again — test in Task 2.
3. Nothing in the trimmed window refers to settings files — test in Task 1.
4. `mode_editor::compat` keeps passing its tests although nothing in the game calls it yet — kept with `#[allow(dead_code)]` and a comment naming the arena builder.
5. The Engineering entry and `SSR_MODE_EDITOR` still open the editor — existing hangar test.

---

### Task 1: Modes-only Game mode editor

**Files:** Modify `crates/client/src/mode_editor/mod.rs`, `draw.rs`, `compat.rs`.

- [ ] **Step 1: Replace tests.** Delete tests `lists_compatible_and_incompatible`, `compatible_copy_appears_and_is_chosen`, `flag_panel_respects_mode_limits`, `leaving_with_unsaved_flags_asks`, draw tests `clicks_find_modes_and_copy_buttons` and the flag half of `every_line_fits_the_window`. Add:

```rust
#[test]
fn right_side_is_about_the_mode_only() {
    let (_, _, mut ed) = setup("modes-only");
    choose(&mut ed, "Standard VIE flag game");
    assert_eq!(ed.right_rows(), [Right::Name, Right::Details]);
    ed.new_mode(1, "Mine").unwrap();
    assert_eq!(ed.right_rows(), [Right::Name, Right::Delete, Right::Details]);
    assert!(ed.lines().iter().all(|l| !l.text.contains("settings files") && !l.text.contains("copy")));
}
```

- [ ] **Step 2: Run** `cargo test -p client mode_editor` — FAIL (compatible rows still listed).
- [ ] **Step 3: Implement.** Remove `Right::{Set, Copy}`, `Naming::Copy`, `Page::{Flags, Unsaved}`, `Flags`, `FlagRow`, `SetRef`, `sets`/`conf` fields, `compatible`, `incompatible`, `copy_compatible`, `open_flags`, `flag_rows`, `set_flag`, `save_flags`, `revert_flags`, `flags_dirty`, `flags_open`, the flag key/typing code and `Hit::{Flag, Step}`, and their drawing. `ModeEditor::new(base: &Path)` (no `conf`); update `main.rs` callers. `mode_editor::compat` stays with `#![allow(dead_code)]` and a module comment: kept for the arena builder (owner, 2026-12-09).
- [ ] **Step 4: Run** `cargo test --workspace`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo fmt --check` — all clean.
- [ ] **Step 5: Commit** `Game mode editor: modes only (compatibility moves to the arena builder)`.

### Task 2: Flag settings editable again in the settings editor

**Files:** Modify `crates/client/src/ship_editor/{info.rs, mod.rs, panel.rs}`.

- [ ] **Step 1: Replace** test `flag_and_periodic_are_edited_elsewhere` and panel test `locked_values_take_no_clicks` with:

```rust
#[test]
fn flag_settings_are_edited_here_until_the_arena_builder() {
    let (mut game, mut ed) = open("flag-edit");
    ed.set_value_in(&mut game, "Flag", "FlagReward", "1500").unwrap();
    assert_eq!(ed.doc.get("Flag", "FlagReward"), Some("1500"));
}
```

- [ ] **Step 2: Run** — FAIL ("Edited in the game mode editor.").
- [ ] **Step 3: Implement.** Remove `info::locked_note`, `Row::Value::locked` and its panel handling (the arena builder branch brings a lock back with "- edited in arena builder").
- [ ] **Step 4: Run** the three checks — clean.
- [ ] **Step 5: Commit** `Settings editor: flag settings editable again until the arena builder`.

### Task 3: Docs, then branch `arena-builder`

- [ ] **Step 1:** DESIGN.md "Game mode editor" section: modes only; the arena builder (owner's idea: pick settings + map, go in, arena settings + modes + compatibility + flag values in one panel, make the `.arena` holding copies of settings, map and mode) replaces the "Arena settings editor"; settings editor's Flag/Periodic note removed. PROGRESS.md: add the revision. CI `if:` lines: add `refs/heads/arena-builder`.
- [ ] **Step 2: Run** `cargo test --workspace` — PASS. Commit `Docs: game mode editor trimmed; arena builder next`.
- [ ] **Step 3:** `git branch arena-builder` at this commit (the `game-mode-editor` branch stays as it is).
