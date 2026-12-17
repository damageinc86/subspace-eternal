# Base Duel bot teams Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Bot teams (one anchor, the rest rushers) that play whole Base Duel
matches with Marvin's Devastation brain, built from our zero parts, set up
from the Game mode builder.

**Architecture:** A new zero behaviour, `ZeroBehavior::BaseDuel`, whose tree
is Marvin's Devastation tree rebuilt node by node in a new module
`bots/src/zero/baseduel/`, on the existing zero blackboard, movement,
steering, aiming and pathfinder. The running Base Duel match hands the bot
runner a read-only `DuelView` (current base and its two tiles) each tick.
The Game mode builder's left panel gets a Bots section that fills the
game's existing bot lineup.

**Tech Stack:** Rust workspace (`sim`, `bots`, `modes`, `client` with
macroquad). Tests with `cargo test`.

**Spec:** `docs/superpowers/specs/2026-12-15-base-duel-bots-design.md`

## Global Constraints

- Bots press only `sim::Input` keys; physics in `sim` is not changed. A new
  look-ahead helper in `sim` must not change any existing behaviour.
- `sim` stays dependency-free and deterministic (integer, 100 Hz).
- My-Marvin has no licence: facts only, all code written fresh. No Marvin
  code, comments or identifiers copied beyond node names cited in docs.
- zero (MIT) parts reused as now; `THIRD_PARTY_NOTICES.md` already covers zero.
- Budget: 32 bots ≤ 2 ms per tick (release); at most 2 path searches per
  tick for all bots (base routes count).
- Every list scrolls with the mouse wheel; mouse works on every row/button.
- Windows end above the menu bar (existing builder layout rule).
- Plain-language log lines go to the session log.
- CI's clippy is newer than local: use `as_chunks::<N>()`, `is_multiple_of`,
  `is_none_or`, `const { assert!(..) }` (see `docs/HANDOFF.md`).
- Marvin thresholds (tiles unless noted): anchor keep-distance base 45;
  energy extra up to 10; repel: anchor < 20% energy, rushers never; burst:
  target < 7 tiles or own energy < 10%; mine sweep: enemy mine < 8 tiles;
  hover: rusher 7, anchor 20 in a base, 0 on a safe tile, middle
  `10 + id % 10 + (bounty - 750) / 100` clamped 5..30, minus
  `10 * (own energy% - target energy%)`, at least 1; target stickiness 2.5;
  on-enemy-tile range 5; danger-map decay multiplier `5 * energy/max`, at
  least 1; Easy "nerf": aim box +1 ship radius, hover +5.
- Defaults: anchor Lancaster, rusher Warbird, team sizes 2 (+ owner) and 3,
  Normal skill, 0-8 bots a team.

## Review Focus

1. **A base whose route can't be found** (tiles walled off for a big ship,
   e.g. a Lancaster in a 2-tile gap): bots must still play (path straight
   to the enemy / tile), never panic, log once. Test in Task 2.
2. **The owner on freq 0 or 1 alone with bots, or on another freq**: team
   counts and "You" line follow, anchor is always a bot. Test in Task 9.
3. **Bots removed mid-round / match ended mid-attach**: attached bots
   detach, nothing refers to a gone player. Test in Task 4.
4. **Between rounds / before `.startbd`** (no current base): bots patrol
   the middle, never fly to a stale base. Test in Task 7.
5. **Map with no `[Spawn]` area**: patrol points fall back to the map
   centre region. Test in Task 7.

---

### Task 1: Behaviour, duel view and plumbing

**Files:**
- Create: `crates/bots/src/zero/baseduel/mod.rs` (module root, `on_initialize`, placeholder `tree()` returning a `SuccessNode`-wrapped empty `sel`)
- Create: `crates/bots/src/duelview.rs`
- Modify: `crates/bots/src/lib.rs`, `crates/bots/src/zero/mod.rs`, `crates/bots/src/zero/behavior.rs` (`ExecuteContext` gets `pub duel: Option<&'a DuelView>`), `crates/bots/src/brain.rs` (`ZeroBehavior::BaseDuel`, `ZeroBrain::think` takes the view), `crates/bots/src/runner.rs`, `crates/bots/src/behaviours.rs`, `crates/modes/src/duel.rs`, `crates/modes/src/runner.rs`, `crates/client/src/game.rs`, `.github/workflows/ci.yml`

**Interfaces:**
- Produces:
  - `bots::duelview::DuelView { pub base: Option<u32> /* base number */, pub tiles: Option<[(i64, i64); 2]> /* warp-in tile per freq, tiles */, pub playing: bool }` (`Clone, Debug, Default, PartialEq`)
  - `Runner::set_duel(&mut self, view: Option<DuelView>)`; `Runner::events: Vec<String>` (drained by the game into the session log)
  - `modes::duel::Duel::view(&self) -> (Option<u32>, Option<[(i64, i64); 2]>, bool)` (base number, warp-in tiles, round playing) — `modes` doesn't depend on `bots`; the client builds the `DuelView`.
  - `modes::Runner::duel_view(&self) -> Option<(Option<u32>, Option<[(i64,i64);2]>, bool)>` (`None` for non-Base-Duel modes)
  - `Behaviour::BaseDuelAnchor`, `Behaviour::BaseDuelRusher` (names "Base Duel anchor"/"Base Duel rusher"; parse also "bd anchor"/"bd rusher"); `zero_start()` → `ZeroBehavior::BaseDuel`
  - Blackboard key `baseduel::ROLE_KEY: &str = "bd_role"` holding `i32` (0 rusher, 1 anchor); set by `Brain::new` from the behaviour.
  - Both behaviours added to `Behaviour::ALL` (so the Bot editor and `?bot do` list them) with a `help()` line each.
  - `ExecuteContext::duel` (Option)

- [ ] **Step 1: Write failing tests**
  - `modes/src/duel.rs`: `view_reports_current_base_and_tiles` — after `.startbd` and the 10 s countdown (1000 ticks) the view has `playing == true`, `base == Some(n)` for the picked base, and `tiles == Some(rules.bases[i].warp)`; before `.startbd`, `(None, None, false)`.
  - `bots/src/behaviours.rs`: `base_duel_behaviours_parse_and_start_zero` — `Behaviour::parse("bd anchor") == Some(BaseDuelAnchor)`, `zero_start() == Some(ZeroBehavior::BaseDuel)` for both, and `Brain::new(BaseDuelAnchor, Normal, 1).zero.unwrap().bb.value::<i32>(ROLE_KEY) == Some(1)`.
  - `bots/src/runner.rs`: `duel_view_reaches_the_brain` — a runner with one Base Duel bot, `set_duel(Some(v))`, `inputs()` runs without panic and the bot's context saw `v` (assert via a test hook: the placeholder tree writes `bd_seen_base` = base number to the blackboard).
- [ ] **Step 2: Run** `cargo test -p modes view_reports && cargo test -p bots base_duel_behaviours duel_view_reaches` — expect FAIL (missing items).
- [ ] **Step 3: Implement** the items above. `Game::run_tick` calls `self.bots.set_duel(...)` from `self.mode.duel_view()` before `self.bots.inputs`, and after the tick moves `self.bots.events` into `freeze_log::event`. Add `|| github.ref == 'refs/heads/base-duel-bots-behavior-test'` to the end of **both** `if:` lines (52, 76) of `ci.yml`.
- [ ] **Step 4: Run** the three tests, then `cargo test --workspace` — PASS.
- [ ] **Step 5: Commit** `git commit -m "Base Duel bots: behaviours, duel view, runner plumbing"` (with the files listed).

### Task 2: Base routes

**Files:**
- Create: `crates/bots/src/zero/baseduel/route.rs`
- Modify: `crates/bots/src/brain.rs` (`MapCache` gains the route cache)

**Interfaces:**
- Consumes: `zero::path::{find_path, Graph, Search, Path}`, `MapCache::zero_graph`.
- Produces:
  - `pub struct BaseRoute { pub points: Vec<Vector2f>, cum: Vec<f32> }` with
    - `fn nearest(&self, p: Vector2f) -> usize` (nearest point, breadth over the list; ties → lower index)
    - `fn distance(&self, a: usize, b: usize) -> f32` (along the route, tiles)
    - `fn distance_between(&self, a: Vector2f, b: Vector2f) -> f32` (nearest nodes, then `distance`)
    - `fn forward_visible(&self, map: ZMap, from: Vector2f, node: usize, radius: f32, toward_high: bool) -> Vector2f` (furthest point from `node` in that direction still in line of sight with a ship-wide ray; Marvin `FindForwardLOSNode`)
    - `fn rear_visible(...)` same signature, the other direction.
  - `MapCache::base_route(&mut self, map: &TileMap, tick: u32, base: u32, tiles: [(i64,i64);2], radius_px: i64) -> Option<&BaseRoute>` — cached by `(base, radius_px)`; builds at most 2 per tick across all callers (shared counter reset when `tick` changes); returns `None` while waiting or when no path exists (then remembered as "none" so it isn't retried every tick), pushing one log line `"Base Duel route: base {n} radius {r}: none"` or `"... {len} tiles in {ms} ms"` into a `MapCache::events` list the runner drains into `Runner::events`.
  - `"toward_high"` means toward the freq 1 tile (route index rising).

- [ ] **Step 1: Write failing tests** (hand-made `TileMap`s, 64×64, in the test module):
  - `route_follows_corridor_tile_to_tile` — an L corridor 4 tiles wide; route starts at tile 0 and ends at tile 1, `distance(0, last)` within 1 tile of the corridor's centre-line length.
  - `nearest_and_distance_between` — two points along the corridor give their along-route distance (not straight-line).
  - `forward_visible_stops_at_corner` — from the corridor's first leg, forward point lies at the corner, not past it; `rear_visible` toward tile 0.
  - `two_builds_per_tick` — asking for 3 bases in one tick builds 2 (third `None`), next tick builds the third.
  - `blocked_base_is_none_once` (Review Focus 1) — tiles walled apart: `None`, one log line, and not rebuilt next tick.
- [ ] **Step 2: Run** `cargo test -p bots route` — FAIL.
- [ ] **Step 3: Implement.** Route = `find_path` from tile 0 to tile 1 (tile centres), points in tiles. Line-of-sight: zero's ray cast used by `FollowPathNode` with `radius * 1.055` (as Marvin's culling).
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: base routes".

### Task 3: Team sort, current base, status

**Files:**
- Create: `crates/bots/src/zero/baseduel/team.rs`
- Test: same file

**Interfaces:**
- Consumes: `ExecuteContext::duel`, `ctx.players()`, `regions_connected`, `sim::spawn::spawn_area`.
- Produces (blackboard keys, all `pub const` in `team.rs`):
  - `TEAM_IN_BASE`, `ENEMY_IN_BASE`, `LAST_IN_BASE` (`bool`); `TEAM_LIST`, `ENEMY_LIST` (player ids, `Vec<u16>` via a new `BbType` impl if missing).
  - `OWN_TILE`, `ENEMY_TILE` (`Vector2f`, tile centres; erased when there's no base).
  - `fn in_middle(ctx: &mut ExecuteContext, p: Vector2f) -> bool` — connected to the middle point (team 0's `[Spawn]` centre, else the map centre 512,512).
  - Nodes: `SortTeamsNode` (always `Success`), `SetBaseNode` (always `Success`), `StatusNode` (X-radar on if capable, multifire/stealth/cloak off; presses one toggle at most every 80 ticks; returns `Failure` the tick it presses, else `Success`).
- Rules (spec "Every tick", 1, 2, 5): only freqs 0 and 1 count; "in base" = alive and not `in_middle`; `LAST_IN_BASE` = no other living teammate outside the middle, false for a team of one.

- [ ] **Step 1: Write failing tests** with a small world (two bots, a human, a middle box):
  `sort_team_and_enemy_in_base`, `last_in_base_false_for_team_of_one`, `set_base_uses_duel_tiles_per_freq` (freq 1 bot gets `OWN_TILE` = tile 1), `no_base_erases_tiles`, `status_turns_xradar_on_once` (presses X-radar, then nothing for 80 ticks).
- [ ] **Step 2: Run** `cargo test -p bots baseduel::team` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: team sort, base, status".

### Task 4: Attach

**Files:**
- Create: `crates/bots/src/zero/baseduel/attach.rs`

**Interfaces:**
- Consumes: Task 2 route, Task 3 keys, zero `AttachNode`/`DetachNode` facts (F7 / attach key through `InputAction`).
- Produces: `AttachNode` (Marvin `DevaAttach`): returns `Failure` while it is attaching or detaching (stops the tree), else `Success`; `fn attach_choice(ctx: &mut ExecuteContext, route: &BaseRoute) -> Option<u16>`.
- Rules (spec "Every tick" 3): on freq 0/1, `TEAM_IN_BASE && ENEMY_IN_BASE`, alive and `in_middle` → attach to `attach_choice`. Choice: compute along-route distances to own/enemy tiles; enemy leak (closest enemy nearer own tile than closest teammate) or team leak or anchor role → teammate nearest own tile; else teammate (in base, alive) nearest the enemy who is nearest own tile. No route → first teammate in base. Attached and no longer in the middle → detach (F7). Log `"{name} attaches to {target}"` once per attach.

- [ ] **Step 1: Write failing tests:** `attaches_when_both_teams_in_base`, `no_attach_when_enemy_not_in_base`, `anchor_takes_teammate_nearest_own_tile`, `leak_takes_teammate_nearest_own_tile`, `otherwise_takes_teammate_nearest_leading_enemy`, `detaches_after_arrival`, `target_leaves_mid_attach` (Review Focus 3: the target is removed from the world; next tick no panic, choice recomputed, a recalled attached bot is detached).
- [ ] **Step 2: Run** `cargo test -p bots baseduel::attach` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: attach".

### Task 5: Finding a target

**Files:**
- Create: `crates/bots/src/zero/baseduel/target.rs`

**Interfaces:**
- Consumes: `zero::nodes::is_visible` (cloak/stealth/X-radar rules), Task 2/3.
- Produces: blackboard `TARGET_KEY = "bd_target"` (`PlayerRef`); `FindInMiddleNode`, `FindInBaseNode` (each `Success` with a target, `Failure` without, and both write/erase `TARGET_KEY`); `fn valid_target(ctx, t: &ZPlayer) -> bool`.
- Rules (spec "Find an enemy"): valid = alive, other freq, ship 0-7 (not spectating, not Nightwasp-as-spectator), not on a safe tile, region-connected, visible by `is_visible`. Middle cost = `distance / max_speed + |heading·dir − 1| / 2 * (rotation_seconds_per_turn / 2)`; keep the current target unless the best is 2.5x cheaper. Base: nearest along the route; rushers with `LAST_IN_BASE` return `Failure`; fails when there is no route or the bot is in the middle.

- [ ] **Step 1: Write failing tests:** `middle_picks_cheapest_with_turning`, `middle_sticks_to_current_target`, `base_picks_nearest_along_route_not_straight_line`, `skips_safe_tile_and_cloaked`, `rusher_last_in_base_finds_none`.
- [ ] **Step 2: Run** `cargo test -p bots baseduel::target` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: targets".

### Task 6: Weapons and close combat

**Files:**
- Create: `crates/bots/src/zero/baseduel/combat.rs`
- Modify: `crates/sim/src/weapon.rs` (add `project_bullet`)

**Interfaces:**
- Consumes: `zero::nodes::{calculate_shot, weapon_speed, weapons}`, `sim::weapon::project_bomb`, `ZPlayer`, Task 5 target.
- Produces:
  - `sim::weapon::project_bullet(map, s, arena, frequency, (x,y), (vx,vy), direction, hit) -> Option<(i64, i64, u32)>` — same contract as `project_bomb`, for the ship's bullet (its bounce setting), returning where `hit` first says true. Pure look-ahead; no change to `spawn`/`integrate`.
  - Nodes: `ShootNode` (Marvin `ShootEnemy`), `HoverNode` (Marvin `DevaMoveToEnemy`: steering `seek_distance` toward target position at the hover distance plus `face` the aim solution), `BurstNode`, `RepelNode`, `MineSweepNode` (returns `Success` always, "ignore"-style, so it can sit in parallels), `BounceShotNode`.
  - Blackboard `AIM_KEY = "bd_aim"` (`Vector2f`).
- Rules: spec "With a target" values (Global Constraints). Shoot: try each barrel (double barrel: two side offsets at 0.8 radius), then the bomb last; skip the bomb if the target is within `bomb_explode_pixels * max_bomb_level + target radius`; prefer guns when double barrel or gun DPS > bomb DPS (then drop the bomb try); fire when the heading ray meets a box of `target radius * 1.4` (bomb 1.0; cloaked target without X-radar 3.0; Easy +1) round the solution. Bounce shot: only with a target out of sight and not on a safe tile; bomb (respecting its fire delay) if `project_bomb` hits the target box, else bullet if `project_bullet` does.

- [ ] **Step 1: Write failing tests:** `sim`: `project_bullet_bounces_off_wall` (bouncing bullets settings: a bullet fired at a wall reaches a point behind the shooter's line; non-bouncing returns `None` there) and `project_bullet_changes_nothing` (world stepped with and without calls is identical). `bots`: `shoots_when_aimed_at_target`, `no_bomb_point_blank`, `prefers_guns_with_double_barrel`, `burst_when_close_or_low`, `anchor_repels_below_20_percent_rusher_never`, `mine_sweep_repels_near_enemy_mine`, `bounce_shot_around_corner`, `hover_distances_by_role_and_place` (7/20/0/middle formula).
- [ ] **Step 2: Run** `cargo test -p sim project_bullet && cargo test -p bots baseduel::combat` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: weapons and close combat".

### Task 7: Routes in play, danger map, patrol

**Files:**
- Create: `crates/bots/src/zero/baseduel/movement.rs`, `crates/bots/src/zero/baseduel/danger.rs`

**Interfaces:**
- Consumes: Tasks 2-6; zero `Mover::go_to`/`follow` for path following (as `zero::nodes::GoToNode`).
- Produces:
  - `danger::DangerMap` (per bot, tile grid `Vec<f32>` sized to the map, sparse-cleared): `fn decay(&mut self, dt: f32, multiplier: f32)`, `fn cast(&mut self, ctx: &ExecuteContext)` (marks tiles each enemy bullet/bomb in flight will cross, by its velocity and remaining life, stopping at walls), `fn value(&self, p: Vector2f) -> f32`. Stored in `BotController` as `pub danger: Option<DangerMap>`.
  - Nodes: `CastDangerNode` (anchors outside the middle; always `Failure`, as Marvin's anchor sequence ends in a failure so the selector goes on), `RusherRouteNode`, `AnchorRouteNode`, `PathToTargetNode`, `PatrolMiddleNode`, `PatrolBaseNode`.
  - `fn patrol_points(world: &World) -> Vec<Vector2f>` — 8 points: corners and edge midpoints of a square of half-side = team 0 `[Spawn]` radius round its centre; no spawn area → round the map centre with half-side 57 (Marvin's square).
- Rules: spec "Rusher route", "Anchor route", "No target". Anchor keep-distance = `45 + braking + 10 * (1 - energy%) `, braking = `(enemy speed + own closing speed)² / (2 * thrust)` (Marvin's `v/2 * v/thrust`); back off (reverse steering toward the rear visible point) when nearer than that or the danger map is non-zero within braking distance along the velocity; backing off on a safe tile → fire bullets, clear path. Rusher: path to target; if time to bullet range < time to turn 360°, steer straight ahead. Patrol base: own tile when `LAST_IN_BASE`, else enemy tile; within 5 tiles of the enemy tile on a safe tile → fire, clear path (`Failure`).

- [ ] **Step 1: Write failing tests:** `danger_marks_bullet_line_and_fades`, `danger_stops_at_walls`, `anchor_backs_off_when_enemy_close`, `anchor_backs_off_from_danger`, `anchor_advances_when_far`, `rusher_drives_forward_when_close`, `patrol_middle_cycles_points`, `patrol_points_without_spawn_area` (Review Focus 5), `patrol_base_goes_to_enemy_tile_then_home_when_last`, `no_base_means_middle_patrol` (Review Focus 4: `duel.tiles == None` → `PatrolBaseNode` fails, middle patrol runs, no route requested).
- [ ] **Step 2: Run** `cargo test -p bots baseduel::movement baseduel::danger` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: routes in play, danger map, patrol".

### Task 8: The whole tree, skill, a match of bots

**Files:**
- Modify: `crates/bots/src/zero/baseduel/mod.rs` (`tree()`, `on_initialize`), `crates/bots/src/brain.rs` (skill reaches Base Duel bots)
- Create: `crates/bots/tests/baseduel_match.rs` (or a test module in `mod.rs` if the crate has no `tests/`; follow existing practice)

**Interfaces:**
- Consumes: every node above.
- Produces: `baseduel::tree() -> Node`, exactly in the spec's order:

```
seq[ SortTeams, SetBase, Attach, (dead → stop), Status,
     sel[ seq[ is_anchor, not_in_middle, CastDanger ],          // always fails → falls through
          sel[ seq[ sel[FindInMiddle, FindInBase],
                    sel[ Repel,
                         seq[ in_sight, sel[ seq[is_anchor, not_in_middle, par[Burst, MineSweep, AnchorRoute→follow]],
                                             par[ sel[Burst, Repel, Shoot], Hover ] ] ],
                         par[ BounceShot, sel[ MineSweep, RusherRoute→follow, AnchorRoute→follow, PathToTarget→follow ] ] ] ],
               sel[ PatrolMiddle→follow, PatrolBase→follow ] ] ] ]
```
  `AnchorRoute` also runs for a rusher that is `LAST_IN_BASE` (spec).
- Skill (`Brain` passes `Skill` into `ZeroBrain` for Base Duel bots only; other zero bots unchanged): the aim solution is turned by the skill's aim error (re-rolled every 50 ticks, `Skill::aim_error`), target changes wait `Skill::reaction_ticks`, Easy adds the nerf (Global Constraints).
- Bot log lines (into `Runner::events`): added/removed with role and ship (from the runner), stuck > 10 s (same tile ±1 for 1000 ticks while not in the middle and alive: `"{name} stuck at {x},{y}"`, once per stuck spell), tags (`"{name} touches the enemy tile"` when on the enemy tile within range).

- [ ] **Step 1: Write failing tests:**
  - `tree_order_anchor_falls_through_cast` — an anchor in a base with a target both casts danger and shoots in one tick.
  - `skill_easy_misses_more` — over 500 ticks against a still target, Easy hits fewer than Hard (count of `Shoot` presses whose ray meets the true box).
  - `bots_alone_play_a_match_on_bdeg` — load `testdata/bdeg/bdeg.lvl` with the built-in bdeg settings (as the existing Base Duel tests do), rules from a real scan (`modes::bdscan`), 3 v 3 bots, `.startbd` by the runner's test harness; run up to 60 minutes of game time (360 000 ticks) and assert the match ends with a winner, at least one round won by **tag** and at least one by **wipe** (from the duel's `Out` events).
  - `match_budget` (`#[ignore]`-free but release-sensitive like the existing perf test: follow `bots/src/perf.rs` practice) — 16 Base Duel bots average ≤ 2 ms per tick over 6 000 ticks.
- [ ] **Step 2: Run** `cargo test -p bots baseduel` — FAIL.
- [ ] **Step 3: Implement**; tune only within the spec's values if the match test doesn't finish (record any change in the PROGRESS entry).
- [ ] **Step 4: Run** `cargo test -p bots baseduel` and `cargo test --release -p bots match_budget` — PASS.
- [ ] **Step 5: Commit** "Base Duel bots: full tree, skill, match test".

### Task 9: Bots section in the Game mode builder

**Files:**
- Create: `crates/client/src/mode_builder/bots.rs` (state + rules of the section)
- Modify: `crates/client/src/mode_builder/mod.rs`, `crates/client/src/mode_builder/draw.rs` (panel lines, `click`, `wheel`), `crates/client/src/game.rs` (log lines from `Runner::events`, already wired in Task 1)

**Interfaces:**
- Consumes: `Game::bots` (`Runner`, `Lineup`, `BotSpec`, `Freq`), `Behaviour::BaseDuel*`, `Skill`.
- Produces:
  - `pub struct BotTeams { pub sizes: [u8; 2], pub skill: Skill, pub rows: Vec<BotRow>, pub scroll: usize }`, `pub struct BotRow { pub name: String, pub ship: ShipKind, pub team: u16, pub anchor: bool }`.
  - `BotTeams::default()` → sizes `[2, 3]`, Normal; `fn set_size(&mut self, team: u16, n: u8)` (0..=8; adds/removes rows at the team's end; keeps one anchor per non-empty team of 2+ bots-or-people; a team of one bot alone is a rusher unless the owner is on it); `fn set_anchor(&mut self, row: usize)` (the team's old anchor becomes a rusher); `fn cycle_ship(&mut self, row)`, `fn cycle_team(&mut self, row)` (re-applies anchor rules to both teams); `fn specs(&self) -> Vec<BotSpec>` (behaviour from `anchor`, freq fixed `Freq::Fixed(team)`, skill).
  - `fn owner_line(owner_freq: u16) -> Option<u16>` — `Some(0|1)` when the owner is on that team (the "You +" goes on that team's line), `None` otherwise (both lines bots only).
  - Panel lines under "bases found / warnings", above the buttons, exactly as the spec's sketch; `[ Add bots ]` → `lineup` loaded with `specs()`, `deploy_all = true`, `BringIn::AllAtOnce`, `Teams::AsSet`; `[ Remove bots ]`, `[ Change ]`, `[ Exit ]` → `Runner::recall_all`. Edits while bots are in play reload the lineup (as Zone Admin does).
  - Developer option `SSR_MODE_BUILDER_BOTS=1` (adds the default bots after the scan, for screenshots).
- [ ] **Step 1: Write failing tests** (`bots.rs` and `draw.rs` test modules):
  `defaults_two_and_three`, `one_anchor_per_team`, `set_anchor_moves_it`, `team_of_one_bot_is_rusher`, `owner_on_team_anchor_still_a_bot` and `owner_on_other_freq_both_teams_bots` (Review Focus 2), `cycle_team_reapplies_anchors`, `specs_have_fixed_freqs_and_roles`, `panel_shows_bots_section_after_scan` (lines include `"Bots"`, `"[ Add bots ]"`, `"[ Remove bots ]"`, and end above the menu bar like the other layout tests), `wheel_scrolls_bot_rows`, `click_add_and_remove_bots` (lineup in play count goes 5 → 0), `change_and_exit_recall_bots`.
- [ ] **Step 2: Run** `cargo test -p client mode_builder` — FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4: Run** `cargo test -p client mode_builder` then `cargo test --workspace`, `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings` — PASS.
- [ ] **Step 5: Screenshot check:** copy `testdata/bdeg/bdeg.lvl` to `target/debug/maps/bd/` and the bdeg conf to `target/debug/conf/bd/`, build `cargo build -p client`, run in `target/debug`: `SSR_MODE_BUILDER=bd/bdeg,bd/bdeg SSR_MODE_BUILDER_BOTS=1 SSR_SCREENSHOT=/tmp/bots.png,600 xvfb-run -a ./subspace-reborn`, then again with `SSR_STARTBD=1` at 2500 frames; look at both (Bots section readable, bots in the base after the countdown). Remove the copied files.
- [ ] **Step 6: Commit** "Base Duel bots: Bots section in the Game mode builder".

### Task 10: Docs and hand-over

**Files:**
- Modify: `docs/DESIGN.md` (new section "Base Duel bots (owner, 2026-12-15; branch `base-duel-bots-behavior-test`)": what the owner sees, roles, rules with Marvin's values, Claude's calls, licence note), `docs/PROGRESS.md` (session entry), `docs/HANDOFF.md` (point to this work), Bot editor help text for the two behaviours (`Behaviour::help`).

- [ ] **Step 1:** Write the sections above in plain language.
- [ ] **Step 2: Run** `cargo test --workspace` — PASS (help text tests, if any).
- [ ] **Step 3: Commit** "Base Duel bots: docs"; push with `git -c push.negotiate=true push`.
