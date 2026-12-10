# Base Duel, Stage 2: Game Mode Builder and Base Duel Rules Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Engineering → Game mode builder scans a map's `_0`/`_1` regions into a Base Duel mode saved for that map; the Base Duel rules (`.startbd`, rounds, tags, wipes, first to 5 by 2) run wherever that mode is played; the arena builder pairs the mode only with its own map.

**Architecture:** The `modes` crate gets a `BaseDuel` mode kind (file format, map fingerprint), a pure scanner over `sim::map::TileMap` regions, and a deterministic rules engine `baseduel::Duel` driven by `World` each tick, wrapped with the existing turf runner in a new `modes::Runner`. The client gets a chat hook for `.startbd`, the round announcements and score line, a map filter and pack check in the arena builder, and a new hangar station `mode_builder` (window + empty-space game, then the scanned map).

**Tech Stack:** Rust, `modes` (depends only on `sim`), macroquad client.

**Spec:** `docs/superpowers/specs/2026-12-10-base-duel-design.md` (Stage 2; Stage 1 is built: `sim::elvl`, `sim::region`, `TileMap::regions()`, `Event::RegionEntered/RegionLeft`).

## Global Constraints

- Scan rule (owner): only region names ending `_0` (freq 0) or `_1` (freq 1); the number just before is the base number; the text before the number is the prefix; `SKIP_...`, `STYLE_BDEG` and every other name ignored.
- Rules (owner): `.startbd` → 10-second countdown → random base → freq 0 to `_0`, freq 1 to `_1`; round won by a tag (touching the other team's tile in the current base) or a wipe; winner shown ~3 s, then a 5-second countdown, then the next random base, warped from wherever they are; match = first to **5**, ahead by **2**; match end → everyone on freq 0/1 back to a start position; score 0-0 at the next `.startbd`.
- Claude's calls in the spec are binding here: any player may type `.startbd`; one team alone may start; a team with no players never wipes; next base ≠ last base; tags checked every tick; bots on freq 0/1 count; wipe = every player of the team dead or in a safe tile that is in no `_0`/`_1` region; leaving the arena ends the match without a result.
- Arena builder: a Base Duel mode has no compatibility requirements and offers only the map it was scanned from (file name, size and CRC-32 must match).
- Every list scrolls with the mouse wheel (CLAUDE.md); plain-language messages.
- Session log (`freeze_log::event`) for: scan results (count, warnings), each `.startbd`, base picked, tag (who, base), wipe, round point and score, match end, mode saved.
- After every task: `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.

## Review Focus

1. A map whose `_0`/`_1` pad is a multi-tile region, or whose two pads lie in walls: warp-in lands on the region tile nearest its middle; a pad inside a wall is still used (the map maker's choice) but the builder lists a warning (test in Task 2).
2. A player who changes freq or ship, or leaves, mid-round: he stops counting for the team he left; a team emptied that way doesn't "wipe" (empty teams never wipe) (test in Task 3).
3. `.startbd` typed with different case or spaces (" .StartBD ") starts it; `.startbdx` doesn't (test in Task 3).
4. A tag and a wipe on the same tick: the tag wins (one point only, to the tagging team) (test in Task 3).
5. A mode file whose `base` lines are malformed or name tiles off the map: the mode reads as broken with the line number, as other modes do (test in Task 1).

---

### Task 1: The Base Duel mode kind and file

**Files:**
- Create: `crates/modes/src/baseduel.rs` (types, file text, CRC-32, map match)
- Modify: `crates/modes/src/lib.rs` (`pub mod baseduel;`, `ModeKind::BaseDuel`, `label`, `parse` keys), `crates/modes/src/compat.rs` (`requirements` → `Vec::new()` for `BaseDuel`)

**Interfaces:**
- Produces:
  - `pub struct Base { pub number: u32, pub prefix: String, pub warp: [(i64, i64); 2] }` (`warp[f]` = freq f's warp-in tile) — `#[derive(Clone, Debug, PartialEq, Eq)]`
  - `pub struct BaseDuelRules { pub map: String, pub map_size: u64, pub map_check: u32, pub bases: Vec<Base> }` — same derives
  - `ModeKind::BaseDuel(BaseDuelRules)`; `label()` = `"Base Duel (built from a map)"`
  - `pub fn crc32(bytes: &[u8]) -> u32` (IEEE, reflected, poly 0xEDB88320)
  - `impl BaseDuelRules { pub fn fits_map(&self, file: &str, bytes: &[u8]) -> bool }` (file name equal ignoring ASCII case, length, CRC)
  - `impl Base { pub fn region_name(&self, freq: u16) -> String }` (`format!("{prefix}{number}_{freq}")`)
  - `pub fn mode_text(name: &str, rules: &BaseDuelRules) -> String`
  - `parse` keys: `kind = base duel`, `map = NAME`, `map size = N`, `map check = HEX8`, `base N = PREFIX x0 y0 x1 y1`

`mode_text` output (exact):

```
; A Base Duel mode built by the Game mode builder for one map.
name = <name>
kind = base duel
map = <map>
map size = <size>
map check = <8 lowercase hex digits>
base 1 = EG 128 42 107 83
...

[Details]
Teams: freq 0 and freq 1. Type .startbd to start a match.
Rounds: after a 10-second countdown both teams are warped into a base picked at random: freq 0 to its tile, freq 1 to its tile.
Winning a round: touch the other team's warp-in tile, or wipe them out (every player of a team dead or back in the middle). Each round won is a point.
Between rounds: the result shows, then a 5-second countdown, then everyone is warped into the next base.
Match: first team to 5 points, ahead by 2. Then everyone goes back to the middle for the next .startbd.
```

- [ ] **Step 1: Failing tests** (in `baseduel.rs`):

```rust
#[test] fn crc32_check_value() { assert_eq!(crc32(b"123456789"), 0xCBF4_3926); }

#[test]
fn mode_text_round_trips() {
    let r = BaseDuelRules { map: "bdeg.lvl".into(), map_size: 569_164, map_check: 0x0123_abcd,
        bases: vec![Base { number: 1, prefix: "EG".into(), warp: [(128, 42), (107, 83)] },
                    Base { number: 35, prefix: "2NR".into(), warp: [(5, 6), (7, 8)] }] };
    let m = crate::parse(&mode_text("Base Duel - bdeg", &r)).unwrap();
    assert_eq!(m.name, "Base Duel - bdeg");
    assert_eq!(m.kind, crate::ModeKind::BaseDuel(r));
    assert!(m.details[0].starts_with("Teams: freq 0 and freq 1."));
    assert!(crate::compat::requirements(&m.kind).is_empty());
}

#[test]
fn bad_base_lines_name_the_line() {
    let head = "kind = base duel\nmap = a.lvl\nmap size = 1\nmap check = 00000000\n";
    assert_eq!(crate::parse(&format!("{head}base 1 = EG 1 2 3\n")).unwrap_err(),
               "line 5: expected base N = PREFIX x0 y0 x1 y1");
    assert_eq!(crate::parse(&format!("{head}base 1 = EG 1 2 3 1024\n")).unwrap_err(),
               "line 5: tiles go from 0 to 1023");
    assert!(crate::parse("kind = base duel\n").unwrap_err().contains("map"));
}

#[test]
fn fits_only_its_own_map() {
    let bytes = b"abc".to_vec();
    let r = BaseDuelRules { map: "bdeg.lvl".into(), map_size: 3, map_check: crc32(&bytes), bases: vec![] };
    assert!(r.fits_map("BDEG.lvl", &bytes));
    assert!(!r.fits_map("other.lvl", &bytes));
    assert!(!r.fits_map("bdeg.lvl", b"abd"));
    assert_eq!(Base { number: 7, prefix: "EG".into(), warp: [(0, 0); 2] }.region_name(1), "EG7_1");
}
```

- [ ] **Step 2: Run** `cargo test -p modes baseduel` → FAIL (module missing).
- [ ] **Step 3: Implement.** A `base duel` file missing `map`, `map size` or `map check` is an error `missing "map = ..."` (etc.). `ModeKind::label`, `compat::requirements` and every exhaustive `match` on `ModeKind` in the workspace (`cargo build` lists them) gain the arm; the client's Game mode editor shows the label like any kind.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "modes: Base Duel mode kind and file"`

### Task 2: The scan

**Files:**
- Create: `crates/modes/src/bdscan.rs`
- Modify: `crates/modes/src/lib.rs` (`pub mod bdscan;`), `crates/modes/Cargo.toml` (none expected: `sim` is already a dependency)

**Interfaces:**
- Consumes: `sim::map::TileMap::regions()`, `sim::elvl::Region { name, spans }`, `Base` (Task 1).
- Produces: `pub struct Scan { pub bases: Vec<Base>, pub warnings: Vec<String> }`; `pub fn scan(map: &TileMap) -> Scan`; `pub fn warp_tile(r: &Region) -> Option<(i64, i64)>`.

Rules (spec "The scan"): name must end `_0`/`_1` and have ≥1 ASCII digit right before; base number = those digits, prefix = the rest (case kept). Pair by (prefix, number). Warnings, exact text:
- `"<name>: no tiles, left out"`
- `"<name>: no number before _0/_1, ignored"`
- `"base <n> (<prefix>): no _<f> region, left out"`
- `"base <n>: two regions with this number (<p1>, <p2>), both left out"`
- `"base <n> freq <f>: warp-in tile (<x>, <y>) is inside a wall"` (base kept)
`warp_tile`: the region tile nearest the region's middle (middle = mean of all tile centres, integer division); ties: smaller y, then smaller x. Bases sorted by number.

- [ ] **Step 1: Failing tests**:

```rust
const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");

#[test]
fn bdeg_has_48_bases() {
    let s = scan(&TileMap::from_lvl(BDEG).unwrap());
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    assert_eq!(s.bases.len(), 48);
    assert_eq!(s.bases.iter().map(|b| b.number).collect::<Vec<_>>(), (1..=48).collect::<Vec<_>>());
    assert_eq!(s.bases[0], Base { number: 1, prefix: "EG".into(), warp: [(128, 42), (107, 83)] });
    assert_eq!(s.bases[47].warp, [(231, 959), (298, 959)]);
}

#[test]
fn other_prefixes_and_problems() {
    // regions: 2NR35_0 (rect 10,10), 2NR35_1 (rect 20,10), EG7_0 + XY7_0 + XY7_1 + EG7_1,
    // LONE3_0 only, EMPTY4_0/EMPTY4_1 with no tiles, NONUM_1, SKIP_EG1, multi-tile M9_0 (rect 40..44 x 40..42) + M9_1
    // and a wall at M9_1's only tile (map.set(60, 60, 1)).
    let s = scan(&map_with(...));
    assert_eq!(numbers(&s), vec![9, 35]);
    assert_eq!(s.bases[1].prefix, "2NR");
    assert_eq!(s.bases[0].warp[0], (42, 41));
    assert!(s.warnings.contains(&"base 7: two regions with this number (EG, XY), both left out".into()));
    assert!(s.warnings.contains(&"base 3 (LONE): no _1 region, left out".into()));
    assert!(s.warnings.contains(&"EMPTY4_0: no tiles, left out".into()));
    assert!(s.warnings.contains(&"NONUM_1: no number before _0/_1, ignored".into()));
    assert!(s.warnings.contains(&"base 9 freq 1: warp-in tile (60, 60) is inside a wall".into()));
    assert!(!s.warnings.iter().any(|w| w.contains("SKIP")));
}
```

(`map_with(regions: Vec<Region>) -> TileMap` is a test helper setting `map.elvl`.)

- [ ] **Step 2: Run** `cargo test -p modes bdscan` → FAIL.
- [ ] **Step 3: Implement** as above.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "modes: scan a map for Base Duel warp-in/tag points"`

### Task 3: The Base Duel rules and `modes::Runner`

**Files:**
- Create: `crates/modes/src/duel.rs` (rules engine), `crates/modes/src/runner.rs` (wrapper)
- Modify: `crates/modes/src/lib.rs` (`pub use runner::Runner;` replaces `pub use turf::Runner`; keep `pub use turf::{Out, TurfRules}`), `crates/modes/src/turf.rs` (`Out` gains `Announce(String)`), client call sites that name `modes::Runner` keep compiling unchanged.

**Interfaces:**
- Consumes: `BaseDuelRules`, `Base::region_name`, `World`, `TileMap::regions()`, `Elvl::region_named`, `Region::contains`, `World::warp_to_tile`, `World::send_to_start`, `sim::rng::VieRng`.
- Produces:
  - `modes::Runner` with the old turf `Runner`'s public methods (`new(&Mode)`, `tick(&mut self, &mut World, &dyn Fn(u16) -> String) -> Vec<Out>`, `playing`, `holder`, `status`, `screen_objects`) delegating to turf, plus:
    - `pub fn command(&mut self, world: &mut World, player: u16, text: &str, name: &dyn Fn(u16) -> String) -> Option<Vec<Out>>` (`None` = not a mode command; `.startbd` trimmed, ASCII case-insensitive)
    - `pub fn score_line(&self) -> Option<String>` (`"Base <n>   <s0> - <s1>"` during a match; `None` otherwise)
  - `Out::Announce(String)` (a big line in the middle of the screen for 3 s)
  - `Out::RoundWon { team }` sent on every round point; `Out::RoundStarted` on every warp-in (stage 3 counts rounds by them)

Rules engine `duel::Duel` (state machine, ticks at 100 Hz, all integer):
- `Idle` → `.startbd`: if no player on freq 0 or 1 (in arena, not spectating): `Message "Nobody is on freq 0 or freq 1."`; if a match runs: `Message "A match is already running."`; else score = (0, 0), `Message "<name> started a Base Duel match: first to 5, ahead by 2."`, go `Countdown { ticks: 1000, then: Warp }`, `Out::Countdown(10)`.
- `Countdown`: each whole second `Out::Countdown(n)` for n = 10..1 (5..1 between rounds); at 0: pick a base, warp, `RoundStarted`, `Message "Round <k>: base <n>."` with `SOUND_GOAL`, go `Playing`.
- Pick: `VieRng::new(world.tick as i32 ^ 0x0BA5_ED0E)` stand-in for the server's random (as `World::kill`'s prize roll); index over bases, skipping the last base when there are ≥2.
- Warp: every player on freq 0/1 that is in the arena, not spectating and not dead: `warp_to_tile(id, x, y, true)` to `warp[freq]` (ship reset, as `*warpto` + `*shipreset`).
- `Playing`, every tick, tag first: a ship of freq f (alive, in game) touches the other team's tile when any tile under its box (centre ± (radius + 1) px, as flag touches) is in region `base.region_name(1 - f)` → round to f, `Message "<name> tagged <other> base! Freq <f> wins the round. <s0> - <s1>"`. Else wipe: a team with ≥1 player whose players are all dead or in a safe tile (`TILE_SAFE`) that is in no region named `*_0`/`*_1` → round to the other team, `Message "Freq <loser> was wiped out. Freq <winner> wins the round. <s0> - <s1>"`. Both: `RoundWon { team }`, `Announce("Freq <w> wins the round!")`.
- After a round: match over when a team has ≥5 and leads by ≥2 → `Message "Freq <w> wins the match <s0> - <s1>!"` with `SOUND_VICTORY_BELL`, `Announce("Freq <w> wins the match!")`, every player on freq 0/1 `send_to_start(id, true)`, `Idle`. Else `Between { ticks: 300 }` then `Countdown { ticks: 500 }`.
- Region indices are looked up by name when a base is picked (`region_named`) and kept for the round.
- `status()` while Base Duel: `"Base Duel: <score_line>"` or `"Base Duel: type .startbd to start a match."`.
- Logs: the client logs every `Out::Message` already; no extra log calls in `modes`.

- [ ] **Step 1: Failing tests** in `duel.rs` (world: `TileMap::empty()` with regions `EG1_0` rect (100,100), `EG1_1` rect (140,100), `EG2_0` rect (300,300), `EG2_1` rect (340,300); safe tiles `map.set(x, y, 171)` for x in 500..=520, y in 500..=520, and `[Spawn]` all teams at (510, 510) radius 3 via `world.arena.spawns`; players: id 0 freq 0, id 1 freq 1; helper `run(w, r, ticks) -> Vec<Out>`):

```rust
#[test] fn startbd_counts_down_then_warps_both_teams()   // command(".startbd") → Some([Message.., Countdown(10)]); after 1000 ticks both ships on their tiles of one base (EG1 or EG2) with full energy; RoundStarted in outs; score_line Some("Base 1   0 - 0") or base 2.
#[test] fn startbd_spelling() // " .StartBD " starts; ".startbdx" → None; "hello" → None.
#[test] fn startbd_twice_and_with_nobody() // second .startbd → Message "A match is already running."; a world with only spectators → "Nobody is on freq 0 or freq 1."
#[test] fn a_tag_at_full_speed_scores() // after warp-in: put freq 0's ship 3 tiles before freq 1's pad moving 6000 units/tick toward it; within 10 ticks RoundWon { team: 0 }, score 1-0.
#[test] fn a_wipe_scores_and_empty_teams_never_wipe() // kill player 1 → next tick RoundWon { team: 0 }; a match with only freq 0 players → no RoundWon after 2000 ticks without a tag.
#[test] fn standing_on_a_pad_is_not_home() // player 1 alive on EG2_1's safe pad while base 1 is played: no wipe.
#[test] fn tag_beats_wipe_on_the_same_tick() // set up both on one tick: exactly one RoundWon, to the tagger.
#[test] fn rounds_continue_from_where_players_are_and_change_base() // after a round: 300 ticks of Between (no warp), then Countdown 5..1, then warp into the other base.
#[test] fn five_by_two_ends_the_match() // score 4-4 then win → 5-4 goes on; 6-4 ends: Message "Freq 0 wins the match 6 - 4!", both players at start positions, score_line None; next .startbd starts at 0 - 0.
#[test] fn leaving_a_team_stops_counting() // player 1 change_frequency to 2 mid-round: freq 1 now empty → never wipes; he can't tag.
```

- [ ] **Step 2: Run** `cargo test -p modes duel` → FAIL.
- [ ] **Step 3: Implement** `duel.rs` and `runner.rs` as specified. The tag box test uses the ship settings' `radius_pixels()` from `world.ships[kind]`.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS (the turf tests unchanged).
- [ ] **Step 5: Commit** `git commit -am "modes: Base Duel rules (.startbd, tags, wipes, 5 by 2)"`

### Task 4: Base Duel in the game screen

**Files:**
- Modify: `crates/client/src/game.rs` (`Game::mode_command`), `crates/client/src/main.rs` (chat hook before `bots_hear`, `Out::Announce` drawing, score line at the top right under the flag timer spot), `crates/client/src/arena_builder/mod.rs` (`start_from_bytes` refuses a pack whose map doesn't fit its Base Duel mode), `crates/client/src/arena_builder/picker.rs` (`maps()` filter)

**Interfaces:**
- Consumes: `Runner::command`, `Runner::score_line`, `Out::Announce`, `BaseDuelRules::fits_map`.
- Produces: `Game::mode_command(&mut self, text: &str) -> bool` (true = the mode took it; its outs go to `mode_out`).

Behaviour:
- A public chat line goes to `game.mode_command` first; if taken it is still shown in chat (as Continuum shows a typed bot command) and not passed to bots.
- `Out::Announce(t)`: the big middle text (size 48, yellow as the countdown) for 3 s; a newer one replaces it.
- Score line: drawn top right, below the flag timer's place, while `score_line()` is `Some`.
- Picker: with a Base Duel mode chosen, `maps()` lists only maps whose `fits_map(file, bytes)`; if none in any folder, status `"This mode was built for <map>; put that map in a maps folder."`.
- Pack: `start_from_bytes` with a Base Duel mode whose `fits_map(&p.map_name, &p.map)` is false → `Err("This .arena's map doesn't match its Base Duel mode (built for <map>).")`.

- [ ] **Step 1: Failing tests**: in `game.rs` — `mode_command_starts_a_base_duel` (a `Game` built with `Game::arena(&start, ..)` where `start` holds `bdeg.lvl` and a mode from `mode_text` + `scan`; `mode_command(".startbd")` → true and `mode_out` has `Countdown(10)`; `mode_command("hi")` → false); in `picker.rs` — `base_duel_mode_offers_only_its_map` (temp program dir with `library/modes/bd.mode` for `bdeg.lvl`, `maps/bd/bdeg.lvl` and `maps/bd/other.lvl`: choosing the mode then folder `bd` lists only `bdeg`; any settings file is compatible); in `arena_builder/mod.rs` — `pack_with_a_wrong_map_for_its_base_duel_mode_is_refused`.
- [ ] **Step 2: Run** `cargo test -p client` → FAIL.
- [ ] **Step 3: Implement** the above.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "client: Base Duel in play (.startbd, announcements, score) and in the arena builder"`

### Task 5: The Game mode builder station

**Files:**
- Create: `crates/client/src/mode_builder/mod.rs` (state and logic, tested), `crates/client/src/mode_builder/draw.rs` (window drawing and input)
- Modify: `crates/client/src/hangar/panels.rs` (Engineering list: `"Game mode builder"` **replaces** `"Game mode editor"` on line 2 (owner, 2026-12-10); `opens_mode_editor` becomes `opens_mode_builder`; Bot editor stays line 3; tests), `crates/client/src/hangar/mod.rs` (`HangarEvent::OpenModeEditor` becomes `OpenModeBuilder`; the Game mode editor stays in the code, reachable only by `SSR_MODE_EDITOR=1`), `crates/client/src/join.rs` (`Join::mode_builder(ship)`, `is_mode_builder()`), `crates/client/src/main.rs` (state `mode_builder: Option<mode_builder::ModeBuilder>`; Joining builds `Game::with(TileMap::empty(), ship, None)`; window input/draw; `SSR_MODE_BUILDER=1` opens it, `=<folder>/<map>` also scans), `crates/client/src/main.rs` `mod mode_builder;`

**Interfaces:**
- Consumes: `arena_builder::maps::folders(base)`, `bdscan::scan`, `baseduel::{mode_text, crc32, BaseDuelRules}`, `mode_editor::files::{create, valid_name}`, `Game::arena`-like construction (use `arena_builder::Start` with the built-in SVS settings text and the scanned mode text, then `Game::arena(&start, ship)`).
- Produces:
  - `pub struct ModeBuilder { pub kinds: Vec<&'static str>, pub kind: usize, pub folders: Vec<MapFolder>, pub folder: usize, pub map: Option<usize>, pub scan: ScanState, pub status: Option<String>, pub scroll: [usize; 3], pub naming: Option<String> }`
  - `pub enum ScanState { NotYet, Running { started: f64, result: Scan }, Done(Scan) }`
  - `impl ModeBuilder { pub fn new(base: &Path) -> Self; pub fn choose_map(&mut self, folder: usize, map: usize); pub fn start_scan(&mut self, now: f64); pub fn update(&mut self, now: f64) -> Option<arena_builder::Start>; pub fn mode_text(&self, name: &str) -> Option<String>; pub fn save(&mut self, base: &Path, name: &str) -> Result<PathBuf, String>; pub fn default_name(&self) -> String }`
  - `update` returns the `Start` (map bytes, built-in SVS settings, the scanned mode named `default_name()`) once, when a running scan has shown its bar for ≥ 0.5 s; `main.rs` then replaces `game` with `Game::arena(&start, ship)` (the map, Base Duel running) and keeps the window open as a left panel.

Window (left panel, wheel scrolls each list; exact strings):
- Title `Game mode builder`; `Game mode:` list (`Base Duel`); `Map:` folders then maps (`Built-in`, then `maps\` subfolders, as the arena builder).
- `[ Scan map ]` (lit when a map is chosen); while running: `Scanning map region tiles for base duel warp-in/tag points` and a bar filling over 0.5 s.
- After: `<n> bases found:` then the base numbers, then warnings in yellow; with 0 bases: `No base duel warp-in/tag points found on this map.` (Save disabled).
- `[ Save mode ]` asks `Name of the new mode:` (default `default_name()` = `"Base Duel - <map name>"`), Enter saves via `files::create` (its naming rules and messages), status `Saved <name>.`; `[ Exit ]` back to the hangar; leaving with a scan not saved asks `Leave without saving this mode?` Yes/No.
- Log: `mode builder scan <map>: <n> bases, <w> warnings` and each warning; `mode builder saved <name>`.

- [ ] **Step 1: Failing tests** in `mode_builder/mod.rs` (temp program dir with `maps/bd/bdeg.lvl`): `scan_then_fly_then_save` (choose folder `bd` map `bdeg`; `start_scan(0.0)`; `update(0.2)` → None; `update(0.6)` → `Some(start)` with `start.map_name == "bdeg.lvl"` and `modes::parse(&start.mode_text)` a `BaseDuel` with 48 bases; second `update` → None; `save(base, "BD test")` writes `library/modes/BD test.mode` that parses to the same rules; saving again → Err "already exists"); `no_bases_cannot_be_saved` (built-in `svs` map → `Done` with 0 bases; `save` → Err `"No base duel warp-in/tag points found on this map."`); in `hangar/panels.rs` — entries order test updated (`station_entries(0)[2] == "Game mode builder"`, `[3] == "Bot editor"`, no `"Game mode editor"` entry).
- [ ] **Step 2: Run** `cargo test -p client` → FAIL.
- [ ] **Step 3: Implement** logic, then drawing/input and the main.rs wiring.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS. Check by eye: `mkdir -p target/debug/maps/bd && cp testdata/bdeg/bdeg.lvl target/debug/maps/bd/`; `SSR_MODE_BUILDER=bd/bdeg SSR_SCREENSHOT=/tmp/mb.png,300 xvfb-run -a target/debug/subspace-reborn` → the window lists 48 bases beside the map; then `SSR_MODE_BUILDER=bd/bdeg SSR_CHAT=".startbd" SSR_SCREENSHOT=/tmp/mb2.png,1300` → the ship sits on a base pad, score line `Base N   0 - 0` top right.
- [ ] **Step 5: Commit** `git commit -am "client: Game mode builder station (scan a map into a Base Duel mode)"`

### Task 6: Docs

**Files:**
- Modify: `docs/DESIGN.md` (section "Base Duel and the Game mode builder" with the builder, scan rule, mode file, arena builder rules, round/match rules, `SSR_MODE_BUILDER`; Engineering: Game mode builder replaces Game mode editor, owner 2026-12-10), `docs/PROGRESS.md` (Stage 2 entry; next: Stage 3 stats)

- [ ] **Step 1:** Write both (plain language).
- [ ] **Step 2:** `cargo test --workspace` → PASS.
- [ ] **Step 3: Commit** `git commit -am "docs: Base Duel and the Game mode builder"`
