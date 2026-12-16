# Base Duel bots — faithful Marvin port, implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the Base Duel bot brain's movement, path, aim and target code with a step-for-step copy of My-Marvin's (Devastation) stack, and give Base Duel bots their attach bounty automatically.

**Architecture:** New modules under `crates/bots/src/baseduel/`: `rays`, `regions`, `graph` (path graph + A*), `search` (base routes and route search), `steer`, `shooter`, `influence`. The Devastation nodes in `team/attach/target/combat/movement` are rewritten on top of them, and `brain.rs` runs Marvin's `Bot::Update` (tree, wall feelers, steer). Grids built once per (map, radius) in `MapCache`. Auto-prize in `runner.rs`.

**Tech Stack:** Rust (`bots` crate; `sim` untouched except reads), cargo test.

**Spec:** `docs/superpowers/specs/2026-12-16-base-duel-bots-marvin-port-design.md`

## Global Constraints

- Zero bots and `!behaviors` output unchanged; `sim` physics unchanged.
- Marvin has no licence: write every line here; facts only. zero (MIT) pieces keep their notice.
- Units as Marvin's: tiles, tiles/s, thrust `thrust*10/16`, rotation raw units, radius `Radius/16` (14 when 0).
- Release budget: 32 bots ≤ 2 ms a tick on average in `match_budget`.
- Every new event the owner would want goes to the session log through `MapCache::events`.
- The whole-match test on bdeg must still finish (seeds 1–3).

## Review Focus

1. A bot spawning on a tile its radius can't occupy (path start not traversable) → `GetPathableNeighbor` gives a start; no empty path forever (graph test `path_from_wall_hugging_start`).
2. Ray casts with axis-parallel directions (1/0 = infinity) must not loop or panic (rays test `axis_parallel_ray`).
3. Target dies mid-route: BFS from an invalid position returns "none" and nodes fail, not panic (search test `bfs_invalid_start`).
4. Map without a route for the active base: Marvin fails base nodes, bots patrol the centre; no freeze (movement test `no_route_patrols_centre`).
5. Auto-prize must never touch zero bots or humans (runner test `auto_prize_only_base_duel_bots`).

---

### Task 1: Ray casts (`rays.rs`)

**Files:** Create `baseduel/rays.rs`; modify `baseduel/mod.rs` (`pub mod rays;`).

**Interfaces — Produces:**
- `pub struct Cast { pub hit: bool, pub distance: f32, pub position: Vector2f, pub normal: Vector2f }`
- `pub enum Barrier { Solid, Edge }`
- `pub fn ray_cast(map: ZMap, regions: Option<&Regions>, barrier: Barrier, from, dir, max_len) -> Cast` (grid walk, corner rules, Edge needs regions)
- `pub fn solid_cast(map, from, to) -> Cast`, `diameter_hit(map, from, to, r) -> bool`, `radius_hit(map, from, to, r) -> bool`, `radius_edge_hit(map, regions, from, to, r) -> bool`
- `pub fn ray_box(origin, dir, lb, rt) -> Option<(f32, Vector2f)>`, `pub fn floating_ray_box(origin, dir, centre, size) -> bool`
- Solid = `map.is_solid(x, y, 0xFFFF)`; out of map counts as no hit (Marvin only tests valid tiles).

- [ ] Tests (rays): `hits_wall_ahead` (from (10.5,10.5) east, wall column x=15 → distance 4.5, normal (-1,1)); `vertical_hit_normal` (normal (1,-1)); `misses_within_range`; `axis_parallel_ray` (dir (0,1) terminates); `radius_needs_both_sides` (one side blocked → radius false, diameter true); `floating_box_hit_and_miss`.
- [ ] Run, watch fail; implement; run `cargo test -p bots baseduel::rays` → PASS; commit.

### Task 2: Regions with edges (`regions.rs`)

**Interfaces — Produces:** `pub struct Regions { .. }` with `build(map: ZMap, radius) -> Self`, `is_connected(a: Vector2f, b: Vector2f) -> bool`, `is_edge(x: u16, y: u16) -> bool` (outside map = edge), `tile_count(p: Vector2f) -> usize`, `region(p) -> Option<u32>`.
Fill as Marvin's `RegionFiller`: seed on `can_overlap_tile`, 4-way `TraverseEmpty` (`can_occupy_radius` false → potential edge of this region; unregistered + `can_traverse(from centre, to centre)` → join), then `FillSolid` from the topmost potential edge, 8-way over potential edges, marking edge owners unless `IsEmptyBaseTile`.

- [ ] Tests: `box_room_is_one_region`; `wall_ring_is_edge_inside_not` (room 20..30 walls: (20,25) edge, (25,25) not); `separate_rooms_not_connected`; `tile_count_counts_room`.
- [ ] Implement, PASS, commit.

### Task 3: Path graph and A* (`graph.rs`)

**Interfaces — Produces:** `pub struct MGraph { pub radius: f32, pub regions: Regions, .. }`, `MGraph::build(map, radius)`; `weight(x,y) -> f32`; `find_path(&self, scratch: &mut MSearch, map, from, to, mined: &dyn Fn(u16,u16)->bool) -> Vec<Vector2f>`; `pub fn create_path(path: &mut Vec<Vector2f>, g, s, map, pos, from, to, mined)` (keeps path when `back` within 3 tiles of `to` and next point not diameter-blocked); `occupy_center(map, p, r) -> Vector2f`; `pathable_neighbor`.
Traversable = `can_overlap_tile`; diagonal gap flag when two offset rects; edges per Marvin `CalculateEdges` (rect containment; diagonals need N/S set); `FindEdges` diagonal-gap pruning and parent removal; weights per `SetMapWeights` (100 within `int(r+0.5)`, `close/d` under `close=5+int_r`, else 1); +10 on mined; A* with `f_last` skip; path = occupy centre of start (if goal has parent) then each node's occupy centre.

- [ ] Tests: `weights_near_wall` (radius 0.875: d=1 →100, d=2 →3, d=4 →1.5, d=6 →1); `path_around_wall`; `path_points_clear_of_walls`; `path_from_wall_hugging_start`; `no_path_between_regions`; `create_path_keeps_path_in_sight`.
- [ ] Implement, PASS, commit.

### Task 4: Base routes and route search (`search.rs`)

**Interfaces — Produces:** `pub struct Route { pub points: Vec<Vector2f>, set: HashSet<(u16,u16)> }`; `Route::build(g, s, map, t0, t1)`; `nearest_bfs(&self, regions, p) -> Option<usize>`; `nearest_by_distance`; `distance(i, j) -> f32`; `path_distance(regions, a, b) -> f32`; `forward_los(map, regions, pos, index, r, high_side)`, `rear_los(...)`. Replaces `route.rs`; MapCache `base_route` returns `Route`.

- [ ] Tests: `bfs_walks_round_corner_not_through_wall` (L base: point across a wall is not chosen); `bfs_invalid_start` → None; `distance_sums_segments`; `forward_and_rear_los_stop_at_corner`.
- [ ] Implement, PASS, commit.

### Task 5: Steering (`steer.rs`)

**Interfaces — Produces:** `pub enum Override { None, Forward, Reverse }`; `pub struct MSteer { pub delta: Vector2f, pub rotation: f32 }` with `seek`, `arrive(me, target, target_vel)`, `face(me, at)`, `avoid_walls(me, map, max_look)`, `steer(me, dt, ov) -> Input`; `pub fn move_to(st, me, target, dist, target_vel)` (Bot::Move); `pub struct MMe { pos, vel, heading, max_speed, thrust (tiles/s²), rotation (raw), radius, energy_pct }` read from World.

- [ ] Tests: `arrive_closing_speed` (thrust 10, 5 tiles → desired √100=10 capped by max+1); `steer_reverses_when_target_behind` (Down pressed, no turn); `forward_override_turns_around`; `deadzone_no_turn`; `no_thrust_until_facing`; `avoid_walls_pushes_off_wall`; `move_holds_distance`.
- [ ] Closed loop in sim: `steers_to_point_and_stops` (within 2 tiles, speed < 2 after 6 s).
- [ ] Implement, PASS, commit.

### Task 6: Shooter (`shooter.rs`)

**Interfaces — Produces:** `calculate_shot(p_shooter, p_target, v_shooter, v_target, speed) -> Option<Vector2f>`; `bouncing_shot_hit(map, me: &MMe, p_target, v_target, r_target, speed, alive_s, bounces) -> bool`; `can_shoot(map, pos, solution, weapon_vel, alive_s) -> bool`.

- [ ] Tests: `still_target_solution_is_target`; `leads_moving_target`; `no_solution_when_faster`; `can_shoot_range_and_safe`; `bounce_finds_wall_shot` / `bounce_none_when_blocked`.
- [ ] Implement, PASS, commit.

### Task 7: Influence map (`influence.rs`)

**Interfaces — Produces:** `pub struct Influence` (dense `Vec<f32>` 1024²), `value(p)`, `decay(pos, max_speed, dt, mult)`, `cast_weapons(ctx)` (Marvin's `CastWeapons`/`CastInfluence`, on-screen enemy weapons, types, widths, bounces), `pub fn avoid(&self, pos, vel, braking) -> bool` (any tile ≥ 0.1? — Marvin's `AvoidInfluence` read from Devastation.cpp at implementation). Shared as `Rc<RefCell<Influence>>` per bot.

- [ ] Tests: `bullet_marks_line_fading`; `stops_at_wall_and_bounces_bomb`; `own_team_ignored`; `decay_clears`; `avoid_sees_marks_ahead_only`.
- [ ] Implement, PASS, commit.

### Task 8: Devastation tree on the new stack

**Files:** rewrite `baseduel/{mod,team,attach,target,combat,movement,brain}.rs`; delete `route.rs`, `danger.rs`; adjust `testkit.rs`.

Marvin's exact nodes and order (Devastation.cpp; re-read each node there when writing it): team sort, set region, attach (halt until attached; F7 when attached), toggle status, role selector, `path_or_shoot`, `FollowPath`, MoveToEnemy with `move_to` + `face(solution)`, anchor base path, rusher base path (Forward override), patrol centre/base. Target validity per `FindEnemyInBase` (no screen rule in base, anchors may keep dead targets). Brain `think`: reset steer, run tree, `avoid_walls(35)` if path non-empty and `path[0]` within 20, `steer(dt, override)`, reset override.
Remove: anchor firing while holding, 1v1 push, in-the-way filter, last-bot fights, prize-up.

- [ ] Port node tests (keep the useful existing ones, rewrite expectations to Marvin's): `anchor_goes_aft_when_close_fore_when_far`, `anchor_goes_aft_from_influence`, `rusher_forward_override_when_close`, `rusher_fires_only_with_solution_in_range`, `base_target_any_enemy_in_area`, `middle_stickiness_literal`, `attach_halts_until_attached`, `follow_path_culls_seen_points`, `no_route_patrols_centre`.
- [ ] Closed loop: `follows_route_through_base_without_wall_hits` on bdeg base 1 (≤ 3 wall bounces end to end).
- [ ] Implement, `cargo test -p bots` PASS, commit.

### Task 9: Auto-prize

**Files:** `bots/src/runner.rs`.
In `manage`, for each Base Duel bot that is alive and in a ship whose `bounty < attach_bounty`, set bounty to `attach_bounty`; log `"<name> given bounty N to attach"` once per life.

- [ ] Tests: `auto_prize_sets_attach_bounty`; `auto_prize_only_base_duel_bots` (zero bot and human unchanged).
- [ ] Implement, PASS, commit.

### Task 10: Match, budget, docs, delivery

- [ ] `cargo test --workspace` (incl. `bots_alone_play_a_match_on_bdeg`), `cargo test --release -- --ignored match_budget` → ≤ 2 ms for 32 bots; `cargo fmt --check`; `cargo clippy` clean.
- [ ] Update DESIGN.md "Base Duel bots", PROGRESS.md, HANDOFF.md; commit; push; wait for CI artifacts.
