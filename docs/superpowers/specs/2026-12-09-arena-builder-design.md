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
- **First window** (owner's walkthrough, revised 2026-12-09): every
  choice is made **before** going in (owner: "once you have entered the
  arena builder, you have made the decision about the settings file").
  Columns, left to right:
  1. **Game modes**: the built-in and own modes (Game mode editor).
  2. **Settings files** for the chosen mode: **Compatible** and
     **Incompatible** (`conf\` sets plus the built-in SVS and Trench Wars
     settings, "(built in)"). Each incompatible file shows its reason
     ("FlagMode is 2, needs 0 (+2 more)") and **[ Create new compatible
     copy? ]**: type a name, Enter; the game copies the file and changes
     only the values that don't fit, to the nearest value the mode
     accepts, and says which ("Made tw vie: FlagMode 2 -> 0, MaxFlags 0
     -> 1, CarryFlags 0 -> 1"). The copy is a new set in `conf\` and
     appears under Compatible, chosen. Nothing is overwritten.
  3. **Map folders**: the subfolders of a `maps` folder next to the game
     (the owner makes these and drops `.lvl` files in them), plus
     "Built-in" (SVS and Trench Wars maps) so it works before any are
     added (Claude's call).
  4. **Maps**: the `.lvl` files of the chosen folder.
  ```
   GAME MODES          | SETTINGS FILES                  | MAP FOLDERS | MAPS
   Standard VIE flag < | Compatible                      | Built-in    | svs
   Warzone             |   SVS (built in)                | jav league  | trench
   VIE turf            |   pub                       <   |             |
   Trench Wars turf    | Incompatible                    |             |
                       |   tw   FlagMode is 2, needs 0   |             |
                       |        [Create new compatible copy?]
   [ Edit the arena settings of this map with this mode and settings file? ]
   [ Open/edit existing .arena pack ]
  ```
  Once a mode, a compatible settings file and a map are chosen, the
  button at the bottom lights up: "Edit the arena settings of this map
  with this mode and settings file?" with No (a step back) and Yes (go
  on). The window also has **"Open/edit existing .arena pack"** (owner),
  listing the packs in `arenas\`.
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
  - changing a value that changes the kind of flag game (`MaxFlags`,
    `CarryFlags` within the mode's limits) restarts the flag game, the
    mode and the scores, and says so on screen;
  - a mode's warp spot that isn't open space on this map is skipped and
    the Game mode page warns: "warp spot 285, 482 is inside a wall on
    this map" (Claude's call);
  - no bots and no target ships: the player flies alone (bots come
    later, owner).
- **The panel** (the settings editor's panel, shared; see Approaches)
  takes the F2 roster's place. Its section list:
  - **Game mode** page (first): the arena's mode (fixed: chosen before
    going in; to try another mode or settings file, go back out to the
    first window) and its flag values (`[Flag]`, `[Periodic]`), edited
    within the mode's limits so the settings can't stop fitting. There is
    no list of other settings files and no way to bring one in (owner:
    it would overwrite what you brought in). A reopened pack shows its own
    copy of the mode, "<name> (in this pack)".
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
- **Edits are optional** (owner): the arena settings are there to adjust
  if needed; often the chosen file already fits and the player only
  flies around, checks how the map feels with the mode running, and
  builds the pack.
- **Changes stay in the arena** (owner): the `conf\` file and the map the
  arena started from are never changed. Buttons:
  - **[ Build arena pack ]** (a new arena) / **[ Save pack ]** (an opened
    pack): asks for the arena's name when new; writes the pack.
  - **[ Save as new settings file ]** (owner, 2026-12-09): saves the
    arena's current settings as a new copy, under a name you type, **inside
    the `.arena` pack** (it becomes the pack's settings file). It never
    writes to `conf\` and never replaces any original file.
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
  grayed. To change ships, edit the `conf\` set in Ship settings and
  build the arena again. A direct way is for later (owner to decide).
- Changing the mode or the settings file from inside the builder (owner:
  those are decided before going in).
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
- The settings can't stop fitting inside the builder (flag values are
  held to the mode's limits), so a pack always fits its mode. A reopened
  pack whose settings don't fit its mode copy (made by hand) opens with
  the reason shown and Save refused until it fits (Claude's call).
- **Unreadable map files** (not a valid `.lvl`) are listed in red with the
  reason and can't be chosen; the same for a broken pack.
- **Session log**: builder opened; mode, settings, map or pack chosen;
  compatible copy made (values changed); pack built/saved (path,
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

## Revision: each editor lists only its own sections (owner, 2026-12-09)

"It would be confusing to have all the individual ship characteristic
lines showing... only show the actual pertinent lines on screen available
to edit." The arena builder lists only arena sections; the Ship settings
editor only ships, weapons and abilities (bricks included). Nothing is
shown grayed; search finds only what the editor edits.
