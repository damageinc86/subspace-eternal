# Arena builder (owner, 2026-12-09)

Branch: `arena-builder` (owner's name). Status: design, awaiting the
owner's approval. A builder check was done; its questions are answered
below (owner: modes run live) or marked as Claude's calls.

## Why

Roadmap step 2 (owner): an **arena** is a map + a settings file + a game
mode, packed as `arenas\<name>\<name>.arena`. Later steps put several
arenas into zone crates and decide how arenas are played. The owner wants
one place where an arena is put together and tried out live: pick the
settings and the map, go into the map, adjust the arena settings, choose
a game mode and make the settings fit it, then make the pack. The Game
mode editor is strictly for designing modes; matching modes with settings
happens here (owner, 2026-12-09). The arena builder replaces the earlier
"Arena settings editor" idea.

## Goals

- Engineering gets its own line, **Arena builder** (owner, 2026-12-09),
  placed **above Game mode editor**: Ship settings editor, Arena builder,
  Game mode editor, Bot editor, Map editor...
- **First window** (owner's walkthrough): three columns.
  1. **Settings files**: the sets in `conf\` and the built-in SVS and
     Trench Wars settings (marked "(built in)").
  2. **Map folders**: the subfolders of a `maps` folder next to the game
     (the owner makes these and drops `.lvl` files in them), plus
     "Built-in" (SVS and Trench Wars maps) so it works before any are
     added (Claude's call).
  3. **Maps**: the `.lvl` files of the chosen folder.
  Choosing one of each lights a button at the bottom: "Edit the arena
  settings of this map with selected ship settings file?" with No (a
  step back) and Yes (go on). The window also has **"Open/edit existing
  .arena pack"** (owner), listing the packs in `arenas\`.
- **Yes** goes through the normal loading screen into the chosen map
  ("transport"), with the chosen settings, on the real game screen, with
  the same menu bar as the settings editor (Ships, Arenas, Zones, To
  Hangar: change ship at any moment, or drop the task and go back).
- **It plays as the arena would on a live zone** (owner, 2026-12-09):
  "the user will be able to fly the arena as it would be played if it was
  live on a zone, so the game modes would need to be activated, and every
  setting present and active that was selected by the user, so the user
  can feel what the arena will feel like." So:
  - every setting of the arena's settings is in force, as in a zone
    (spawns, doors, prizes, flags, periodic points...), and edits apply
    at once as in the settings editor;
  - the chosen game mode runs, with its rules and its screen pictures
    (Trench Wars turf: rounds, countdown, hold timer, warps, timer
    pictures), as `Game::from_crate` runs a zone's mode;
  - changing the mode, or a value that changes the kind of flag game
    (`FlagMode`, `MaxFlags`, `CarryFlags`), restarts the flag game, the
    mode and the scores, and says so on screen;
  - a mode's warp spot that isn't open space on this map is skipped and
    the Game mode page warns: "warp spot 285, 482 is inside a wall on
    this map" (Claude's call);
  - no bots and no target ships: the player flies alone (bots come
    later, owner).
- **The panel** (the settings editor's panel, shared; see Approaches)
  takes the F2 roster's place. Its section list:
  - **Game mode** page (first): every mode with ✓ "these settings fit"
    or ✗ and the reason (`mode_editor::compat`). Choosing a mode makes
    it the arena's mode (Free play until one is chosen). For a ✗ mode,
    **[ Make these settings fit ]** changes only the failing values and
    says which (e.g. "FlagMode 0 -> 1"). The flag values (`[Flag]`,
    `[Periodic]`) are edited here, held inside the chosen mode's limits.
    **Other settings files that fit** lists the `conf\` sets (and
    built-ins) compatible with the chosen mode; **[ Use this settings
    file instead ]** replaces the arena's settings with a copy of it
    (asks first if there are unsaved changes).
  - **Arena settings**, grouped as the settings editor groups them:
    Arena (Spawn, Team, Kill, Radar, Message, Spectator, Custom, Cost),
    Physics (Door, Wormhole, Misc), Prizes (Prize, PrizeWeight),
    Objectives other than Flag/Periodic (Soccer, King, Territory),
    Server (Latency, PacketLoss, Routing, Security, Owner), and any
    unknown sections (Other).
  - Same rows, sliders, number boxes, search, dimmed missing settings,
    live edits and unsaved marks as the settings editor.
  - Ship, Weapons (Bullet, Bomb, Mine, Shrapnel, Burst) and Abilities
    (Toggle, Repel, Brick, Rocket) sections show grayed: "- edited in
    ship settings".
- **Changes stay in the arena** (owner): the `conf\` file and the map the
  arena started from are never changed. Buttons:
  - **[ Create .arena pack ]** (a new arena) / **[ Save pack ]** (an
    opened pack): asks for the arena's name when new; writes the pack.
  - **[ Save as new settings file ]**: writes the arena's current
    settings to `conf\<name>\<name>.conf` for reuse. Typing the name of
    an existing set (including the one the arena started from) asks
    "Replace <name>?" first; never without asking (Claude's call: with
    the arena sections grayed in Ship settings, this is how a set's arena
    values get changed).
  - **[ Revert ]**, **[ Exit ]** (unsaved changes: Save / Discard /
    Cancel, as the settings editor).
- **The pack** holds **its own copies** (owner) of the settings file, the
  `.lvl` map and the mode file. Opening a pack loads those copies; saving
  rewrites the pack. Renaming or deleting the originals never touches a
  pack.
  - If the mode shows a picture pack (`graphics = NAME`, e.g. Trench Wars'
    timer), the `.arena` carries a copy of those pictures too, so it is
    complete on its own (Claude's call).
  - A reopened pack keeps its own copy of the mode, listed on the Game
    mode page as "<name> (in this pack)", even if the original mode was
    changed, renamed or deleted since; choosing another mode replaces it
    (Claude's call).
- **Ship settings editor**: renamed "Ship settings editor" in Engineering
  (owner); the arena builder's sections show grayed there: "- edited in
  arena builder". Brick settings stay editable there (owner). Its preview
  arena and targets are unchanged.

## Non-goals (this branch)

- **Bots** in a pack: later; many bot sets are map-specific (owner).
- Zone crates of several arenas, playing an arena from the Zones list,
  and the server. (The built-in test zones take no part, as before.)
- Editing a pack's **ship** settings: the pack's ship sections are shown
  grayed. To change ships, "Save as new settings file", edit it in Ship
  settings, then "Use this settings file instead". (Claude's call; owner
  may want a direct way later.)
- Map editing, map pictures, game-mode rule editing.
- Checks that need the map and the mode together (e.g. a turf mode on a
  map with no flag tiles): noted for later; the turf check that zones
  already do (`zonecrate::check`) can be reused then.

## Anti-goals

- Changing the `conf\` file or the map the arena started from.
- Two different panels: Ship settings and the arena builder must look and
  behave the same.
- A pack that can be made with settings that don't fit its mode.
- Breaking the settings editor's existing behaviour (live edits, targets,
  prizes on edit, search, missing settings, unsaved window).

## Approaches (owner chose A)

- **A. One shared panel (chosen).** Pull the panel out of the settings
  editor into a shared piece; each editor says which sections are its own
  and adds its own pages (the arena builder: Game mode). One look, one
  place to fix; costs careful reshaping first, guarded by the existing
  tests.
- B. Arena builder as a mode of the settings editor: quickest, but the
  editor's ship-only parts (targets, prizes on edit) fill it with
  "if ship editor / else" branches.
- C. Copy the panel: fastest, leaves the settings editor alone, but two
  copies drift apart.

## Decided details

- **Files next to the game:** `maps\<folder>\*.lvl` (owner), `arenas\
  <name>\<name>.arena` (owner), `conf\` (existing).
- **Pack format (Claude's call):** one `.arena` file, a standard zip
  (readable with Windows' own zip support), holding:
  - `arena.txt`: `name = `, `settings = <file>.conf`, `map = <file>.lvl`,
    `mode = <file>.mode`, and where each came from (`from settings`,
    `from map`, `from mode`) for reference.
  - the three files, under their original file names;
  - `graphics/<pack>/...`: the mode's picture pack, when it has one.
  Nothing else in the folder. Writing goes to a temporary file first,
  then replaces the pack, so a failed save never leaves half a pack.
- **Names:** the same rules as settings sets (letters, digits, spaces,
  `-`, `_`; 1-40; case ignored when checking it's free).
- **Compatibility** is today's: Free play takes any file; Standard VIE
  `FlagMode` 0, `MaxFlags` >= 1, `CarryFlags` >= 1; Warzone the same with
  `FlagMode` 1; VIE turf `FlagMode` 2, `CarryFlags` 0, `[Periodic]
  RewardDelay` >= 1; Trench Wars turf `FlagMode` 2, `CarryFlags` 0; any
  value the game can read is acceptable (owner), read as the game reads
  it.
- **Create / Save pack is refused** while the settings don't fit the
  chosen mode, with the reason and a pointer to "Make these settings fit".
- **Unreadable map files** (not a valid `.lvl`) are listed in red with the
  reason and can't be chosen; the same for a broken pack.
- **Session log**: builder opened; settings/map/pack chosen; mode chosen;
  "make fit" (values changed); use-instead; pack created/saved (path,
  contents); save as new settings file.
- **Developer option** `SSR_ARENA_BUILDER=<conf name>,<maps folder>/<map>`
  starts inside the builder (screenshots); Claude's call.

## Left to the builder

- How the shared panel is cut out of `ship_editor` (keep `ShipEditor`'s
  public behaviour and tests).
- Zip reading/writing (the client already has `miniz_oxide`; a small
  hand-written zip, or the `zip` crate).
- Where the player spawns in a chosen map: the settings' `[Spawn]` as in
  a zone, falling back to the map's middle as zones do.
- How the arena's game is built: most likely the zone path
  (`Game::from_crate`'s pieces: map, settings, mode runner, pictures)
  without bots, plus the settings editor's live-edit hooks.
- Layout of the first window's three columns (the Bot editor's look).
