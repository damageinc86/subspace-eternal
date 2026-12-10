# Base Duel, Stage 1: Map Regions (eLVL) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The game reads every part of the eLVL data DCME writes into a
`.lvl`, keeps it with the map, and acts on regions as ASSS does (no
antiwarp, no weapons, no receive antiwarp, no receive weapons, auto-warp,
enter/leave events), logged in the session log.

**Architecture:** A new dependency-free parser `sim::elvl` turns the eLVL
section into an `Elvl` value held by `TileMap` (behind an `Arc`, like the
tiles). A new `sim::region` module keeps each player's current regions in
`World`, checks them every `Misc:RegionCheckInterval` ticks, emits
`Event::RegionEntered` / `RegionLeft` / `ArenaWarp`, and sets the effect
flags that `World::antiwarped`, firing and damage consult. Weapons carry
`harmless` and `fired_tick` so no-weapons and no-receive-weapons follow
ASSS exactly. The client logs it, draws a developer overlay, and handles
cross-arena warps.

**Tech Stack:** Rust workspace (`sim` no dependencies, integer math, 100 Hz),
macroquad client.

**Spec:** `docs/superpowers/specs/2026-12-10-base-duel-design.md` (Stage 1).

## Global Constraints

- `sim` stays dependency-free and deterministic (CLAUDE.md).
- A map without an eLVL section, and every existing map (`svs.lvl`,
  `trench.lvl`, `editor-preview.lvl`), plays exactly as today.
- Defaults from ASSS: `Misc:RegionCheckInterval` default **100** ticks;
  `rBSE`, `rNFL` kept with no effect; `rPYC` kept, logged "kept, not run".
- Regions are never drawn for players; only with `SSR_SHOW_REGIONS=1`.
- Every chunk, known or unknown, is kept in the parsed `Elvl`.
- Session log (`freeze_log::event`) for: map eLVL summary on load, every
  region enter/exit, every auto-warp, every `rPYC` region.
- Branch `game-mode-builder-base-duel`, added to both `if:` lines of
  `.github/workflows/ci.yml`.
- After every task: `cargo fmt`, `cargo clippy --workspace --all-targets
  -- -D warnings`, `cargo test --workspace` clean.

## Review Focus

1. A malformed eLVL (chunk size past the end, RLE running past column 1023
   or row 1023, repeat-row on row 0): the map still loads with all its
   tiles; the broken part is dropped and a reason is kept for the log
   (tests in Task 1 and Task 2).
2. A player who dies, spectates or leaves while inside a region: he gets
   `RegionLeft` events and his effect flags clear, so no stale
   "no weapons" follows him to his respawn (test in Task 3).
3. Overlapping regions: leaving one region keeps the other region's
   effect (test in Task 4).
4. Auto-warp with `-1` coordinates (keep that axis) or coordinates off the
   map: keep the axis as ASSS does; clamp to 0..=1023 (test in Task 3).
5. Determinism with regions active: two runs on `bdeg.lvl` give identical
   ships, weapons and events (test in Task 4).

---

### Task 1: eLVL parser (`sim::elvl`)

**Files:**
- Create: `crates/sim/src/elvl.rs`
- Modify: `crates/sim/src/lib.rs` (add `pub mod elvl;`)
- Create: `testdata/bdeg/bdeg.lvl` (copy of `/mnt/user-data/uploads/7c188db5-bdeg.lvl`; owner allowed it in the repo, 2026-12-10)
- Modify: `testdata/README.md` (one line: Base Duel map by the owner's zone, used by region tests)
- Modify: `.github/workflows/ci.yml` (append `|| github.ref == 'refs/heads/game-mode-builder-base-duel'` to both `if:` lines that list branches)

**Interfaces:**
- Produces (all `pub`, all `#[derive(Clone, Debug, Default, PartialEq, Eq)]` where they hold data):
  - `struct RawChunk { kind: [u8; 4], data: Vec<u8> }`
  - `struct Span { y: u16, x0: u16, x1: u16 }` (inclusive x range on one row)
  - `struct AutoWarp { x: i16, y: i16, arena: Option<String> }` (tiles; negative = keep that axis)
  - `struct Bookmark { slot: u8, x: u16, y: u16 }`
  - `struct Region { name: String, spans: Vec<Span>, color: Option<[u8; 3]>, is_base: bool, no_antiwarp: bool, no_weapons: bool, no_flag_drops: bool, no_recv_antiwarp: bool, no_recv_weapons: bool, autowarp: Option<AutoWarp>, code: Option<String>, chunks: Vec<RawChunk> }`
    - `fn tile_count(&self) -> usize`
    - `fn contains(&self, x: i64, y: i64) -> bool` (binary search on spans sorted by `(y, x0)`)
    - `fn rect(name: &str, x0: u16, y0: u16, x1: u16, y1: u16) -> Region` (inclusive; for tests and later stages)
  - `struct Elvl { chunks: Vec<RawChunk>, attrs: Vec<(String, String)>, regions: Vec<Region>, wall_tiles: Vec<[u8; 16]>, text_tiles: Vec<(u8, u8)>, bookmarks: Vec<Bookmark>, lvz: Vec<String>, dcme_id: Option<String>, tiles: Vec<u8>, problems: Vec<String> }`
    - `tiles` = raw 4-byte records of `TILE` chunks (applied by Task 2)
    - `fn parse(lvl: &[u8]) -> Elvl` (whole `.lvl` bytes; never fails: anything unreadable goes into `problems`; no eLVL → `Elvl::default()`)
    - `fn regions_at(&self, x: i64, y: i64) -> Vec<u16>` (indices into `regions`, ascending)
    - `fn region_named(&self, name: &str) -> Option<u16>` (ASCII case-insensitive, first match, as ASSS)
    - `fn summary(&self) -> String` (one line: chunk counts by type, region count, problems count)
  - `fn decode_rtil(data: &[u8]) -> Result<Vec<Span>, String>`

- [ ] **Step 1: Copy the map, add the CI branch, write failing tests**

In `elvl.rs` tests:

```rust
const BDEG: &[u8] = include_bytes!("../../../testdata/bdeg/bdeg.lvl");
const TRENCH: &[u8] = include_bytes!("../../../assets/maps/trench.lvl");

#[test]
fn bdeg_regions() {
    let e = Elvl::parse(BDEG);
    assert!(e.problems.is_empty(), "{:?}", e.problems);
    assert_eq!(e.regions.len(), 98);
    let at = |n: &str| &e.regions[e.region_named(n).unwrap() as usize];
    assert_eq!(at("EG1_0").spans, vec![Span { y: 42, x0: 128, x1: 128 }]);
    assert_eq!(at("eg1_1").spans, vec![Span { y: 83, x0: 107, x1: 107 }]);
    assert_eq!(at("EG48_0").spans, vec![Span { y: 959, x0: 231, x1: 231 }]);
    assert_eq!(at("EG48_1").spans, vec![Span { y: 959, x0: 298, x1: 298 }]);
    assert_eq!(at("STYLE_BDEG").tile_count(), 0);
    assert_eq!(at("SKIP_EG25_EG26_EG27_EG28_EG29_EG30_EG31_EG32_EG33_EG41").tile_count(), 0);
    assert_eq!(e.wall_tiles.len(), 5);
    assert_eq!(e.dcme_id.as_deref(), Some("B9D65552"));
    assert_eq!(e.regions_at(128, 42), vec![e.region_named("EG1_0").unwrap()]);
    assert!(e.regions_at(129, 42).is_empty());
    assert!(at("EG1_0").color.is_some());
}

#[test]
fn trench_has_only_dcme_chunks() {
    let e = Elvl::parse(TRENCH);
    assert!(e.regions.is_empty() && e.tiles.is_empty() && e.problems.is_empty());
    assert!(e.chunks.iter().all(|c| &c.kind == b"DCID" || &c.kind == b"DCWT"));
}

#[test]
fn rle_codes() {
    // 2 empty, 3 present, then fill the row with empties (1019 = 0x3FB: two-byte form 0x23 0xFA)
    let row = [0x01, 0x42, 0x23, 0xFA];
    // repeat that row 2 more times (0xC1), then 1020 empty rows (0x83 0xFB), then 1 empty row (0x80)
    let mut d = row.to_vec();
    d.extend([0xC1, 0xA3, 0xFB, 0x80]);
    let s = decode_rtil(&d).unwrap();
    assert_eq!(s, vec![
        Span { y: 0, x0: 2, x1: 4 }, Span { y: 1, x0: 2, x1: 4 }, Span { y: 2, x0: 2, x1: 4 },
    ]);
    assert!(decode_rtil(&[0xC0]).is_err(), "repeat on row 0");
    assert!(decode_rtil(&[0x5F, 0x7F, 0xFF]).is_err(), "runs past column 1023");
}

#[test]
fn region_flags_and_unknown_chunks_kept() {
    // Build an eLVL by hand: BM header (res1 = 6.. offset), "elvl", one REGN with
    // rNAM "A", rTIL (rect 10..=11 x 5..=5), rNAW, rNWP, rNRA, rNRW, rBSE, rNFL,
    // rAWP (x=-1, y=300, arena "duel" padded to 16), rPYC "print 1", rZZZ [1,2,3],
    // one ATTR "NAME=Test", one DCBM entry (slot 3, x 700, y 900), one unknown "XXXX".
    let e = Elvl::parse(&hand_made_lvl());
    let r = &e.regions[0];
    assert!(r.no_antiwarp && r.no_weapons && r.no_recv_antiwarp && r.no_recv_weapons && r.is_base && r.no_flag_drops);
    assert_eq!(r.autowarp, Some(AutoWarp { x: -1, y: 300, arena: Some("duel".into()) }));
    assert_eq!(r.code.as_deref(), Some("print 1"));
    assert_eq!(r.chunks.iter().filter(|c| &c.kind == b"rZZZ").count(), 1);
    assert_eq!(e.attrs, vec![("NAME".into(), "Test".into())]);
    assert_eq!(e.bookmarks, vec![Bookmark { slot: 3, x: 700, y: 900 }]);
    assert!(e.chunks.iter().any(|c| &c.kind == b"XXXX"));
}

#[test]
fn broken_sections_are_problems_not_panics() {
    // eLVL whose first chunk claims 10_000 bytes; a REGN whose rTIL is [0xC0]
    // Both: parse returns, problems non-empty, no panic.
}
```

`hand_made_lvl()` is a test helper in the same file that writes the bytes
with a small chunk writer (type, `u32` size, data, pad to 4).

- [ ] **Step 2: Run** `cargo test -p sim elvl` → FAIL (module missing).

- [ ] **Step 3: Implement `crates/sim/src/elvl.rs`**

Container (ASSS `mapdata.c` `load_from_file`): bytes start `BM`; `res1` =
`u32` at byte 6 is the eLVL offset; at it: `elvl`, `u32 totalsize`, `u32`
reserved; chunks from offset+12 to offset+totalsize: `[u8;4]` type, `u32`
size, data, then skip to the next multiple of 4 *relative to the chunk
data's start* (ASSS: `if size & 3 != 0 { skip 4 - (size & 3) }`). Stop
with a problem if a size runs past the section. If `res1 == 0`, or the
magic or length check fails: no eLVL (not a problem). Map chunks:
`ATTR` split at the first `=`; `REGN` sub-chunks read the same way;
`TSET` kept raw only; `TILE` data appended to `tiles`; `DCID` text;
`DCWT` 16 bytes (other sizes: problem, chunk kept raw); `DCTT` byte pairs;
`DCBM` per 4 bytes `b`: `slot = b[3]`, `x = b[0] + 256 * (b[1] % 16)`,
`y = b[1] / 16 + 16 * b[2]` (DCME `eLVLdata.cls`); `DCLV` names: read
DCME `classes/eLVLdata.cls` lines 263-330 in the owner's reference
folder (`$HOME/mnt/reference/drake continuum map editor (code)/`) for the
two layouts. Every map chunk also goes into `chunks` in file order.
Region sub-chunks: `rNAM` (text; a region without one is dropped, as
ASSS, and a problem noted), `rTIL` via `decode_rtil` (error → problem,
region kept with no tiles), `rCOL` first 3 bytes, the six empty flags,
`rAWP` (`i16 x`, `i16 y`, then up to 16 bytes of arena name to the first
NUL; empty name → `None`), `rPYC` text, anything else into `chunks`.

`decode_rtil` (ASSS `read_rle_tile_data`), returning spans sorted by
`(y, x0)`:

```text
cx = cy = 0; last_row_spans = []
while bytes remain:
    if cx > 1023 or cy > 1023: error
    b = next; op = b >> 6; n = (b & 31) + 1
    if b & 32: n = ((b & 31) << 8) + next + 1
    op 0: cx += n
    op 1: span (cy, cx, cx + n - 1) (error if it passes 1023); push; remember in last_row_spans for row cy; cx += n
    op 2: error if cx != 0; cy += n
    op 3: error if cx != 0 or cy == 0; copy row cy-1's spans to rows cy..cy+n; cy += n
    if cx == 1024: cx = 0; cy += 1
end: error unless cy == 1024 (ASSS's own check)
```

`regions_at` checks each region's `contains`; with under a few hundred
regions this is fast enough at the 1-second interval (Task 3). Tags in
Stage 2 use `Region::contains` directly.

- [ ] **Step 4: Run** `cargo test -p sim elvl` → PASS.

- [ ] **Step 5: Commit**

```bash
git add crates/sim/src/elvl.rs crates/sim/src/lib.rs testdata/bdeg testdata/README.md .github/workflows/ci.yml
git commit -m "sim: read eLVL map data (regions, DCME chunks)"
```

### Task 2: The map keeps its eLVL

**Files:**
- Modify: `crates/sim/src/map.rs` (`TileMap`, `empty`, `from_lvl`, tests)

**Interfaces:**
- Consumes: `elvl::Elvl::parse`, `Elvl.tiles`.
- Produces: `TileMap.elvl: std::sync::Arc<crate::elvl::Elvl>` (pub field; `empty()` gives `Arc::default()`); `TileMap::regions(&self) -> &[crate::elvl::Region]`.

- [ ] **Step 1: Failing tests** in `map.rs`:

```rust
#[test]
fn bdeg_map_keeps_its_regions_and_tiles() {
    let m = TileMap::from_lvl(include_bytes!("../../../testdata/bdeg/bdeg.lvl")).unwrap();
    assert_eq!(m.regions().len(), 98);
    assert_eq!(m.get(128, 42), TILE_SAFE);
}

#[test]
fn tile_chunk_tiles_join_the_map() {
    // hand-made lvl: eLVL with a TILE chunk holding one record (x 5, y 6, id 1); no body records
    let m = TileMap::from_lvl(&lvl_with_tile_chunk()).unwrap();
    assert_eq!(m.get(5, 6), 1);
}

#[test]
fn maps_without_regions_have_the_same_tiles() {
    for bytes in [&include_bytes!("../../../assets/maps/svs.lvl")[..], &include_bytes!("../../../assets/maps/trench.lvl")[..]] {
        let m = TileMap::from_lvl(bytes).unwrap();
        assert!(m.regions().is_empty());
        // tiles equal to a copy with the elvl field cleared
        let mut plain = m.clone();
        plain.elvl = Default::default();
        assert_eq!(m.to_lvl(), plain.to_lvl());
    }
}
```

(Reuse the hand-made writer from Task 1 by making it `#[cfg(test)] pub(crate) fn` in `elvl.rs`.)

- [ ] **Step 2: Run** `cargo test -p sim map` → FAIL.
- [ ] **Step 3: Implement**: in `from_lvl`, `let elvl = Elvl::parse(bytes);` then apply `elvl.tiles` records first with the same record code as the body (factor the per-record code into `fn place_record(&mut self, v: u32)`), then the body; store `elvl` in an `Arc`. `regions()` returns `&self.elvl.regions`.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS (every existing map test unchanged).
- [ ] **Step 5: Commit** `git commit -am "sim: maps keep their eLVL data and TILE chunk tiles"`

### Task 3: Region tracking, events and auto-warp

**Files:**
- Create: `crates/sim/src/region.rs`
- Modify: `crates/sim/src/lib.rs`, `crates/sim/src/world.rs` (struct, `new`, `step`, `remove_player`, `spectate`, `kill`, events), `crates/sim/src/settings.rs` (`ArenaSettings`)

**Interfaces:**
- Consumes: `TileMap::regions()`, `Elvl::regions_at`.
- Produces:
  - `ArenaSettings.region_check_interval: u32` = `Misc:RegionCheckInterval`, default 100 when missing, values below 1 read as 1; `svs()` = 100.
  - `region::PlayerRegions { inside: Vec<u16>, no_antiwarp: bool, no_weapons: bool, no_recv_antiwarp: bool, no_recv_weapons: [(u32, u32); 4] }` (`#[derive(Clone, Debug, Default, PartialEq, Eq)]`); `no_recv_weapons` holds the last four (start tick, end tick) stays in no-receive-weapons regions, `u32::MAX` end while inside; `fn shielded_at(&self, tick: u32) -> bool` (start <= tick < end in any entry).
  - `World.regions: Vec<region::PlayerRegions>` (index = player id; grown in `add_player`).
  - `Event::RegionEntered { player: u16, region: u16 }`, `Event::RegionLeft { player: u16, region: u16 }`, `Event::ArenaWarp { player: u16, arena: String, x: i16, y: i16 }` (x/y as in `rAWP`: negative = keep).
  - `World::update_regions(&mut self)` (private; called in `step` right after movement, step 1) and `World::clear_regions(&mut self, id: u16)` (pub(crate)).

- [ ] **Step 1: Failing tests** in `region.rs` (using `World` with `TileMap::empty()` whose `elvl` is replaced by an `Elvl { regions: vec![Region::rect(...)], ..Default::default() }`; helper `world_with(regions: Vec<Region>) -> World` with one Warbird on freq 0 placed by `warp_to_tile`):

```rust
#[test] fn entering_is_seen_only_on_the_interval() // region rect around (520,520); interval 100; warp the ship in at tick t where t % 100 == 1; no RegionEntered until the tick where tick % 100 == 0; then exactly one.
#[test] fn leaving_gives_region_left() // move the ship out; at the next check: RegionLeft once; inside empty.
#[test] fn dying_or_spectating_clears_regions() // kill() inside: RegionLeft at once, flags cleared; same for spectate(true) and remove_player.
#[test] fn autowarp_moves_the_ship() // rAWP x=100 y=-1 on rect; ship at (520,520) enters → Warped event, ship tile = (100, 520).
#[test] fn autowarp_off_the_map_is_clamped() // x=5000 → tile x 1023.
#[test] fn autowarp_to_an_arena_is_an_event() // arena Some("duel") → Event::ArenaWarp { arena: "duel", x, y } and no Warped.
#[test] fn interval_comes_from_misc() // Cfg "[Misc]\nRegionCheckInterval=10" → 10; missing → 100; 0 → 1.
```

- [ ] **Step 2: Run** `cargo test -p sim region` → FAIL.
- [ ] **Step 3: Implement.** `update_regions`: return unless `tick % interval == 0`. For each player that is `in_game`, alive, not `left`, not `spectating`: `regions_at(ship tile)`; diff against `inside` (sorted): emit `RegionLeft` for each gone, `RegionEntered` for each new (ascending region index); for each entered region with `autowarp`: an arena name → push `ArenaWarp`; else compute tile (negative axis = current tile; clamp 0..=1023) and `warp_to_tile(id, x, y, false)`. Then recompute the four effects as the OR over `inside` (for no-receive-weapons: open a span `(tick, u32::MAX)` on becoming shielded, close it with `tick` on stopping; ring of 4). `clear_regions` emits `RegionLeft` for every region in `inside`, clears flags and closes an open span; call it from `kill`, `spectate(_, true)`, `remove_player`. Default `World::regions` entries for new players.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS.
- [ ] **Step 5: Commit** `git commit -am "sim: region enter/leave events and auto-warp (ASSS game.c, autowarp.c)"`

### Task 4: Region effects on antiwarp and weapons

**Files:**
- Modify: `crates/sim/src/world.rs` (`antiwarped`, `fire` spawn call, `apply_damage`, `targets`), `crates/sim/src/weapon.rs` (`Weapon`, `Explosion`, `Target`, `spawn`, `make`, `explode`, `tick_weapon`, `repel`, tests' struct literals)

**Interfaces:**
- Consumes: `World.regions[i]` flags and `shielded_at`.
- Produces: `Weapon.harmless: bool`, `Weapon.fired_tick: u32`; `Explosion.harmless: bool`, `Explosion.fired_tick: u32`; `Target.shield: [(u32, u32); 4]`; `Weapons::spawn(.., harmless: bool, fired_tick: u32)` (two new trailing parameters). Shrapnel copies both from its bomb.

Rules (ASSS `game.c`, as the spec's "Details settled after the builder check"):
- **no antiwarp** (`rgnnoanti`): the ship keeps its antiwarp status and pays for it; in `antiwarped(i)` an enemy `p` whose `regions[p].no_antiwarp` is set doesn't count.
- **no receive antiwarp**: `antiwarped(i)` ignores enemies when `regions[i].no_recv_antiwarp` (the `fake_antiwarp_ticks` settle still applies).
- **no weapons**: a weapon spawned while `regions[i].no_weapons` is `harmless`: it flies, costs energy, times out and bursts on walls as usual, but never detects a ship (no hit, no prox arming), its repel pushes nothing, and its explosion damages nobody.
- **no receive weapons**: a weapon never detects, and its explosion never damages, a target whose `shield` covers the weapon's `fired_tick`.
- Client view: harmless weapons are drawn only for the player who fired them (Task 5).

- [ ] **Step 1: Failing tests** in `world.rs` tests (regions set as in Task 3's helper; two Warbirds, freq 0 and 1):

```rust
#[test] fn no_antiwarp_region_stops_nobody() // enemy with antiwarp on inside a no-antiwarp region, 10 px away: antiwarped(me) == false; outside it: true.
#[test] fn no_receive_antiwarp_lets_me_warp() // me inside rNRA, enemy antiwarp on near: antiwarped(me) == false; fake_antiwarp_ticks > 0 still blocks.
#[test] fn shots_from_no_weapons_region_cost_energy_and_never_hit() // enemy directly ahead; fire bullet inside rNWP: energy drops by the bullet cost, weapon.harmless, enemy energy unchanged after 100 ticks.
#[test] fn shot_fired_before_entering_still_hits() // enemy enters rNRW after the bullet was fired (fired_tick < shield start): hit lands.
#[test] fn shot_fired_while_shielded_never_hits_even_after_leaving() // bomb fired while target inside rNRW, target leaves before impact: no damage.
#[test] fn overlapping_regions_keep_the_other_effect() // two rects both rNWP, ship in both, leaves one: no_weapons still true.
#[test] fn deterministic_on_bdeg() // existing `deterministic` loop on bdeg.lvl map with region effects: two runs equal (ships, weapon count, events).
```

- [ ] **Step 2: Run** `cargo test -p sim` → FAIL.
- [ ] **Step 3: Implement** the rules above; `targets()` fills `shield` from `regions[i].no_recv_weapons`; `step` passes `self.regions[i].no_weapons` and `self.tick` to `spawn`; `tick_weapon` skips targets when `w.harmless || t.shielded(w.fired_tick)` (add `Target::shielded(&self, tick: u32) -> bool`); `repel` does nothing for a harmless repel and skips shielded targets; `apply_damage` returns early when `e.harmless` or the victim's shield covers `e.fired_tick`.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS (weapon tests updated only by adding the two fields to struct literals: `harmless: false, fired_tick: 0`).
- [ ] **Step 5: Commit** `git commit -am "sim: region effects on antiwarp and weapons, as ASSS"`

### Task 5: Client: log, developer overlay, cross-arena warp, harmless shots

**Files:**
- Modify: `crates/client/src/game.rs` (`run_tick` logs region events; map summary log when a `Game` is built: add `fn log_map(map: &TileMap, name: &str)` and call it from every constructor that sets the world map), `crates/client/src/main.rs` (`SSR_SHOW_REGIONS` overlay after `draw_tiles`; `ArenaWarp` handling), the weapon drawing code in `crates/client/src/combat.rs` (skip `harmless` weapons whose `owner` isn't the viewed player)

**Interfaces:**
- Consumes: `Event::RegionEntered/RegionLeft/ArenaWarp`, `Region.color`, `Region.spans`, `Weapon.harmless`, `Elvl::summary`.
- Produces: `fn region_log_line(game: &Game, e: &Event) -> Option<String>` in `game.rs` (testable); `Game::pending_arena_warp: Option<(String, i16, i16)>` for the local player.

Log text (exact):
- load: `map <name> eLVL: <Elvl::summary()>`, then one line per region: `region <name>: <tiles> tiles<flags>` where flags are ` base`, ` no-antiwarp`, ` no-weapons`, ` no-flag-drops`, ` no-recv-antiwarp`, ` no-recv-weapons`, ` autowarp <x>,<y>[ <arena>]`, ` code kept, not run`; then `map <name> eLVL problem: <text>` per problem.
- `region enter <player name> <region name> at <x>,<y>` / `region leave ...`; `region arena-warp <player> to <arena>`; ignored arena: `region arena-warp to <arena> ignored: no such arena in this zone`.

Behaviour:
- `ArenaWarp` for the local player in a zone of arenas whose `find_arena(name)` matches: same as `?go name` (`Screen::Joining(join::Join::local_arena(..))`), then, once in, `warp_to_tile(me, x, y, false)` for non-negative axes. Unknown arena or not a zone of arenas: logged, ignored. For a bot: `world.remove_player(id)` and the bot manager forgets it (use the existing call bots use when a lineup drops a bot), logged.
- `SSR_SHOW_REGIONS=1`: each region's spans as rectangles tinted with `color` (alpha 0.35; no colour → magenta), name text at its first span. Draw only spans on screen.

- [ ] **Step 1: Failing tests** in `game.rs` tests: `region_log_line` gives the exact enter/leave text for a game on `bdeg.lvl` (build with `Game::with(TileMap::from_lvl(BDEG), ..)`, push an `Event::RegionEntered` for region `EG1_0`); `log_map` lines for the hand-made map (factor the line builder as `fn map_log_lines(map, name) -> Vec<String>` and test it).
- [ ] **Step 2: Run** `cargo test -p client` → FAIL.
- [ ] **Step 3: Implement** the above.
- [ ] **Step 4: Run** `cargo test --workspace` → PASS. Then check by eye: `SSR_SHOW_REGIONS=1 SSR_ARENA_BUILDER=none,<settings>,<folder>/bdeg.lvl SSR_SCREENSHOT=/tmp/r.png,200 xvfb-run cargo run -p client` with the ship warped near (128,42) (`SSR_START` if it takes a tile) and look at `/tmp/r.png`: a tinted tile and the name `EG1_0`.
- [ ] **Step 5: Commit** `git commit -am "client: region log, developer overlay, arena warps, harmless shots"`

### Task 6: Docs

**Files:**
- Modify: `docs/DESIGN.md` (new section "Map regions (eLVL) (owner, 2026-12-10)" — what is read, the ASSS behaviours, `Misc:RegionCheckInterval`, `SSR_SHOW_REGIONS`; link the spec), `docs/PROGRESS.md` (session entry: Stage 1 done, Stage 2 next)

- [ ] **Step 1:** Write both sections (plain language; one paragraph each).
- [ ] **Step 2:** `cargo test --workspace` once more → PASS.
- [ ] **Step 3: Commit** `git commit -am "docs: map regions"`
