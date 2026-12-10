# Base Duel, Stage 3: Stats Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Base Duel records every player's play per round and per match (the legacy readout's columns and highlights) and shows it in a "Stats for last round" window opened by a button left of the energy bar, with tabs Last round / This match / Last match.

**Architecture:** `sim::world::Event::Damaged` gains the attacker (`by`). A deterministic recorder `modes::stats` reads the world's events, the mode's outs and the players each tick; `modes::Runner` owns one for Base Duel (`Runner::stats()`). The duel emits `Out::Tag { player }` and `Out::MatchWon { team }` so the recorder knows tags and match ends. The client adds `stats_window.rs` (button + window, like `mode_details.rs`).

**Tech Stack:** Rust (`sim`, `modes`, macroquad client).

**Spec:** `docs/superpowers/specs/2026-12-10-base-duel-design.md` (Stage 3), legacy screenshot `docs/superpowers/specs/img/2026-12-10-legacy-match-readout.png`.

## Global Constraints

- Columns (legacy readout, in this order): `ST K D TK KS KS# KSE R KPM Time DG DT Att AtBy Rep Brst`.
- ST = safe touches = tags; kill streak = 5 kills without dying; KS = best run of kills without dying; KS# = times reaching 5; KSE = enemy streaks of 5+ ended by killing that player; **R = (K − TK) / (D + 1)**, 2 decimals; **KPM = K / minutes in play**, 2 decimals; Time = `m:ss (p%)` of the period; DG/DT in energy points; Att = attaches made, AtBy = times others attached to you; Rep = repels fired; Brst = bursts fired. K counts every kill (team kills included, TK is the part of K that were team kills).
- Team rows: sums, R and KPM from the sums, Time = sum and % of (period × players).
- Highlights, in this order: Highest rated, Most kills, Most deaths, Most team kills, Best kill streak, Most kill streaks, Most streaks ended, Most safe touches, Most damage given, Most damage taken, Most attaches, Most attached to, Most repels fired, Most bursts fired, Highest bounty, Most field time — each `Name (value)`, ties listed `A, B, C +N more` (as legacy, up to 3 names), lines with value 0 left out.
- `*S` = left the fight (went to spectator or off freq 0/1 during the period), `*D` = left the arena; either counts as a loss (shown after the name).
- Players listed: everyone who was on freq 0 or 1 during the period; winner team first, then loser.
- Window: button `Stats for last round` just left of the energy bar (mirror of `Game mode details`); window stays until the button or Esc closes it; tabs `Last round`, `This match`, `Last match`; wheel scrolls; Base Duel only (no button otherwise); before any round ends: `No stats yet: they show when a round ends.`
- `sim` stays deterministic; `cargo fmt`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` after every task. CI's clippy is newer than the workspace's: prefer `as_chunks` over `chunks_exact(N)` with a constant, `is_multiple_of`, `is_none_or`.

## Review Focus

1. A player who joins mid-match (or a bot that comes in): a row from when he joined, Time % below 100 (test in Task 2).
2. A player killed by his own bomb / suicide (killer == player): a death, no kill (test in Task 2).
3. A period of 0 ticks or a player with 0 time: no division by zero (KPM 0.00, Time 0:00 (0%)) (test in Task 2).
4. A match that ends while a "This match" tab is open: the tab shows "No match running." and Last match holds the full match (test in Task 3).
5. Very long names: the window cuts names to 12 characters so columns stay aligned (test in Task 4).

---

### Task 1: Who did the damage, and Base Duel's tag and match outs

**Files:**
- Modify: `crates/sim/src/world.rs` (`Event::Damaged { player, bomb, amount, by: u16 }` — `by` = the explosion's owner; both pushes; test literals), `crates/client/src/ship_editor/targets.rs` (test literals), `crates/modes/src/turf.rs` (`Out::Tag { player: u16 }`, `Out::MatchWon { team: u16 }`), `crates/modes/src/duel.rs` (push `Tag` with every tag point, before `RoundWon`; push `MatchWon` at match end), `crates/client/src/main.rs` and `game.rs` (`Out` matches gain the arms, doing nothing)

- [ ] **Step 1: Failing tests**: `world.rs` `damage_event_carries_amount` also asserts `by: 1` for an explosion owned by 1; `duel.rs` `a_tag_at_full_speed_scores` asserts `out` contains `Out::Tag { player: 0 }`; `five_by_two_ends_the_match` asserts `Out::MatchWon { team: 0 }`.
- [ ] **Step 2: Run** `cargo test --workspace` → FAIL (compile).
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "sim, modes: damage carries its attacker; Base Duel tag and match outs"`

### Task 2: The recorder

**Files:**
- Create: `crates/modes/src/stats.rs`
- Modify: `crates/modes/src/lib.rs` (`pub mod stats;`), `crates/modes/src/runner.rs` (Base Duel runners own a `stats::Recorder`, fed after each `tick`; `pub fn stats(&self) -> Option<&stats::Recorder>`)

**Interfaces:**
- Produces:
  - `pub struct Line { pub id: u16, pub name: String, pub team: u16, pub st: u32, pub k: u32, pub d: u32, pub tk: u32, pub ks: u32, pub ks_count: u32, pub kse: u32, pub dg: u64, pub dt: u64, pub att: u32, pub atby: u32, pub rep: u32, pub brst: u32, pub ticks: u32, pub bounty: u16, pub left_fight: bool, pub left_arena: bool }` with `fn rating(&self) -> String`, `fn kpm(&self) -> String`, `fn time(&self, period: u32) -> String`
  - `pub struct Table { pub lines: Vec<Line>, pub ticks: u32, pub winner: Option<u16> }` with `fn team_total(&self, team: u16) -> Line` (name `Team`), `fn highlights(&self) -> Vec<String>`, `fn sorted(&self) -> Vec<&Line>` (winner team first, then by K descending, then id)
  - `pub struct Recorder { pub last_round: Option<Table>, pub this_match: Option<Table>, pub last_match: Option<Table> }` with `pub fn tick(&mut self, world: &World, outs: &[Out], name: &dyn Fn(u16) -> String)`
- Rules: a new match table on the first `RoundStarted` after none/`MatchWon`; a new round table on every `RoundStarted`; `RoundWon { team }` closes the round (winner, moved to `last_round`); `MatchWon { team }` closes the match (to `last_match`, `this_match` = None). Between rounds the round table doesn't count ticks. Per tick (when a table is open): every player on freq 0/1 not spectating and not left gets a line (created on first sight, `team` = his freq) and `ticks += 1`, `bounty = max`; a line whose player is now spectating/off 0-1 gets `left_fight`, one whose player `left` gets `left_arena`. Events: `Killed { player, killer }` → `d` of player; if killer ≠ player: `k` of killer (+`tk` if same team at that moment), streaks as in Global Constraints; `Damaged { player, amount, by }` → `dt` of player, `dg` of `by` if ≠ player; `Attached { player, carrier }` → `att` of player, `atby` of carrier; `Fired { player, kind: Repel }` → `rep`; `Fired { kind: Burst{..} }` → `brst`; `Out::Tag { player }` → `st`.

- [ ] **Step 1: Failing tests** in `stats.rs` (world as in `duel.rs` tests, recorder fed by hand-made events and outs):

```rust
#[test] fn rating_and_kpm_match_the_legacy_screenshot() // Line{k:84,tk:1,d:8,ticks:145_600 (24:16)} → rating "9.22", kpm "3.46", time(145_600) "24:16 (100%)"; Line{k:88,tk:2,d:13} → "6.14"; Line{k:316,tk:4,d:296} → "1.05"
#[test] fn kills_deaths_streaks() // id 0 kills id 1 five times (streak 5 → ks_count 1, ks 5); id 1 then kills id 0 → 0.d = 1, 1.kse = 1; a team kill counts in k and tk; suicide (killer == player) → d only
#[test] fn damage_attaches_repels_bursts_tags() // Damaged{player:1,by:0,amount:300} → 0.dg 300, 1.dt 300; self damage → dt only; Attached{0,carrier 2} → 0.att, 2.atby; Fired Repel/Burst; Out::Tag{0} → 0.st
#[test] fn rounds_and_matches() // RoundStarted → this_match and a round open; RoundWon{1} → last_round.winner Some(1); second RoundStarted resets round lines; MatchWon{0} → last_match Some, this_match None; next RoundStarted opens a new match
#[test] fn late_joiners_and_leavers() // player joining after 50 of 100 ticks → time "0:00 (50%)"-style %; spectating → left_fight; remove_player → left_arena
#[test] fn zero_time_is_safe() // ticks 0 → kpm "0.00", time(0) "0:00 (0%)"
#[test] fn highlights_list() // ties "A, B, C +1 more"; zero values left out; order as Global Constraints
```

- [ ] **Step 2: Run** `cargo test -p modes stats` → FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "modes: Base Duel stats recorder"`

### Task 3: The window

**Files:**
- Create: `crates/client/src/stats_window.rs` (button, tabs, table text; logic tested, drawing separate)
- Modify: `crates/client/src/main.rs` (`mod stats_window;`, button click/draw beside `details`, Esc closes, wheel scrolls)

**Interfaces:**
- Consumes: `Runner::stats()`, `Table::{sorted, team_total, highlights}`, `Line::{rating, kpm, time}`.
- Produces: `pub struct StatsWindow { pub open: bool, pub tab: usize, pub scroll: usize }`; `pub fn button_rect_for(ui_w: f32) -> Rect` (right edge 8 px left of the energy bar's left end); `pub fn rows(r: &modes::stats::Recorder, tab: usize) -> Vec<String>`; `click`, `draw` as `ModeDetails`.

Row text (fixed columns, `BitmapFont` 8 px):
- header `| Player       | ST |   K |   D | TK | KS |KS# |KSE |    R |  KPM |        Time |     DG |     DT | Att |AtBy | Rep |Brst`
- `Winner: Freq 0` / `Loser: Freq 1` before each team (a tied or open round: `Freq 0` / `Freq 1`), each player row, `Team` row
- `Highlights ====` then the highlight lines; then `Key: *S = left the fight,  *D = left the arena (either is a loss)`
- Tab "This match" with no match running: `No match running.`; no table yet: `No stats yet: they show when a round ends.`

- [ ] **Step 1: Failing tests** in `stats_window.rs`: `button_sits_just_left_of_the_energy_bar` (ui 1024: right edge = 333 − 8); `rows_show_winner_first_and_the_key` (a recorder with a finished round: row 0 is the header, row 1 `Winner: Freq 1`, last row the key); `long_names_are_cut` (name of 30 chars → 12 in the row, columns aligned: every player row the same length); `this_match_tab_after_a_match` (`No match running.`).
- [ ] **Step 2: Run** `cargo test -p client stats_window` → FAIL.
- [ ] **Step 3: Implement**, then the main.rs wiring: draw the button only when `game.mode.stats()` is `Some`; tabs clickable; Esc closes; the wheel scrolls rows.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS; check by eye with `SSR_MODE_BUILDER=bd/bdeg SSR_STARTBD=1` and a few seconds of play (`SSR_STATS_OPEN=1` opens the window for the screenshot).
- [ ] **Step 5: Commit** `git commit -am "client: Stats for last round window (Base Duel)"`

### Task 4: Docs

- [ ] **Step 1:** `docs/DESIGN.md` (stats columns, formulas, window), `docs/PROGRESS.md` (Stage 3 done; next: whole-branch review, test build).
- [ ] **Step 2:** `cargo test --workspace` → PASS.
- [ ] **Step 3: Commit** `git commit -am "docs: Base Duel stats"`
