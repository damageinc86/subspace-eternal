# Base Duel and the Game mode builder — design

Owner: damageinc86, 2026-12-10. Branch: `game-mode-builder-base-duel`.

## Why

The owner wants the game to "know as much as possible under the hood", and
to bring in game modes the game has never had, built from what a map's
author placed in it. Legacy zones built complicated maps and modes on DCME
regions (named groups of tiles stored inside the `.lvl`); a mode such as
Base Duel only works with the region tiles of one specific map. So modes of
this sort are **built from a map** in a new **Game mode builder**, and the
saved mode belongs to that map: that is the only way to be sure a mode and
its map's region tiles match. Base Duel is the first; a TF2-style payload
mode reading track regions is a later example of the same pattern.

Locally there is no server, so the game itself must do everything ASSS and
its bots did (owner: "all code/functionality of asss and any other relevant
code/functionality ... built-in to the game"). Online play later reuses the
same rules code.

## Goals

1. **Stage 1 — map regions.** Read the whole eLVL section of a `.lvl` (as
   ASSS `mapdata.c` and DCME `eLVLdata.cls`), keep all of it, act on region
   settings as ASSS does (owner said yes, 2026-12-10), and tell game modes
   when a player enters or leaves a region.
2. **Stage 2 — Game mode builder and Base Duel rules.** A new Engineering
   station that scans a map for Base Duel warp-in/tag points and saves a
   Base Duel mode for that map; the Base Duel rules (`.startbd`, rounds,
   tags, wipes, matches) running in the builder, in arena packs and zones.
3. **Stage 3 — stats.** A stats recorder that tracks every player's play
   through a match, and a "Stats for last round" window (Base Duel only for
   now, built so other modes can use it).

Stages are built and tested in that order, on one branch.

## Non-goals

- Bots playing Base Duel (bots for pack arenas are still to come); bots
  already in an arena are left on their own frequencies and simply fly.
- Editing regions (the Map editor comes later).
- Running region script code (`rPYC`, ASSS Python): kept, logged "not run".
- An ASSS-style module system. Later and separate (owner, 2026-12-10): small
  add-ons a zone can switch on for its arenas (kill streak messages, extra
  announcements, flair).
- The payload mode, or any second built mode.
- Online/server work.

## Anti-goals

- Changing physics, or how any existing map, mode or zone plays. A map
  without regions plays exactly as today (tests must prove it).
- Showing regions to players (Continuum never drew them).
- Losing map data: every chunk, known or unknown, is kept.
- Stats printed into chat (owner: chat scrolls them away, even with Esc's
  long chat view).
- A built mode used with a map it wasn't scanned from.

# Stage 1: map regions (eLVL)

## What the file holds (facts from the references)

The eLVL section sits inside the tileset bitmap: the bitmap header's
reserved `u32` at byte 6 gives its offset. It starts `elvl`, `u32 total
size`, `u32 reserved`, then chunks: 4-byte type, `u32` size, data, padded
to 4 bytes.

| Chunk | Contents | What we do |
|---|---|---|
| `ATTR` | `KEY=value` text (NAME, VERSION, ZONE, MAPCREATOR, TILESETCREATOR, PROGRAM...) | keep as a list of pairs |
| `REGN` | a region: sub-chunks below | read and act on |
| `TSET` | a tileset | keep raw (ASSS drops it) |
| `TILE` | extra map tiles, the same 4-byte records as the map body | **add to the map's tiles** (ASSS `read_plain_tile_data` does) |
| `DCID` | DCME's map ID text | keep |
| `DCWT` | a 16-byte wall-tile set | keep (for the future Map editor) |
| `DCTT` | text tiles, byte pairs (char, tile) | keep |
| `DCBM` | bookmarks, 4 bytes each (up to 20) | keep |
| `DCLV` | LVZ file names linked to the map (two layouts, see DCME) | keep the names |
| anything else | — | keep raw |

Region sub-chunks:

| Sub-chunk | Meaning | Behaviour |
|---|---|---|
| `rNAM` | name (ASSS: regions without one are dropped; lookups ignore case) | — |
| `rTIL` | tiles, run-length coded (ASSS `read_rle_tile_data`, decoded and checked against `bdeg.lvl`) | — |
| `rCOL` | editor colour (3 bytes RGB) | developer view only |
| `rBSE` | "is a base" | kept, no effect (ASSS core never uses it) |
| `rNFL` | "no flag drops" | kept, no effect (as ASSS) |
| `rNAW` | no antiwarp | ship's antiwarp counts as off while inside (ASSS `game.c` strips `STATUS_ANTIWARP`) |
| `rNWP` | no weapons | weapons fired from inside are removed (ASSS sets `weapon.type = 0`) |
| `rNRA` | no receive antiwarp | others' antiwarp doesn't stop this ship's warps (`IsAntiwarped`) |
| `rNRW` | no receive weapons | this ship can't be hit by other players' weapons (ASSS never sends them) |
| `rAWP` | auto-warp: `i16 x, i16 y` tiles (negative = keep that coordinate), optional 16-byte arena name | on entering: warp to (x, y); with an arena name, go to that arena of the zone (`autowarp.c`) |
| `rPYC` | script code | kept, logged "not run" |
| unknown | — | kept raw |

ASSS checks regions every `Misc:RegionCheckInterval` ticks (default **100**,
one second), using the ship's tile at that moment; enter/exit and the
region effects change only at those checks. We do the same (default from
ASSS, as CLAUDE.md requires; an arena can set it lower).

## Where it lives (owner picked "in the game's core rules", 2026-12-10)

- **A — in `sim` (picked).** The map reader in `sim::map` learns the eLVL
  section; `sim::World` keeps each player's current set of regions, checks
  them on the interval, applies the effects in the same places antiwarp and
  firing already live, and emits `Event::RegionEntered` / `RegionLeft` (and
  `AutoWarped`, `ArenaWarp`) like `Event::FlagClaimed`. One set of rules,
  reused by the future server. Cost: must stay integer, deterministic and
  dependency-free, with tests.
- B — client only: quicker, but the server would need a second copy that
  could drift. Rejected.
- (A separate crate for parsing was considered; parsing needs no
  dependencies, so it stays in `sim`.)

## How it behaves

- Loading any map: eLVL read if present; a broken eLVL section is logged and
  skipped (map still loads, as ASSS warns and goes on). `TILE` tiles join the
  map.
- Every `RegionCheckInterval` ticks, for every ship in play (not
  spectators): find the regions containing its tile; compare with last time;
  emit `RegionLeft` then `RegionEntered` events; update the effect flags
  (no antiwarp, no weapons, no receive antiwarp, no receive weapons) from the
  union of the regions it's in. Leaving the game or dying clears the set
  (re-entering is detected at the next check).
- Auto-warp on entering: same-arena warp moves the ship (as other warps do:
  `Event::Warped`, warp sound/flash as today). Cross-arena: in a zone of
  several arenas, the local player goes to that arena (as `?go name`), then
  is placed at (x, y) when given; an arena name the zone doesn't have is
  logged and ignored.
- Game modes get the events through the existing mode runner (`modes`
  crate), by region name. Piece 2 will use them; this piece only delivers
  them and logs them.
- Session log lines: map's eLVL summary on load (counts by chunk type,
  region names with tile counts and settings, `rPYC` "kept, not run"),
  every enter/exit (player, region, tile), every effect applied, every
  auto-warp.
- Developer option `SSR_SHOW_REGIONS=1`: draws region tiles tinted with
  their `rCOL` colour, names at their top-left tile. Never shown otherwise.

## Tests (required)

- Reading `bdeg.lvl` (added to `testdata/`): 98 regions, names `EG1_0` ..
  `EG48_1` each one tile at the decoded spot (e.g. `EG1_0` = (128, 42),
  `EG48_1` = (298, 959)), `SKIP_...` and `STYLE_BDEG` empty, 5 `DCWT`,
  1 `DCID` = `B9D65552`.
- RLE decoder against hand-made rows (all code families, repeat-row codes).
- Each region setting: ship inside a no-antiwarp region can't antiwarp;
  no-weapons removes shots; no-receive-antiwarp lets the ship warp next to
  an enemy's antiwarp; no-receive-weapons stops hits; auto-warp moves the
  ship; checks happen only on the interval.
- A map without eLVL, and every existing map, give identical simulations
  before and after (determinism tests already in place keep passing).
- Round trip: unknown chunks survive being read and written.

## Details settled after the builder check (Claude's calls, following "default to the original")

- **No weapons / no antiwarp, as Continuum players saw them.** The firer
  still pays the energy and sees their own shots, but those shots can't hit
  anyone (each weapon carries a "harmless" mark; only the firer's view draws
  it). A ship in a no-antiwarp region still pays for antiwarp and its own
  display shows it on, but it stops nobody's warp.
- **No receive weapons is decided when a shot is fired**, as ASSS does: a
  weapon remembers the players who were inside such a region at that moment
  and never hits them (bombs, mines, bursts and shrapnel included). A shot
  fired before you entered still hits you inside.
- **Cross-arena auto-warp:** a bot that enters one leaves this arena
  (removed and logged; arenas you are not in aren't simulated locally). An
  arena name the zone doesn't have, or a map played outside a zone of
  several arenas: the whole warp is dropped and logged (ASSS would create
  that arena; we can't locally).
- **Round trip:** the `.lvl` bytes are kept as they are (packs already copy
  them unchanged); the test checks that every chunk, known or not, is kept
  in the parsed map. Writing eLVL belongs to the future Map editor.
- Context: `trench.lvl` and `editor-preview.lvl` already carry eLVL (only
  `DCID`/`DCWT`), so their play doesn't change. The "mode runner" today is
  `modes::turf::Runner`; region events are delivered through `world.events`
  as flag events are.

# Stage 2: Game mode builder and Base Duel

## Approach (owner picked A, 2026-12-10)

- **A — picked.** A new Engineering station, **Game mode builder**, that
  reuses the arena builder's loading screen and fly-around map; Base Duel
  rules as their own runner in the `modes` crate (as `modes::turf::Runner`
  runs Trench Wars), fed by stage 1's region events; stats as a separate
  recorder (stage 3).
- B — a "build from map" button in the Game mode editor: rejected; that
  editor is a list-and-text window, and the owner wants to fly the map after
  the scan.
- C — wait for an ASSS-style module system: rejected; it doesn't exist, and
  the owner wants modules only for small later add-ons.

## The builder (owner's flow, 2026-12-10)

1. Engineering → **Game mode builder** (its own line; Claude's call: just
   below Arena builder). The same loading screen as the arena builder.
2. The player arrives with their ship **in empty space**: nothing loaded
   yet (a map with no tiles).
3. A window (Claude's call on layout, as the arena builder's first window):
   pick a buildable mode kind — **Base Duel** (the only one for now) — then
   a map: "Built-in", then the folders of `maps\` and their `.lvl` files,
   as the arena builder lists them. Wheel scrolling in every list.
4. **[ Scan map ]**: a progress bar, "Scanning map region tiles for base
   duel warp-in/tag points", then the result: "48 bases found", the bases
   listed by number, and any warnings.
5. The map loads and the player flies in it, Base Duel rules running, as in
   the arena builder. `.startbd` works there, so the owner can test warps,
   tags and points.
6. **Save mode**: asks a name (default "Base Duel - <map name>"); writes a
   `.mode` file to `library/modes` (same naming rules as the Game mode
   editor: unique, no Windows device names). Exit asks about unsaved
   results as the arena builder does. Saved built modes show in the Game
   mode editor (description editable; rename/delete as other own modes).

```
┌ Game mode builder ─────────────────────────────────┐
│ Game mode:  Base Duel        Map: mapsddeg.lvl │
│ [ Scan map ]                                       │
│ Scanning map region tiles for base duel            │
│ warp-in/tag points   ████████░░░░  62%             │
│ 48 bases found: 1 2 3 ... 48                       │
│ [ Fly the map ]   [ Save mode ]   [ Exit ]         │
└────────────────────────────────────────────────────┘
```

### The scan (owner, 2026-12-10)

- Only one standard holds across Base Duel maps: region names ending in
  **`_0`** (freq 0) or **`_1`** (freq 1). Everything else is ignored
  (`SKIP_...`, `STYLE_BDEG` included; owner: some zones had commands
  using SKIP; we don't).
- The **number just before `_0`/`_1` is the base number** (`EG7_1` = base 7
  freq 1; another map's `2NR35_1` = base 35 freq 1). The text before the
  number is a prefix (`EG`, `2NR`). A base is the pair of regions with the
  same prefix and number.
- A base needs both halves; a lone half is a warning and left out. Two
  different bases with the same number (`EG7_0` and `XY7_0`) are a warning
  and both are left out (Claude's call: don't guess). A region with no
  tiles is a warning and left out. A name ending `_0`/`_1` with no number
  before it is ignored with a warning.
- A region of several tiles (Claude's call): touching any of its tiles is a
  tag; the warp-in lands on the region's tile nearest its middle (ties: top
  row first, then left).
- Bases are listed and stored by number, low to high. No bases found: the
  scan says so and the mode can't be saved.
- `bdeg.lvl` gives 48 bases (EG1..EG48), each a one-tile pad on a safe tile
  (171).
- The scan is quick; the progress bar fills over the regions (Claude's call:
  shown for at least half a second so it can be seen).

### The saved mode file

Claude's call on format, following existing `.mode` text:

```
name = Base Duel - bdeg
kind = base duel
map = bdeg.lvl
map size = 569164
map check = <CRC32 of the .lvl bytes>
base 1 = EG1 128 42 107 83
...
base 48 = EG48 231 959 298 959

[Details]
...
```

`base N = <prefix> x0 y0 x1 y1` gives each freq's warp-in tile (the tag
tiles come from the map's regions at play time, by name). `map check` ties
the mode to the exact map bytes. Default `[Details]` text describes the
rules below.

## Base Duel in the arena builder and zones

- The arena builder's first window: pick the mode, then a settings file
  (Base Duel needs no flag settings: **no compatibility checks** for this
  kind — `FlagMode` and the rest may be in the file; this mode never uses
  them, owner), then the map: **only the map it was scanned from** is
  offered (owner), found by file name in the map folders and confirmed by
  the size and check; if it isn't there, the picker says so.
- Packs keep their own copy of the mode and map as now; a pack, and a zone
  of several arenas, runs Base Duel as it does in the builder.
- If a pack's map doesn't match its built mode's check (hand-edited), the
  pack shows red with the reason, as other broken packs do.

## The rules (owner, 2026-12-10)

Teams are freq 0 and freq 1; other frequencies and spectators take no part.

1. **`.startbd`** typed in chat (any player locally; Claude's call) starts
   a match, when none is running. It needs at least one player on freq 0
   or freq 1 (Claude's call: one team alone is allowed, so a solo player
   can test tags). A 10-second countdown (the big countdown number, as the
   flag game's), then a random base is picked and each team is warped to its
   warp-in tile: freq 0 to `_0`, freq 1 to `_1`. Everyone on those teams
   is warped, wherever they are (dead players when they respawn: Claude's
   call, they respawn in the middle as normal).
2. **A round** runs until:
   - a **tag**: a player of one team touches the other team's tile in the
     current base (checked every tick, ship touching the tile as a flag
     touch is checked — not on the 1-second region interval, Claude's call,
     so flying straight across a one-tile pad still counts); or
   - a **wipe**: every player of a team is in a safe zone outside the base
     pads — in practice, back at the main spawn in the middle (owner's
     idea). A team with no players never wipes (Claude's call).
   The other team wins the round and gets a point.
3. **Round end**: the winner is announced (chat line and a big on-screen
   result) and stays readable for about 3 seconds (Claude's call on the
   length); then a 5-second countdown (owner); then a new random base is
   picked and each team is warped into it **from wherever they are** (owner:
   rounds run on their own, no `.startbd` between them).
4. **Match**: first to **5 points, winning by 2** (owner): 5-4 goes on,
   6-4 ends. The match winner is announced; then **everyone is warped back
   to the main spawn in the middle** to wait for the next `.startbd`. The
   score starts at 0-0 with the next match.
5. Random base (Claude's call): any found base except the one just played.
6. Screen: the score (freq 0 - freq 1) and the current base number at the
   top right while a match runs (Claude's call; placement near the flag
   timer). Sounds: countdown and goal sounds as the Trench Wars rounds use
   (Claude's call).
7. `.startbd` while a match runs: "A match is already running." Leaving
   the arena or the zone ends the match without a result.

Log lines: scan results, every `.startbd`, countdown, base picked, warp,
tag (who, which tile), wipe, round point, score, match end.

# Stage 3: stats

## Recording (owner: "keeping track of all data flowing through the game")

A recorder (Claude's call: in `modes`, fed by `world.events` and the
players' state every tick) keeps, per player, per round and per match:
safe touches (ST), kills (K), deaths (D), team kills (TK), best kill streak
(KS), number of kill streaks (KS#), kill streaks ended (KSE), rating (R),
kills per minute (KPM), time in play (with % of the match), damage given
(DG) and taken (DT), attaches (Att), attached-by (AtBy), repels (Rep) and
bursts (Brst) — the columns of the legacy readout the owner showed — with
team totals and the highlights list (highest rated, most kills, most
deaths, ... most field time). Players who left the fight or the arena are
marked (*S, *D), as legacy.

Definitions (owner and Claude, 2026-12-10):
- **Safe touch (ST)** = a tag: touching the other team's warp-in tile
  (owner: "called a safe touch because there are safe tiles there").
- **Kill streak** = 5 kills in a row without dying (owner agreed). KS = the
  best run of kills without dying; KS# = how many times the player reached 5;
  KSE = how many enemy streaks of 5+ the player ended by killing them.
- **Rating (R) = (kills - team kills) / (deaths + 1)**, two decimals. The
  owner doesn't know the legacy formula; Claude worked this one out from the
  screenshot, and it gives every number in it (MarvMaster (84-1)/(8+1) =
  9.22, Lilmarv (88-2)/(13+1) = 6.14, Marv5 (316-4)/(296+1) = 1.05, team
  rows too).
- **KPM** = kills / minutes in play (MarvMaster 84 / 24:16 = 3.46).

The owner's screenshot of the legacy readout is
`img/2026-12-10-legacy-match-readout.png`. Its highlights list, in order:
highest rated, most kills, most deaths, most team kills, best kill streak,
most kill streaks, most streaks ended, most safe touches, most damage
given, most damage taken, most attaches, most attached to, most repels
fired, most bursts fired, highest bounty, most field time. Its key: `*S` =
left the fight (Claude's call: went to spectator or off freq 0/1 during the
match), `*D` = left the arena; either counts as a loss.

## The window (owner, 2026-12-10)

- A **"Stats for last round"** button just **left of the energy bar**,
  mirroring "Game mode details" on its right; clicking it opens a window
  that stays until closed (Esc or the button), so chat can't push it away.
- Tabs: **Last round**, **This match** (running totals), **Last match**
  (the whole previous match, kept until the next one ends) (owner: toggle
  between current and last match).
- Each tab: winner team then loser team, a row per player and a team
  total row, then the highlights; columns as above. Wheel scrolls it.
- Shown in Base Duel only for now; the window and recorder take any mode's
  rounds so other modes can switch it on later.
- Until the first round ends the button says there are no stats yet.

## Details settled after the second builder check (Claude's calls)

- **Bots on freq 0 or 1 are team players**, as any player is in ASSS:
  warped, can tag, count toward wipes, appear in stats. They don't yet know
  Base Duel (bots for packs come later), so the owner tests alone or with
  bots on other frequencies.
- **Wipe**: every player of the team is either dead (waiting to respawn in
  the middle) or in a safe zone that is not part of any `_0`/`_1` region.
  So sitting on any base's pad never counts, and a team all killed at once is
  wiped at once.

## Tests for stages 2 and 3 (required)

- Scan of `bdeg.lvl`: 48 bases, numbers 1-48, base 1 = (128,42)/(107,83);
  a hand-made map with `2NR35_0/_1` gives base 35; lone halves, duplicate
  numbers, empty regions and no-number names give the warnings above.
- Mode file round trip (write, read, same bases); `map check` mismatch
  refused.
- Rules, driven through `sim::World` with scripted inputs: `.startbd`
  countdown then warp to the right tiles; a tag by flying across a one-tile
  pad at full speed scores; a wipe scores; 5-4 goes on, 6-4 ends; match end
  warps everyone to the middle; the next base differs from the last.
- Arena builder: a Base Duel mode skips compatibility checks and offers only
  its own map.
- Stats: kills, deaths, streaks, damage, attaches, repels, bursts counted
  from scripted fights; tabs keep last round / this match / last match.

## Left to the builder

Data structures (per-tile region lookup like ASSS's sparse table, or row
spans), event and field names, where the developer overlay is drawn, how the
mode runner hands events to modes, how `Misc:RegionCheckInterval` enters
the settings tables.

## Calls made by Claude (owner can overturn)

- Regions invisible to players; developer overlay only.
- `rPYC` kept, never run; `rBSE`/`rNFL` kept, no effect (matches ASSS).
- Region checks on ASSS's 1-second default interval.
- DESIGN.md gets a "Base Duel and the Game mode builder" section when
  building; PROGRESS.md at the end of each session.

# Change 2026-12-10 (owner, after trying the test build): three columns

Why: the builder flew every map with the built-in SVS settings, so on
`bdeg.lvl` the owner didn't spawn in the middle safe zone; his `bdeg.conf`
has the arena spawn settings for it.

- Choosing: the builder opens as a wide window with three columns, like the
  arena builder's first window: **left** game modes (Base Duel); **middle**
  settings folders, then that folder's `.conf` files ("Built-in" SVS and
  Trench Wars first, then the `conf\` folders); **right** maps folders, then
  that folder's maps. `[ Scan map ]` lights up when all three are chosen.
- Flying: the map loads with **the chosen settings file** in force. The
  window shrinks to the left panel (bases found, warnings,
  `[ Save mode as... ]`, `[ Exit ]`) plus `[ Change ]`, which reopens the
  three columns.
- `[ Save mode ]` is renamed **`[ Save mode as... ]`** (owner).
- The mode file stays tied only to its map; the settings file is not saved
  in it (the arena builder pairs a settings file with a mode for a pack).
  Approaches: only one sensible way (the arena builder's picker layout,
  reusing its settings list); building it as a new screen would duplicate
  the picker.

# Change 2026-12-10 (owner): no flags, no warping

- Base Duel ignores every flag setting of the settings file: no flag game,
  no turf flags (owner saw flags scattered on `bdeg.lvl`).
- The Warp key (Insert) is off in Base Duel: it would put a player in space
  outside every base (owner). The Warp prize's random warp is off too
  (Claude's call, same reason).

# Change 2026-12-10 (owner): wipe = the team is in its spawn area

On another Base Duel map, safe tiles around a warp-in pad made the game
think a team was wiped. A wipe is now: every player of the team dead or
inside the team's `[Spawn]` area of the settings file (`sim::spawn::spawn_area`,
read as start positions read it; one tile of slack). Only with no `[Spawn]`
area set does the old safe-tile rule apply.

# Change 2026-12-10: Base Duel HUD (owner)

- The 10-second and 5-second countdowns use the Trench Wars counter timer
  digits, in yellow, where the countdown is drawn now.
- The current round's running time shows under "Base N   a - b" (owner
  marked the spot in a screenshot).
- Winner announcements "Frequency # Wins the round!" / "Frequency # Wins the
  Match!", large, in the Raptor Hangar font (gold sheet supplied).
- "Stats for last round" becomes "Stats for last match"; its menu opens on
  Last match, then This match, then Last round.
- After a match is won the full match stats open by themselves for 5
  seconds, then go back into that menu.
