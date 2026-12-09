# Game Mode Editor Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Engineering → Game mode editor: list built-in and own game modes, make/rename/delete own modes, show which settings files in `conf\` can run a mode (and why not), make compatible copies, and edit a file's `[Flag]`/`[Periodic]` values within the mode's limits; gray those sections out in the settings editor.

**Architecture:** Mode kinds and their requirements live in `crates/modes` (no client deps, so the future arena builder reuses them). The client gets `client/src/mode_editor/` (compatibility check on a `ConfDoc`, mode files on disk, editor state, drawing), built like the Bot editor (pure state + `handle(EditorKey)` + `draw`). Flag values stay only in the `.conf`.

**Tech Stack:** Rust workspace, macroquad UI, existing `ship_editor::{conf_doc, sets, info}`, `zonecrate`, `library`, `freeze_log`.

**Spec:** `docs/superpowers/specs/2026-12-09-game-mode-editor-design.md`

## Global Constraints

- Owner is not a programmer: every message the editor shows is plain language.
- Default to SubSpace/Continuum: a key a file lacks counts as `info::default_value` (0 for `[Flag]`, `FlagReward` 5000, `RewardPoints` 100).
- `sim` is not changed. No physics or flag-rule behaviour changes.
- Saving a `.conf` changes only edited values (`ConfDoc::set`); comments, order and unknown keys stay.
- Updating a crate changes only its `mode =` line; every other byte stays.
- Built-in modes and built-in settings sets are never written.
- Names (modes and settings copies): letters, digits, spaces, `-`, `_`, no spaces at the ends, 1–40 characters.
- Session log (`freeze_log::event`) for: editor opened, mode made/renamed (plus each crate updated)/deleted, compatible copy made (source, name, values changed), flag values saved (file, keys).
- CI runs `cargo fmt --check`, `cargo clippy -D warnings` and all tests on Windows and Linux.

## Review Focus

1. Renaming a mode to the same name with different letter case ("vie turf" → "VIE Turf") must work, not be refused as "already exists". Test in Task 4.
2. A crate whose `mode =` line uses other letter case or spacing (`Mode =  My Turf`), with comments around it, is still updated, and its comments survive. Test in Task 4.
3. A `.conf` with no `[Flag]` section, or a non-number flag value (`FlagMode=abc`), must not panic: missing → defaults, text → a reason. Free play stays compatible. Test in Task 3.
4. A broken own `.mode` file in `library/modes` is listed with its problem and can still be deleted; the editor doesn't crash. Test in Task 4.
5. An empty, illegal or taken name for a new mode or a compatible copy is refused with a reason and nothing is written. Tests in Tasks 4 and 6.

---

### Task 1: New mode kinds and built-in mode files

**Files:**
- Modify: `crates/modes/src/lib.rs`
- Create: `assets/modes/vie-flags.mode`, `assets/modes/warzone.mode`, `assets/modes/vie-turf.mode`
- Modify: `crates/client/src/library.rs` (built-ins, order constant)
- Modify: any client `match` on `ModeKind` the compiler points at (new kinds run no rules, like `None`)

**Interfaces:**
- Produces: `ModeKind::{None, Carry, Warzone, TurfFlags, Turf(TurfRules)}`; `ModeKind::label(&self) -> &'static str`; `modes::set_name(text: &str, name: &str) -> String`; `modes::set_details(text: &str, lines: &[String]) -> String`; `library::BUILTIN_MODES: [&str; 5] = ["none", "vie-flags", "warzone", "vie-turf", "trench-turf"]`.

- [ ] **Step 1: Write failing tests** in `crates/modes/src/lib.rs` tests:

```rust
#[test]
fn new_kinds_parse() {
    assert_eq!(parse("kind = carry\n").unwrap().kind, ModeKind::Carry);
    assert_eq!(parse("kind = Warzone\n").unwrap().kind, ModeKind::Warzone);
    assert_eq!(parse("kind = turf flags\n").unwrap().kind, ModeKind::TurfFlags);
    assert_eq!(
        parse("kind = racing\n"),
        Err("line 1: kind must be none, carry, warzone, turf flags or turf".into())
    );
    assert!(!parse("kind = turf flags\n").unwrap().needs_flags(), "only turf rounds need flag tiles");
    assert_eq!(ModeKind::Carry.label(), "Carry all flags (FlagMode 0)");
    assert_eq!(ModeKind::Warzone.label(), "Own all flags (FlagMode 1)");
    assert_eq!(ModeKind::TurfFlags.label(), "Turf flags (FlagMode 2)");
    assert_eq!(ModeKind::None.label(), "Free play (no rules of its own)");
}

#[test]
fn set_name_and_details_keep_the_rest() {
    let t = "; my comment\nname = Old\nkind = turf\nhold time = 60\n\n[Details]\nOld text.\n";
    let r = set_details(&set_name(t, "VIE turf"), &["Line one.".into(), "Line two.".into()]);
    assert_eq!(r, "; my comment\nname = VIE turf\nkind = turf\nhold time = 60\n\n[Details]\nLine one.\nLine two.\n");
    assert_eq!(set_name("kind = none\n", "X"), "name = X\nkind = none\n");
    assert_eq!(set_details("kind = none\n", &["A.".into()]), "kind = none\n\n[Details]\nA.\n");
}
```

and in `crates/client/src/library.rs` tests:

```rust
#[test]
fn builtin_modes_in_editor_order() {
    let l = Library::builtin();
    let names: Vec<String> = BUILTIN_MODES.iter().map(|k| l.mode(k).unwrap().name).collect();
    assert_eq!(names, ["Free play", "Standard VIE flag game", "Warzone", "VIE turf", "Trench Wars turf"]);
}
```

- [ ] **Step 2: Run** `cargo test -p modes && cargo test -p client builtin_modes` — expect FAIL (unknown variants / missing files).
- [ ] **Step 3: Implement.** Kinds parse case-insensitively (`"turf flags"` with one space). `set_name` replaces the first `name =` line before `[Details]`, else inserts `name = X` as the first line; `set_details` replaces everything after the `[Details]` line, else appends `\n[Details]\n` + lines. Each new `.mode` file has a comment line, `name =`, `kind =` and a `[Details]` text of 3–5 plain lines written for players (owner reviews them), e.g. vie-flags: "Flags: … appear around the map. Fly over one to pick it up. … Winning: when one team carries every flag, every member gets the flag reward." Add the three to `Library::builtin()` under keys `vie-flags`, `warzone`, `vie-turf`.
- [ ] **Step 4: Run** `cargo test -p modes && cargo test -p client` — PASS; `cargo clippy --workspace -- -D warnings` clean.
- [ ] **Step 5: Commit** `git commit -m "Modes: carry, warzone and turf-flags kinds; built-in mode files"`

### Task 2: Mode requirements

**Files:**
- Create: `crates/modes/src/compat.rs` (add `pub mod compat;` to lib.rs)

**Interfaces:**
- Produces:
```rust
pub enum Need { Equals(i64), AtLeast(i64) }
pub struct Requirement { pub section: &'static str, pub key: &'static str, pub need: Need }
impl Requirement {
    pub fn allows(&self, v: i64) -> bool;
    pub fn nearest(&self, v: i64) -> i64;   // Equals(n) -> n; AtLeast(n) -> v.max(n)
    pub fn reason(&self, v: i64) -> String;
}
pub fn requirements(kind: &ModeKind) -> Vec<Requirement>;
```

- [ ] **Step 1: Write failing tests**

```rust
#[test]
fn requirements_per_kind() {
    let keys = |k: &ModeKind| requirements(k).iter().map(|r| (r.key, r.need)).collect::<Vec<_>>();
    assert!(requirements(&ModeKind::None).is_empty());
    assert_eq!(keys(&ModeKind::Carry), [("FlagMode", Need::Equals(0)), ("MaxFlags", Need::AtLeast(1)), ("CarryFlags", Need::AtLeast(1))]);
    assert_eq!(keys(&ModeKind::Warzone), [("FlagMode", Need::Equals(1)), ("MaxFlags", Need::AtLeast(1)), ("CarryFlags", Need::AtLeast(1))]);
    assert_eq!(keys(&ModeKind::TurfFlags), [("FlagMode", Need::Equals(2)), ("CarryFlags", Need::Equals(0)), ("RewardDelay", Need::AtLeast(1))]);
    assert_eq!(keys(&ModeKind::Turf(TurfRules::default())), [("FlagMode", Need::Equals(2)), ("CarryFlags", Need::Equals(0))]);
    assert_eq!(requirements(&ModeKind::TurfFlags)[2].section, "Periodic");
}

#[test]
fn reasons_and_nearest() {
    let r = &requirements(&ModeKind::Carry);
    assert_eq!(r[0].reason(2), "FlagMode is 2, needs 0");
    assert_eq!(r[1].reason(0), "MaxFlags is 0, needs 1 or more");
    assert_eq!((r[0].nearest(2), r[1].nearest(0), r[1].nearest(9)), (0, 1, 9));
    assert!(r[1].allows(16) && !r[1].allows(0));
    let t = &requirements(&ModeKind::TurfFlags);
    assert_eq!(t[2].reason(0), "turf rewards are off (RewardDelay 0)");
}
```

- [ ] **Step 2: Run** `cargo test -p modes compat` — FAIL.
- [ ] **Step 3: Implement** (derive `Clone, Copy, Debug, PartialEq, Eq` on `Need`, `Clone, Debug` on `Requirement`). All keys are in section `"Flag"` except `RewardDelay` (`"Periodic"`). The RewardDelay reason is the special text above; all others use the generic forms.
- [ ] **Step 4: Run** `cargo test -p modes` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Modes: what each flag game needs from a settings file"`

### Task 3: Compatibility of a settings file

**Files:**
- Create: `crates/client/src/mode_editor/mod.rs` (for now only `pub mod compat;`), `crates/client/src/mode_editor/compat.rs`
- Modify: `crates/client/src/main.rs` (`mod mode_editor;`)

**Interfaces:**
- Consumes: Task 2 `requirements`; `ship_editor::info::{value_limits, default_value, key_info}`; `ConfDoc::{get, keys, set}`.
- Produces:
```rust
pub const SECTIONS: [&str; 2] = ["Flag", "Periodic"];
pub fn value(doc: &ConfDoc, section: &str, key: &str) -> Option<i64>;  // file value, else default_value; None = not a number
pub fn problems(kind: &ModeKind, doc: &ConfDoc) -> Vec<String>;       // empty = compatible
pub fn summary(problems: &[String]) -> Option<String>;                 // "first (+N more)"
pub fn make_compatible(kind: &ModeKind, doc: &ConfDoc) -> (ConfDoc, Vec<String>); // changes as "FlagMode 2 -> 0"
pub fn limits(kind: &ModeKind, section: &str, key: &str) -> (i64, i64);
```

- [ ] **Step 1: Write failing tests** (svs/trench via `ship_editor::sets::templates()`):

```rust
#[test]
fn builtin_sets_match_their_modes() {
    let [svs, trench] = templates().map(|(_, t)| ConfDoc::parse(t));
    assert!(problems(&ModeKind::Carry, &svs).is_empty());
    assert!(problems(&ModeKind::TurfFlags, &trench).is_empty());
    assert!(problems(&ModeKind::Turf(TurfRules::default()), &trench).is_empty());
    assert_eq!(summary(&problems(&ModeKind::Carry, &trench)).unwrap(), "FlagMode is 2, needs 0 (+2 more)");
    assert_eq!(problems(&ModeKind::Warzone, &svs), ["FlagMode is 0, needs 1"]);
}

#[test]
fn missing_and_bad_values() {
    let empty = ConfDoc::parse("[Warbird]\nTopSpeed=1000\n");
    assert!(problems(&ModeKind::None, &empty).is_empty(), "free play takes every file");
    assert_eq!(problems(&ModeKind::Carry, &empty), ["MaxFlags is 0, needs 1 or more", "CarryFlags is 0, needs 1 or more"]);
    let bad = ConfDoc::parse("[Flag]\nFlagMode=abc\nFlagReward=70000\n");
    assert!(problems(&ModeKind::None, &bad).is_empty());
    let p = problems(&ModeKind::Carry, &bad);
    assert_eq!(p[0], "FlagMode is \"abc\", not a number");
    assert_eq!(p[1], "FlagReward 70000 is more than the game can read (32767)");
}

#[test]
fn compatible_copy_changes_only_what_fails() {
    let [svs, trench] = templates().map(|(_, t)| ConfDoc::parse(t));
    let (copy, changes) = make_compatible(&ModeKind::Carry, &trench);
    assert!(problems(&ModeKind::Carry, &copy).is_empty());
    assert_eq!(changes, ["FlagMode 2 -> 0", "MaxFlags 0 -> 1", "CarryFlags 0 -> 1"]);
    assert_eq!(copy.get("Flag", "FlagReward"), trench.get("Flag", "FlagReward"));
    assert_eq!(copy.text().lines().count(), trench.text().lines().count());
    let (same, none) = make_compatible(&ModeKind::Carry, &svs);
    assert!(none.is_empty() && same == svs);
    let (fixed, _) = make_compatible(&ModeKind::Carry, &ConfDoc::parse("[Flag]\nFlagMode=abc\n"));
    assert_eq!(fixed.get("Flag", "FlagMode"), Some("0"));
}

#[test]
fn limits_combine_game_and_mode() {
    assert_eq!(limits(&ModeKind::Carry, "Flag", "FlagMode"), (0, 0));
    assert_eq!(limits(&ModeKind::Carry, "Flag", "MaxFlags"), (1, 32767));
    assert_eq!(limits(&ModeKind::TurfFlags, "Flag", "CarryFlags"), (0, 0));
    assert_eq!(limits(&ModeKind::None, "Flag", "FlagMode"), (-32768, 32767));
}
```

(Check `MaxFlags`/`FlagMode`/`FlagReward` are `Kind::Signed` in `info_table.rs`; adjust expected limits in the test only if the table says otherwise.)

- [ ] **Step 2: Run** `cargo test -p client mode_editor::compat` — FAIL.
- [ ] **Step 3: Implement.** `problems`: `ModeKind::None` → empty. Otherwise first every key the file has in `SECTIONS` (file order): not a number → `{key} is "{v}", not a number`; above / below `value_limits` → `{key} {v} is more than the game can read ({hi})` / `… less than the game can read ({lo})`; then each requirement on `value()` (skip a requirement whose key already failed as not-a-number). `make_compatible`: bad values → `default_value` clamped into limits, then each failing requirement → `nearest`; record `"{key} {old} -> {new}"` (old = file text or default) and `doc.set` only those.
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Game mode editor: which settings files can run a mode"`

### Task 4: Mode files on disk, and crates follow renames

**Files:**
- Create: `crates/client/src/mode_editor/files.rs`
- Modify: `crates/client/src/zonecrate.rs` (add `with_mode`)

**Interfaces:**
- Consumes: Task 1 `set_name`, `set_details`, `BUILTIN_MODES`, `Library::builtin()`.
- Produces:
```rust
// zonecrate.rs
pub fn mode_of(text: &str) -> Option<String>;                 // the `mode =` value, trimmed, lower-cased
pub fn with_mode(text: &str, mode: &str) -> Option<String>;   // None if no mode line
// files.rs  (`base` = the program folder; modes in base/library/modes, crates in base/crates)
pub struct ModeEntry { pub key: String, pub name: String, pub text: String,
    pub kind: Option<ModeKind>, pub problem: Option<String>,
    pub own: Option<PathBuf>, pub builtin: bool }
pub fn list(base: &Path) -> Vec<ModeEntry>;
pub fn valid_name(name: &str) -> Result<(), String>;
pub fn create(base: &Path, source_text: &str, name: &str) -> Result<PathBuf, String>;
pub fn rename(base: &Path, key: &str, new_name: &str) -> Result<Vec<String>, String>; // crates updated
pub fn delete(base: &Path, key: &str) -> Result<(), String>;
pub fn crates_using(base: &Path, key: &str) -> Vec<String>;
pub fn save_details(base: &Path, key: &str, lines: &[String]) -> Result<(), String>;
```

- [ ] **Step 1: Write failing tests** (temp-folder helper as in `ship_editor/sets.rs` tests):

```rust
#[test]
fn list_builtins_then_own() {
    let d = scratch("list");
    write(d.join("library/modes/zeta.mode"), "name = Zeta\nkind = none\n");
    write(d.join("library/modes/trench-turf.mode"), "name = My Trench\nkind = turf\n");
    write(d.join("library/modes/broken.mode"), "kind = racing\n");
    let l = list(&d);
    let keys: Vec<&str> = l.iter().map(|m| m.key.as_str()).collect();
    assert_eq!(keys, ["none", "vie-flags", "warzone", "vie-turf", "trench-turf", "broken", "zeta"]);
    assert!(l[0].builtin && l[0].own.is_none());
    assert!(l[4].builtin && l[4].own.is_some() && l[4].name == "My Trench", "own file replaces the built-in in place");
    assert!(l[5].kind.is_none() && l[5].problem.as_deref().unwrap().contains("kind must be"));
    delete(&d, "broken").unwrap();
    assert!(!d.join("library/modes/broken.mode").exists());
}

#[test]
fn create_checks_names() {
    let d = scratch("create");
    assert_eq!(create(&d, "kind = none\n", ""), Err("Type a name for the mode.".into()));
    assert!(create(&d, "kind = none\n", "a/b").is_err());
    assert_eq!(create(&d, "kind = none\n", "Warzone"), Err("A mode called \"Warzone\" already exists.".into()));
    let p = create(&d, "name = Free play\nkind = none\n", "VIE turf").unwrap();
    assert_eq!(p, d.join("library/modes/VIE turf.mode"));
    assert!(std::fs::read_to_string(p).unwrap().starts_with("name = VIE turf\n"));
    assert!(!d.join("library/modes/a").exists());
}

#[test]
fn rename_moves_file_and_updates_crates() {
    let d = scratch("rename");
    create(&d, "kind = none\n", "My Turf").unwrap();
    let crate_text = "; my zone\nname = Z\nmap = trench\nMode =  My Turf\nbots = x\n\n[Lineup]\n; keep\n";
    write(d.join("crates/z.crate"), crate_text);
    write(d.join("crates/other.crate"), "name = O\nmode = none\n");
    assert_eq!(rename(&d, "my turf", "VIE Turf"), Ok(vec!["z".to_owned()]));
    assert!(d.join("library/modes/VIE Turf.mode").exists() && !d.join("library/modes/My Turf.mode").exists());
    assert_eq!(read(d.join("crates/z.crate")), crate_text.replace("Mode =  My Turf", "Mode = vie turf"));
    assert_eq!(read(d.join("crates/other.crate")), "name = O\nmode = none\n");
    assert_eq!(rename(&d, "vie turf", "vie turf"), Ok(vec![]), "a case-only rename is allowed");
    assert!(rename(&d, "vie turf", "Warzone").is_err());
    assert!(rename(&d, "warzone", "Mine").is_err(), "built-ins can't be renamed");
    assert_eq!(crates_using(&d, "vie turf"), ["z"]);
}
```

plus in `zonecrate.rs`: `with_mode` keeps every other line and returns `None` without a `mode =` line; `mode_of(" Mode = My Turf ")` → `Some("my turf")`.

- [ ] **Step 2: Run** `cargo test -p client mode_editor::files zonecrate` — FAIL.
- [ ] **Step 3: Implement.** `list`: start from `Library::builtin().modes` in `BUILTIN_MODES` order; own files are `base/library/modes/*.mode` keyed by lower-cased stem (as `Library::load_from`); a same-key own file replaces the built-in's text and sets `own`; the rest follow sorted by key. `name`: parsed name, else the file stem. `valid_name` = `sets::valid_name` rules with "mode" wording. `create` refuses a key already listed. `rename`: own modes only (`"Built-in modes can't be renamed. Make a new mode from it instead."`); new key taken by another mode → `A mode called "X" already exists.`; `fs::rename` then write `set_name` text; then every `base/crates/*.crate` with `mode_of == key` gets `with_mode(text, new_key)`; return their stems sorted; `freeze_log::event` for the rename and each crate. `delete` and `save_details`: own modes only.
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Game mode editor: mode files; renames update crates"`

### Task 5: Settings editor grays out `[Flag]` and `[Periodic]`

**Files:**
- Modify: `crates/client/src/ship_editor/info.rs`, `mod.rs` (`Row::Value`, `value_row`, `set_value_in`), `panel.rs` (draw, hits)

**Interfaces:**
- Produces: `info::locked_note(section: &str) -> Option<&'static str>`; `Row::Value { …, locked: Option<&'static str> }`.

- [ ] **Step 1: Write failing tests** in `ship_editor` tests:

```rust
#[test]
fn flag_and_periodic_are_edited_elsewhere() {
    assert_eq!(info::locked_note("flag"), Some("- edited in game mode editor"));
    assert_eq!(info::locked_note("Periodic"), Some("- edited in game mode editor"));
    assert_eq!(info::locked_note("Brick"), None);
    // open the SVS set in an editor as existing tests do, then:
    // every Row::Value of the Flag section has locked == Some(..);
    // ed.set_value_in(&mut game, "Flag", "FlagReward", "1500") == Err("Edited in the game mode editor.".into())
    // and the doc is unchanged; search "FlagReward" still lists it, locked.
}
```

(Write the body with the existing test helpers in `ship_editor/mod.rs`; move any existing test that edits a `[Flag]`/`[Periodic]` value to a key of another section.)
- [ ] **Step 2: Run** `cargo test -p client ship_editor` — FAIL.
- [ ] **Step 3: Implement.** `set_value_in` returns the error before touching `doc`. `panel.rs`: locked rows draw in the dimmed colour with the note on a line under the value (as `MISSING_NOTE`), no slider, -/+ or number box, and `hit` returns nothing for them.
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Settings editor: flag game settings are edited in the game mode editor"`

### Task 6: Editor state and keys

**Files:**
- Modify: `crates/client/src/mode_editor/mod.rs`

**Interfaces:**
- Consumes: Tasks 3–4; `sets::{list, templates, create, read, save, valid_name}`; `bot_editor::EditorKey`.
- Produces:
```rust
pub enum Outcome { Stay, Close }
pub struct SetRef { pub name: String, pub file: Option<PathBuf>, pub doc: ConfDoc } // file None = built in
pub struct FlagRow { pub section: String, pub key: String, pub friendly: String, pub value: String,
    pub unit: &'static str, pub missing: bool, pub changed: bool, pub limits: (i64, i64), pub fixed: bool }
pub struct ModeEditor { pub modes: Vec<ModeEntry>, pub sets: Vec<SetRef>, pub mode: usize, pub status: Option<String>, … }
impl ModeEditor {
    pub fn new(base: &Path, conf: &Path) -> Self;
    pub fn compatible(&self) -> Vec<usize>;                 // indexes into sets
    pub fn incompatible(&self) -> Vec<(usize, String)>;     // with summary reason
    pub fn new_mode(&mut self, source: usize, name: &str) -> Result<(), String>;
    pub fn rename(&mut self, name: &str) -> Result<(), String>;
    pub fn delete_question(&self) -> String;                // "Delete mode X?" + crates line
    pub fn delete(&mut self) -> Result<(), String>;
    pub fn set_details(&mut self, lines: Vec<String>) -> Result<(), String>;
    pub fn copy_compatible(&mut self, set: usize, name: &str) -> Result<(), String>;
    pub fn open_flags(&mut self, set: usize) -> Result<(), String>;
    pub fn flag_rows(&self) -> Vec<FlagRow>;
    pub fn set_flag(&mut self, section: &str, key: &str, text: &str) -> Result<(), String>;
    pub fn save_flags(&mut self) -> Result<(), String>;
    pub fn revert_flags(&mut self);
    pub fn flags_dirty(&self) -> bool;
    pub fn handle(&mut self, key: EditorKey) -> Outcome;
    pub fn type_char(&mut self, c: char);
    pub fn backspace(&mut self);
    pub fn help_line(&self) -> String;
}
```

- [ ] **Step 1: Write failing tests** (temp `base` and `conf` folders; `conf` holds a copy of trench named `tw` and of svs named `pub`):

```rust
#[test] fn lists_compatible_and_incompatible() {
    // choose "Standard VIE flag game": compatible names == ["SVS (built in)", "pub"];
    // incompatible == [("Trench Wars (built in)", "FlagMode is 2, needs 0 (+2 more)"), ("tw", same)].
    // Free play: every set compatible.
}
#[test] fn compatible_copy_appears_and_is_chosen() {
    // copy_compatible(tw, "tw vie") -> conf/tw vie/tw vie.conf exists, FlagMode=0;
    // it is now in compatible(); copy_compatible(tw, "pub") is Err("A set with that name already exists.") and writes nothing;
    // copy_compatible(tw, "") is Err.
}
#[test] fn new_rename_delete_mode() {
    // new_mode(index of "VIE turf", "My VIE turf") -> listed, chosen, own;
    // rename("Mine") -> listed as Mine; delete() -> gone, chosen index stays in range;
    // on a built-in: rename/delete are Err and nothing changes.
}
#[test] fn flag_panel_respects_mode_limits() {
    // VIE flag game, open_flags(pub): flag_rows() has every [Flag] and [Periodic] table key
    //   (missing ones missing == true); FlagMode row fixed == true, limits (0,0);
    // set_flag("Flag","MaxFlags","0") stores "1"; set_flag("Flag","FlagMode","2") stores "0";
    // flags_dirty(); save_flags() writes only MaxFlags to pub.conf (other lines unchanged);
    // open_flags on a built-in set is Err("Built-in settings can't be changed. Make a copy to edit.").
}
#[test] fn leaving_with_unsaved_flags_asks() {
    // after set_flag, handle(Back) returns Stay and help_line() mentions Save / Discard / Cancel;
    // choosing Discard then Back closes.
}
```

Write each body against the interface above.
- [ ] **Step 2: Run** `cargo test -p client mode_editor` — FAIL.
- [ ] **Step 3: Implement.** Pages (private enum): main view; choose source for a new mode; type a name (new mode / rename / copy name); description lines; delete Yes/No; flag panel; unsaved Save/Discard/Cancel. Keys as the Bot editor: Tab switches left/right, Up/Down move, Enter acts (on the left "+ New mode"; on the right: name → rename, description → edit, a compatible set → `open_flags`, "Create new compatible copy?" → name prompt), Del deletes an own mode, Ctrl+S (`EditorKey::Save`) saves flags, Esc steps back one page (from the main view: `Close`, after the unsaved question). In the flag panel Left/Right step the value by 1 within `limits`, typed digits replace it, Enter applies. Built-in sets list as `"SVS (built in)"` / `"Trench Wars (built in)"` from `sets::templates()`; their copy button reads "Create a copy to edit?" when already compatible. Errors go to `status`. Each successful action logs (Global Constraints).
- [ ] **Step 4: Run** `cargo test -p client` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Game mode editor: editing state and keys"`

### Task 7: Window, mouse, hangar entry and wiring

**Files:**
- Create: `crates/client/src/mode_editor/draw.rs`
- Modify: `crates/client/src/hangar/panels.rs`, `hangar/mod.rs`, `crates/client/src/main.rs`

**Interfaces:**
- Consumes: Task 6.
- Produces: `ModeEditor::draw(&self, font: &BitmapFont, mouse: (f32, f32))`; `ModeEditor::hit(&self, x: f32, y: f32) -> Option<Hit>`; `ModeEditor::click(&mut self, hit: Hit) -> Outcome`; `PanelResult::OpenModeEditor`; `HangarEvent::OpenModeEditor`.

- [ ] **Step 1: Write failing tests**

```rust
// hangar/panels.rs
#[test]
fn game_mode_editor_sits_under_settings_editor() {
    assert_eq!(&station_entries(0)[..3], ["Ship/arena settings editor", "Game mode editor", "Bot editor"]);
    let mut p = Panel::station(0);
    assert_eq!(p.click_line(1), PanelResult::OpenModeEditor);
    assert_eq!(p.click_line(2), PanelResult::OpenBotEditor);
}
// mode_editor/draw.rs: hit() on the y of the 2nd left row returns that mode; on a copy button returns it.
```

Update the existing Bot editor entry tests to line 2.
- [ ] **Step 2: Run** `cargo test -p client hangar mode_editor` — FAIL.
- [ ] **Step 3: Implement.** Draw like `BotEditor::draw` (same size, frame, colours, divider), title `-= Engineering: Game Mode Editor =-`, left "Game modes" list (own modes after built-ins; broken ones in red with the problem on hover/status), right side as the spec's sketch, the flag panel replacing the two lists while open, a status/help line at the bottom. One layout function feeds both `draw` and `hit` (as Zone Admin's `lines`). `main.rs`: `mode_editor: Option<ModeEditor>` handled like `bot_editor` (keyboard via a `mode_editor_input` like `bot_editor_keys`, mouse via `hit`/`click`); on `Close`, reload `library` and `zones` (make both `mut`) so Local Zones see renamed/new modes; log "game mode editor opened". Developer option `SSR_MODE_EDITOR=1` opens it at start (screenshots).
- [ ] **Step 4: Run** `cargo test --workspace`, `cargo clippy --workspace -- -D warnings`, `cargo fmt --check` — all clean. Take a screenshot with `SSR_MODE_EDITOR=1` if the dev screenshot path works headless; otherwise note it for the owner's test build.
- [ ] **Step 5: Commit** `git commit -m "Game mode editor: window, mouse and Engineering entry"`

### Task 8: Docs and test builds

**Files:**
- Modify: `docs/DESIGN.md` (new section "Game mode editor (owner, 2026-12-09)": summary + spec link; note in "Ship settings editor" that `[Flag]`/`[Periodic]` are grayed), `docs/PROGRESS.md` (session entry, next = Arena settings editor branch), `.github/workflows/ci.yml` (add `|| github.ref == 'refs/heads/game-mode-editor'` to both packaging `if:` lines)

- [ ] **Step 1:** Make the edits.
- [ ] **Step 2: Run** `cargo test --workspace` — PASS.
- [ ] **Step 3: Commit** `git commit -m "Docs and CI for the game mode editor"`
