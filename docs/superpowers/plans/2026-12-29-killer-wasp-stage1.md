# Killer Wasp, step 1 (playable alone) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** In the Game mode builder the owner picks Killer Wasp, flies the test map, types `.startkw`, and can win a round in all three ways, with neon team colours and placeholder pictures.

**Architecture:** `sim` gets one opt-in module, `duty`: hold a ship, change it in place, protect it, report its fire key, dash, strike areas and a front shield. `modes::wasp` holds the rules as small units (scan, track, cargo, stations, freighter, match) run by `modes::Runner`. The client draws from one read-only `View`.

**Tech Stack:** Rust; `sim` without dependencies, `modes` on `sim` only; macroquad client.

**Spec:** `docs/superpowers/specs/2026-12-29-killer-wasp-design.md`. Example to follow: Base Duel (`modes::{baseduel, bdscan, duel}`, `client::mode_builder`).

**Not in this step:** bots that know the mode, LAN and internet (`net::msg`), arena packs, stats window, records, 4 against 4 seats, the draw between two workers docking at once from two computers. Rules must not assume one player.

## Global Constraints

- Flight physics never change. A world whose `duties` are empty behaves exactly as before.
- `sim` and `modes`: whole numbers, 100 ticks a second, the same result every time. No floats, clock or hash order.
- 1 tile = 16,000 position units. Freq 0 is Orange, freq 1 is Blue. Queen = `Nightwasp`, worker = `Spider`, laser = `Lancaster`, mace = `Javelin`, sword = `Warbird`; the last three all wear the armoured Lancaster picture.
- Times in ticks: respawn 320, protection at most 500, refit 250, blocking 460 (330 with a speed pusher), cooling 100, dock refuses a released ship 100, throw 100, countdown 1000, result 300, next round 500.
- Attacks: dash 6 tiles in 25 ticks, ready again after 30; laser every 400 (280 with speed); mace 2.5 tiles round, every 60 (50); sword 60 degrees each side, 3 tiles past the nose, every 40 (30).
- Shield: 4 hits, 120 degrees in front, down while its owner attacks. One hit kills without it.
- Match: 3 queen lives, all cargo bays, or the finish line; first to 3 rounds. Same tick: military, cargo, freighter.
- Region names: capital letters, spaces, `_` and leading zeros make no difference. Wording as in the spec's table.
- Off in this mode: greens, flags, warping, attaching, bombs, mines, every item.
- Every new list scrolls; everything clickable lights up; the scan shows the progress bar. Countdowns under the energy bar, leading zeros.
- Session log (`freeze_log::event`) for scan, start, claim, refit, pickup, delivery, throw, dock, release, block, saved, burnt, strike kill, shield hit, round and match.
- After every task: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, tests of the crates touched. The commit names the task.

## Review Focus

1. A painted track that isn't perfect (two tiles wide, corners, a gap, a side branch, not touching a finish line): a clean way or a plain warning, never a hang or crash (Task 1).
2. A player who changes ship, team or leaves while docked, in a station or carrying: dock and station become free, the pod drops, nobody stays held (Tasks 4 to 6).
3. Ctrl held down instead of pressed: docking with Ctrl held must not let go at once; holding a weapon key repeats at the weapon's rate (Tasks 2 and 6).
4. The queen dies, or a round is won, while a ship is being held, blocked or refitted: the next round starts clean (Task 7).
5. A death or throw that puts a pod in a wall or off the map: it lies on the last free tile (Task 4).

## Files

| File | For |
|---|---|
| Create `crates/sim/src/duty.rs` | Hold, refit, protection, fire key, dash, strikes, shield |
| Create `crates/modes/src/wasp/{mod,scan,track,rules,cargo,station,freighter,game}.rs` | One unit each; `mod.rs` holds `View` |
| Modify `crates/sim/src/{lib,world}.rs` | `World::duties`, calls into `duty` |
| Modify `crates/modes/src/{lib,runner,compat}.rs` | `ModeKind::KillerWasp`, running it |
| Modify `crates/zones/src/game.rs` | Rules switched on, attach off, log |
| Create `scripts/make_wasp_map.py`, `testdata/wasp/killer-wasp.lvl`, `assets/ships/killer-wasp.conf` | First map and settings |
| Modify `crates/client/src/mode_builder/{mod,draw}.rs` | Second game mode in the list, its scan |
| Create `crates/client/src/wasp/{mod,art,hud}.rs`; modify `main.rs`, `radar.rs`, `combat.rs` | Pictures, top bar, radar |

---

### Task 1: Read the map: regions and the freighter's track

**Files:** Create `crates/modes/src/wasp/{mod,scan,track}.rs`; modify `crates/modes/src/lib.rs` (`pub mod wasp;`). Tests in the same files.

**Interfaces:**
- Consumes: `sim::elvl::Region { name, spans }`, `Region::contains`, `sim::map::TileMap::regions()`
- Produces:
  - `scan::Upgrade { Laser, Mace, Sword, Speed, Shield }` (`Copy, Eq`)
  - `scan::Station { number: u32, sides: [(Upgrade, Vec<(i64, i64)>); 2] }`
  - `scan::Layout { track: Track, finish: [Vec<(i64, i64)>; 2], bays: [Vec<Vec<(i64, i64)>>; 2], bases: [Vec<(i64, i64)>; 2], fields: Vec<Vec<(i64, i64)>>, stations: Vec<Station> }`, bays by number, tiles by row then column
  - `scan::Scan { layout: Option<Layout>, problems: Vec<String>, warnings: Vec<String> }`; `problems` non-empty means `layout` is `None`
  - `scan::scan(map: &TileMap) -> Scan`; `scan::key(name: &str) -> String`
  - `track::Track { tiles: Vec<(i64, i64)>, length: i64 }`, from freq 0's finish to freq 1's
  - `Track::at(&self, along: i64) -> (i64, i64)` in position units; `Track::facing(&self, along: i64) -> u8`, one of 40 directions, toward freq 1's finish
  - `track::find(tiles: &[(i64, i64)], from: &[(i64, i64)], to: &[(i64, i64)]) -> Result<Track, String>`

- [ ] **Step 1: Tests**

```rust
assert_eq!(key("Freq0 CB 01"), key("freq0_cb_1"));
assert_ne!(key("freq0_cb_1"), key("freq0_cb_10"));

// a straight track
let t = find(&row(10..=60, 50), &col(9, 45..=55), &col(61, 45..=55)).unwrap();
assert_eq!((t.tiles[0], *t.tiles.last().unwrap()), ((10, 50), (60, 50)));
assert_eq!(t.length, 50 * 16_000);
assert_eq!(t.at(0), (10 * 16_000 + 8_000, 50 * 16_000 + 8_000));
assert_eq!(t.facing(t.length / 2), 10); // east

// Review focus 1
let mut two_wide = row(10..=60, 50); two_wide.extend(row(10..=60, 51));
assert_eq!(find(&two_wide, &col(9, 45..=55), &col(61, 45..=55)).unwrap().length, 50 * 16_000);
assert!(find(&bent(), &start(), &end()).is_ok());
assert_eq!(find(&with_gap(), &start(), &end()).unwrap_err(),
    "The freighter track has a gap: it doesn't lead from one finish line to the other.");
assert_eq!(find(&row(20..=60, 50), &col(9, 45..=55), &col(61, 45..=55)).unwrap_err(),
    "The freighter track doesn't reach freq 0's finish line.");
```

  `scan` tests, on maps built in the test with regions: a complete map gives `layout`; 12 bays against 11 gives the problem `Freq 0 has 12 cargo bays, freq 1 has 11. Both need the same number.`; 3 bays gives `4 to 20 cargo bays per team are needed; there are 3.`; `station 2 laser` alone gives the problem `Station 2 has only one side (laser).`; a missing region gives `No region called "freq1 finish line".`; a side branch of 5 tiles gives the warning `5 tiles of the freighter track lie beside the way and aren't used.`; an unknown region name is ignored.

- [ ] **Step 2: Run** `cargo test -p modes wasp` — expected: doesn't compile, `wasp` missing.
- [ ] **Step 3: Implement.** `key`: lower case, cut at spaces, `_` and where letters and digits meet, leading zeros off, joined by one space. `find`: shortest way over the painted tiles with 8 neighbours (Dijkstra; 16,000 straight, 22,627 across a corner; ties: lower row, then column). A finish counts as reached when a track tile is in it or next to it. `facing`: direction between the points 2 tiles before and after.
- [ ] **Step 4: Run** the same command — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 1: the map's regions and the freighter's track`

### Task 2: Ships on duty: hold, change in place, protect, fire key

**Files:** Create `crates/sim/src/duty.rs`; modify `crates/sim/src/{lib,world}.rs`.

**Interfaces:**
- Produces:
  - `World::duties: Vec<Option<Duty>>`, empty in every other mode
  - `duty::Duty { hold: Option<Hold>, protected: bool, guns: bool, shield: u8, strike: Option<Strike>, ready_in: u32 }`, `Default` (used from Task 3 on: `shield`, `strike`)
  - `duty::Hold { x: i64, y: i64, direction: u8 }`
  - `World::on_duty(&mut self, id: u16, on: bool)`; `World::duty_mut(&mut self, id: u16) -> Option<&mut Duty>`
  - `World::refit(&mut self, id: u16, kind: ShipKind)`
  - `Event::Trigger { player: u16, pressed: bool }`: each tick the fire key is down for a ship on duty without `guns`; `pressed` only on the first

- [ ] **Step 1: Tests**

```rust
#[test] fn a_world_without_duties_is_the_same_as_ever()   // 2,000 ticks of bots' keys on svs.lvl, twice: once untouched, once
                                                          // with on_duty(id, true) then (id, false) for all before tick 1; players and weapons equal
#[test] fn a_held_ship_stays_and_turns_as_told()          // full thrust for 200 ticks: x, y as the hold, vx == vy == 0, direction() == 10
#[test] fn refit_keeps_place_speed_and_direction()        // Spider to Lancaster while flying: x, y, vx, vy, direction() equal; energy == max_energy; in_game
#[test] fn change_ship_still_goes_to_a_start_position()
#[test] fn nothing_hurts_a_protected_ship()               // an enemy bullet through him: energy unchanged, no Killed
#[test] fn the_fire_key_is_reported_not_fired()           // 3 ticks held: Trigger pressed true, false, false; no Fired; weapons empty
#[test] fn with_guns_the_key_fires()
```

- [ ] **Step 2: Run** `cargo test -p sim duty` — expected: doesn't compile.
- [ ] **Step 3: Implement.** In `World::step`, before controls: a held ship takes the hold's place and direction and no speed; a ship on duty without `guns` loses `input.bullet`; bombs, mines, items and attach are cleared for every ship on duty. `refit` must bump `entries` as `change_ship` does. `change_ship`, `change_frequency`, `spectate` and `remove_player` reset the duty to default.
- [ ] **Step 4: Run** `cargo test -p sim` — expected: PASS, old tests included.
- [ ] **Step 5: Commit** `Killer Wasp 2: ships a game mode can hold, change in place and protect`

### Task 3: Dash, mace, sword and shield

**Files:** Modify `crates/sim/src/{duty,world}.rs`.

**Interfaces:**
- Produces:
  - `duty::StrikeKind { Dash, Mace, Sword }`; `duty::Strike { kind, age: u32 }`; lengths `Dash 25, Mace 20, Sword 40`
  - `World::strike(&mut self, id: u16, kind: StrikeKind, ready_in: u32) -> bool` (false while `ready_in > 0`)
  - `duty::blade(age: u32) -> (i64, i64)`: per mille of its length, degrees (left negative)
  - `Event::Struck { player: u16, by: u16, kind: StrikeKind }`, `Event::ShieldHit { player: u16, by: u16, left: u8 }`, `Event::Clash { a: u16, b: u16 }`

- [ ] **Step 1: Tests**

```rust
assert_eq!(blade(0), (0, 0)); assert_eq!(blade(7), (1000, 0));     // out over the nose
assert_eq!(blade(14).1, -60); assert_eq!(blade(32).1, 60);          // left, then right
assert_eq!(blade(40), (0, 0));

#[test] fn the_dash_goes_six_tiles_and_kills_what_it_touches()  // 95,000..=97,000 units; Struck and Killed; speed afterwards as before it
#[test] fn the_dash_stops_at_a_wall()
#[test] fn the_mace_hits_all_round_not_beyond()                 // enemy edge 2.4 tiles away behind: dead; 2.6: alive
#[test] fn the_sword_kills_where_the_blade_is()                 // 45 degrees left, 3 tiles: alive at age 5, dead by 14; straight behind: alive
#[test] fn strikes_spare_the_own_team_and_the_protected()
#[test] fn walls_stop_strikes()                                 // a wall between the two ships
#[test] fn a_shield_stops_four_from_the_front()                 // left 3, 2, 1, 0; the fifth kills
#[test] fn a_shield_does_nothing_behind_or_while_striking()     // hit from 61 degrees off the nose kills; hit while own strike runs kills
#[test] fn a_shield_stops_a_bullet_too()
#[test] fn head_on_strikes_push_back_and_kill_nobody()          // both within 60 degrees of each other's nose: Clash, both alive
#[test] fn one_strike_hits_the_same_ship_once()                 // shield loses 1, not one per tick
```

- [ ] **Step 2: Run** `cargo test -p sim duty` — expected: FAIL.
- [ ] **Step 3: Implement.** Strikes run after movement, before weapons, by player number; clashes are found before kills. Blade: from the ship's middle, 68 pixels long at 1000 per mille; it hits when the line comes within the target's radius. Push back: 200 pixels per second apart. The shield check sits in `apply_damage` (bullets: where the shot comes from) and in the strikes. Kills go through `World::kill`.
- [ ] **Step 4: Run** `cargo test -p sim` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 3: dash, mace, sword and shield`

### Task 4: The mode's file, cargo and bays

**Files:** Create `crates/modes/src/wasp/{rules,cargo}.rs`; modify `crates/modes/src/{lib,compat}.rs`.

**Interfaces:**
- Consumes: Task 1 `Layout`; Task 2 `Event::Trigger`
- Produces:
  - `rules::WaspRules { map, map_size, map_check, map_folder, settings_folder, settings_file, cargo: u32, cargo_returns: u32, push_time: u32, lives: u32, rounds: u32, time_limit: u32 }`; defaults 48, 0, 75, 3, 3, 0 (seconds)
  - `ModeKind::KillerWasp(WaspRules)`, label `Killer Wasp (built from a map)`; `rules::mode_text(name, &WaspRules) -> String`; `WaspRules::fits_map(&self, file: &str, bytes: &[u8]) -> bool`
  - `cargo::Cargo { pods: Vec<Pod>, filled: [Vec<bool>; 2] }`; `cargo::Pod { place: Place }`; `cargo::Place { Lying{x,y}, Carried(u16), Flying{x,y,vx,vy,by,ticks}, Used }`
  - `Cargo::new(&Layout, &WaspRules, &TileMap) -> Cargo`; `Cargo::carried_by(&self, id: u16) -> Option<usize>`; `Cargo::take(&mut self, id: u16) -> bool` (a station uses it up); `Cargo::drop(&mut self, &World, id: u16)`
  - `Cargo::tick(&mut self, &mut World, &Layout) -> Vec<CargoNews>`; `CargoNews { Picked(u16), Delivered{player, bay}, ThrownIn{player, bay}, Dropped(u16) }`

- [ ] **Step 1: Tests**

```rust
assert_eq!(parse(&mode_text("KW", &r)).unwrap().kind, ModeKind::KillerWasp(r));   // and `push time = x` reads as broken, with its line number
#[test] fn pods_are_shared_out_by_size_and_never_in_walls()  // fields of 100 and 50 tiles, 48 pods: 32 and 16; equal fields get equal numbers
#[test] fn a_worker_picks_up_one_and_only_one()
#[test] fn warriors_and_queens_pick_up_nothing()
#[test] fn an_empty_own_bay_takes_the_pod()                  // full bay, or the enemy's: keeps it
#[test] fn a_thrown_pod_counts_in_a_bay_also_off_a_wall()    // Trigger pressed; filled; ThrownIn by the thrower
#[test] fn a_throw_that_misses_lies_where_it_stops()         // after 150 ticks at most
#[test] fn a_dead_carriers_pod_lies_on_the_last_free_tile()  // Review focus 5: also at the map's edge
#[test] fn changing_ship_or_leaving_drops_the_pod()          // Review focus 2
#[test] fn pods_come_back_only_if_the_file_says_so()         // cargo returns = 30: 3,000 ticks after its use
```

- [ ] **Step 2: Run** `cargo test -p modes wasp` — expected: FAIL.
- [ ] **Step 3: Implement.** Shares: largest remainder. Spots: the field's free tiles in order, every n-th. Pick up within ship radius + 8 pixels. Throw: ship's speed + 300 pixels per second along the nose, walls bounce it as a bouncing bullet. The four `match`es on `ModeKind` (`graphic_slots`, `label`, `no_flags_no_warp`, `compat::requirements`) treat Killer Wasp as Base Duel; `graphic_slots` without `WarpIn`, `TeamWipe`, `BaseTag`.
- [ ] **Step 4: Run** `cargo test -p modes` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 4: mode file, cargo and bays`

### Task 5: Upgrade stations

**Files:** Create `crates/modes/src/wasp/station.rs`.

**Interfaces:**
- Consumes: `Layout::stations`, `Cargo::take`, `World::{refit, duty_mut}`
- Produces:
  - `station::Gear { weapon: Option<Upgrade>, speed: bool }`, one per player, `Default` is a bare worker
  - `station::Stations { owner: Vec<Option<u16>>, inside: Vec<Option<Inside>> }`; `station::Inside { player: u16, side: u8, left: u32 }`
  - `Stations::tick(&mut self, &mut World, &Layout, &mut Cargo, &mut [Gear]) -> Vec<StationNews>`; `StationNews { Claimed{station, team, by}, Entered{station, player}, Upgraded{player, upgrade}, PutOut(u16) }`

- [ ] **Step 1: Tests**

```rust
#[test] fn only_a_queen_claims_and_the_other_queen_flips()
#[test] fn an_unclaimed_or_enemy_station_does_nothing()
#[test] fn without_a_pod_nothing_happens()
#[test] fn the_side_entered_decides()                       // laser half: Lancaster; mace half: Javelin; after exactly 250 ticks
#[test] fn he_comes_out_on_the_far_side_and_isnt_taken_again()
#[test] fn one_at_a_time()
#[test] fn killed_inside_frees_it_and_the_pod_is_lost()
#[test] fn flipped_meanwhile_puts_him_out_with_his_pod()
#[test] fn speed_and_shield_leave_him_a_worker()            // Spider, speed == true or shield == 4; a second one of the same is refused
#[test] fn speed_and_shield_stay_with_the_weapon()          // then sword: Warbird, still speed, shield 4
#[test] fn leaving_the_game_inside_frees_it()               // Review focus 2
```

- [ ] **Step 2: Run** — expected: FAIL.
- [ ] **Step 3: Implement.** Which half: the one whose tile the ship's middle is on. Inside, he is held at the middle of the station and the pod counts as taken only when done or when he dies. Speed: `maximum_speed` and `maximum_thrust` of his ship instead of the initial values, reapplied after `refit`.
- [ ] **Step 4: Run** `cargo test -p modes wasp` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 5: upgrade stations`

### Task 6: The freighter

**Files:** Create `crates/modes/src/wasp/freighter.rs`.

**Interfaces:**
- Consumes: `Track`, `Gear`, `World::duty_mut`, `Event::Trigger`
- Produces:
  - `freighter::Freighter { along: i64, dock: [Option<u16>; 2], state: State, refuses: Vec<(u16, u32)> }`; `State { Empty, Pushed(u16), Blocked{pusher: u16, heat: u32}, Cooling{team: u16, left: u32} }` (teams)
  - `Freighter::new(&Track) -> Freighter`, in the middle of the track's length; half length 7 tiles, half width 2.5
  - `Freighter::dock_place(&self, &Track, team: u16) -> Hold`
  - `Freighter::tick(&mut self, &mut World, &Track, &[Gear], push_time: u32) -> Vec<FreighterNews>`; `FreighterNews { Docked(u16), Released(u16), Blocked(u16), Saved(u16), Burnt(u16), Finished(u16) }`

- [ ] **Step 1: Tests**

```rust
#[test] fn a_docked_worker_pushes_to_his_own_finish()       // freq 0: along falls; the way takes 7,500 ticks, give or take 1%; Finished(0)
#[test] fn speed_pushes_35_per_cent_faster()                // 5,556 ticks, give or take 1%
#[test] fn the_dock_is_at_the_end_away_from_his_finish_facing_it()
#[test] fn ctrl_lets_go_and_fires_nothing()                 // Released; not caught again for 100 ticks
#[test] fn ctrl_held_while_docking_doesnt_let_go()          // Review focus 3: only pressed == true counts
#[test] fn only_workers_dock_in_their_own_dock()
#[test] fn blocking_stops_it_and_burns_the_blocker()        // still for 460 ticks, then Burnt, dead, moving again next tick
#[test] fn a_speed_pusher_burns_him_in_330()
#[test] fn nobody_lets_go_while_blocked()
#[test] fn killing_the_pusher_saves_the_blocker()           // at 459: Saved, 100 ticks still, then he pushes the other way
#[test] fn a_new_ship_in_the_other_dock_burns_from_the_start()  // also during the cooling
#[test] fn killing_the_blocker_ends_it_at_once()
#[test] fn both_dead_in_one_tick_leaves_it_empty()
#[test] fn it_follows_a_bend_and_the_docks_turn_with_it()
#[test] fn leaving_or_changing_ship_frees_the_dock()        // Review focus 2
#[test] fn both_docking_in_one_tick_one_pushes()            // chosen by the world's tick, the same every time
```

- [ ] **Step 2: Run** — expected: FAIL.
- [ ] **Step 3: Implement.** Speed per tick: half the track's length / (`push_time` × 100); the rest is carried over so that no way is lost. A dock catches a worker whose middle is within 1.5 tiles of it. The blocker burns through `World::kill` with himself as killer. Finished: the nose's tile is in the finish line, or the way ends.
- [ ] **Step 4: Run** `cargo test -p modes wasp` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 6: the freighter, docks and blocking`

### Task 7: The match

**Files:** Create `crates/modes/src/wasp/game.rs`; modify `crates/modes/src/runner.rs`, `crates/zones/src/game.rs`.

**Interfaces:**
- Consumes: Tasks 1 to 6
- Produces:
  - `game::Wasp::new(WaspRules, &TileMap) -> Wasp`, `tick(&mut self, &mut World, name) -> Vec<Out>`, `command(...) -> Option<Vec<Out>>` as `Duel`'s
  - `wasp::View { phase: Phase, lives: [u32; 2], filled: [Vec<bool>; 2], rounds: [u32; 2], freighter: FreighterView, stations: Vec<StationView>, pods: Vec<PodView>, gear: Vec<GearView>, strikes: Vec<StrikeView> }`, whole numbers only; `Phase { Idle, Countdown(u32), Playing(u32), Between(u32) }`
  - `Runner::wasp(&self) -> Option<&View>`

- [ ] **Step 1: Tests**

```rust
#[test] fn startkw_begins_after_ten_seconds()               // " .StartKW " works, ".startkwx" doesn't, a second one says "A match is already running."
#[test] fn one_team_alone_may_start()
#[test] fn three_queen_deaths_win() ; #[test] fn all_bays_full_win() ; #[test] fn the_finish_line_wins()
#[test] fn at_once_military_then_cargo_then_freighter()
#[test] fn the_queen_is_who_flies_the_nightwasp()           // two of a team: the first; the other becomes a Spider and is told
#[test] fn in_a_round_nobody_changes_role()                 // Ships menu: told "You can change ship between rounds.", stays what he is
#[test] fn the_dead_come_back_in_their_base_as_workers()    // after 320 ticks; the queen as queen; protected until outside, 500 at most
#[test] fn a_new_round_starts_clean()                       // Review focus 4: nobody held, all docks and stations free, pods and bays as new
#[test] fn three_rounds_win_the_match_then_idle()
#[test] fn weapons_fire_at_their_own_rate()                 // 1,000 ticks held: laser 3 shots, with speed 4; sword 25; mace 17; dash 34
#[test] fn the_same_keys_give_the_same_match()              // 30,000 ticks twice, equal views
```

- [ ] **Step 2: Run** `cargo test -p modes wasp` — expected: FAIL.
- [ ] **Step 3: Implement.** Order in a tick: roles, gear and weapons (`Trigger` to dash, strike, laser), cargo, stations, freighter, wins. Only the laser sets `Duty::guns`, for one shot. Coming back: `warp_to_tile` to the base's middle, as `bdscan::warp_tile`. In `Game::apply_mode_rules`: flags, warp and greens off for this mode.
  Trying it alone, only while `world.role == Role::Alone`: `.kw queen|worker|laser|mace|sword|speed|shield` gives you that; `.kw enemy` puts an enemy worker that stands still 5 tiles ahead of you; `.kw block` lets him dock; `.kw claim` gives your team every station; `.kw clear` takes him away. `.kw` alone lists them. One test per word.
- [ ] **Step 4: Run** `cargo test -p modes -p zones` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 7: rounds, lives, roles and the three wins`

### Task 8: The first map and its settings

**Files:** Create `scripts/make_wasp_map.py`, `testdata/wasp/killer-wasp.lvl`, `assets/ships/killer-wasp.conf`; copy both into the download's `maps/killer-wasp` and `conf/killer-wasp` where `bdeg` style folders are filled (see `.github/workflows/ci.yml`, "Package").

**Interfaces:** Produces a map that `scan` accepts without problems or warnings.

- [ ] **Step 1: Tests** in `crates/modes/src/wasp/scan.rs`: the map has no problems and no warnings, 12 bays a side, 5 stations, all five upgrades; mirrored left to right it is the same map; a Spider (`Radius` 12) fits through every service tunnel, a Lancaster (`Radius` 18) through none; from each base every bay, field, station and dock can be reached by a worker (flood fill with `spawn::can_fit`).
- [ ] **Step 2: Run** — expected: FAIL, no file.
- [ ] **Step 3: Implement.** 160 x 90 tiles around the middle (432..592, 467..557). Bases in the upper left and right corners, freighter track straight across the middle, 4 stations as in the approved sketch plus `station 5 shield`/`speed` below the middle, 2 cargo fields, 2 service tunnels a side. Tileset: the one of `svs.lvl`. The script writes eLVL regions with the spec's names. Settings: `svs.conf` changed only in `Radius`, `InitialSpeed`/`MaximumSpeed` (Spider 1800/2400, warriors 2600/3200, Nightwasp 3200), afterburner off for the Spider, laser bullet 5500 fast, bullets kill in one hit, `EnterDelay` 320, prizes 0.
- [ ] **Step 4: Run** `cargo test -p modes wasp` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 8: the first map and its settings`

### Task 9: Killer Wasp in the Game mode builder

**Files:** Modify `crates/client/src/mode_builder/{mod,draw}.rs`, `crates/zones/src/arena_builder/mod.rs` (refuse packs for now: "Killer Wasp can't go into an arena pack yet.").

**Interfaces:** Consumes `wasp::scan::scan`, `rules::mode_text`. Produces `enum Found { BaseDuel(bdscan::Scan), KillerWasp(wasp::scan::Scan) }` in place of `scan: Option<Scan>`.

- [ ] **Step 1: Tests:** the list shows `Base Duel` and `Killer Wasp`; choosing Killer Wasp and the map gives `Found::KillerWasp` with a layout; a map with problems can't be flown or saved and its problems are listed; saving gives a file that `parse` reads as Killer Wasp; every existing Base Duel builder test still passes; the bots section is hidden for Killer Wasp.
- [ ] **Step 2: Run** `cargo test -p client mode_builder` — expected: FAIL.
- [ ] **Step 3: Implement.** Progress bar text: `Scanning map regions for Killer Wasp`. The panel lists track length in tiles, bays, stations with both sides, fields, then warnings; it scrolls.
- [ ] **Step 4: Run** the same — expected: PASS. Then `SSR_MODE_BUILDER=killer-wasp/killer-wasp,killer-wasp/killer-wasp SSR_SCREENSHOT=/tmp/b.png,300 xvfb-run -a ./subspace-eternal` and look at it (`SSR_MODE_BUILDER` learns the mode from the map).
- [ ] **Step 5: Commit** `Killer Wasp 9: built from a map in the Game mode builder`

### Task 10: Team colours and placeholder pictures

**Files:** Create `crates/client/src/wasp/{mod,art}.rs`; modify `crates/client/src/{main,combat}.rs`.

**Interfaces:** Consumes `wasp::View`. Produces `art::WaspArt::new(&Art) -> WaspArt` (recoloured sheets made once at load, from whatever ship pictures are in use), `art::draw_under(&View, cam)`, `art::draw_over(&View, cam)`, `WaspArt::sheet(team, ship, gear) -> Option<(&Texture2D, u32)>` used by `draw_ship` and `draw_others`.

- [ ] **Step 1: Tests:** `recolour(pixel, team)` keeps black see-through and gives only that team's colours; `armour(frame)` grows the outline by 4 pixels on all sides for all 40 directions; in any other mode `sheet` is `None`, so ships look as before.
- [ ] **Step 2: Run** `cargo test -p client wasp` — expected: FAIL.
- [ ] **Step 3: Implement** as in `docs/mockups/killer-wasp-ship-colours.png` and `killer-wasp-laser-sword.gif`. Colours: orange `ff6e00` with `ffe2b4`; blue `46cdff` with `145fff`. Sword: `duty::blade`, round mount on the hull always shown, trail under the ship. Mace: a ring to 2.5 tiles; its mount is a square. Laser mount: a line along the nose. Dash: 4 fading copies behind her. Shield: an arc of 120 degrees, fainter with every hit. Freighter: a hull of 14 x 5 tiles turned with the track, docks in team colours; the blocker's coil and ship go to red with `heat`, shaking from 70%. Pods, bays (outline or full), stations with a sign on each half, dashed track, finish lines.
- [ ] **Step 4: Run** the tests — expected: PASS. Then screenshots of a flight for each: worker with pod, station, sword swing, blocking at half heat; compare with the two mock-ups.
- [ ] **Step 5: Commit** `Killer Wasp 10: team colours and placeholder pictures`

### Task 11: Top bar, radar, messages, sounds, log

**Files:** Create `crates/client/src/wasp/hud.rs`; modify `crates/client/src/{main,radar,commands}.rs`, `crates/zones/src/game.rs` (log lines).

- [ ] **Step 1: Tests:** `hud::layout(width)` never overlaps the energy bar or either edge at 1024, 1280, 1920 and 2560 wide; `hud::track_mark(along, length, width)` is 0, half and full width at the two ends and the middle, freq 0's finish on the left; the log has a line for every news kind of Tasks 4 to 7.
- [ ] **Step 2: Run** — expected: FAIL.
- [ ] **Step 3: Implement.** Below the energy bar and the countdown: for each team lives, `7/12`, rounds; the small track between them. Radar: freighter, stations, both queens. Messages: `Blue's queen is down (2 left).`, `Orange blocks the freighter!`, `Orange has 2 bays left.`, `The queen of Blue claimed a station.` Winner in the Raptor Hangar letters. Sounds from those the game has. `[Details]` of the mode file: ten short lines on how to play, shown by "Game mode details".
- [ ] **Step 4: Run** `cargo test --workspace` — expected: PASS.
- [ ] **Step 5: Commit** `Killer Wasp 11: top bar, radar, messages, sounds and log`

### Task 12: Try it for real, review, deliver

- [ ] **Step 1:** In the real program, with scripted keys: win one round each way, block and be saved, be burnt, use all five upgrades. Keep the screenshots.
- [ ] **Step 2:** A fresh reviewer reads the whole branch against the spec. Fix what he finds; put off what can wait into `docs/leftovers-to-be-considered.md`.
- [ ] **Step 3:** `docs/DESIGN.md` ("Killer Wasp"), `docs/PROGRESS.md`, and `docs/KILLER-WASP-TEST-GUIDE.md`: what to click, the `.kw` words, what he should see, how to paint his own map in DCME.
- [ ] **Step 4:** Push, wait for the checks, give the owner the Windows download with the short list.
