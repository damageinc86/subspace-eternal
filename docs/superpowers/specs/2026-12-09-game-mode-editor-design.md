# Game mode editor (owner, 2026-12-09)

Branch: `game-mode-editor` (owner's name). Status: design, awaiting the
owner's approval.

## Why

The roadmap's next big piece is the arena builder: a `.arena` file pairs a
map, a settings set from `conf\` and a game mode (DESIGN "Ship settings
editor with a live arena", roadmap). Before that, the owner wants game
modes to be things a player can see, choose, copy and name for their own
arena, e.g. a mode called "VIE turf" that the arena builder later pairs
with a map that has turf flags, a turf-seeking bot set and any settings.

The owner's key idea (2026-12-09): a flag game mode is a **recipe**, not a
second copy of settings. The flag values stay in the `.conf`, exactly where
SubSpace/Continuum and ASSS keep them (`[Flag]`, `[Periodic]`). The mode
says which values a settings file needs to run that kind of game, and the
editor shows which settings files can run it and why the others can't.

## Goals

- Engineering gets **Game mode editor**, the line directly under
  "Ship/arena settings editor".
- A window in the Bot editor's style: the modes on the left, the chosen
  mode on the right.
- Built-in modes: Free play, Standard VIE flag game, Warzone, VIE turf,
  Trench Wars turf. The player can make new modes (copies of one of these),
  rename them, rewrite their description and delete them.
- For a mode, the right side lists **Compatible settings files** and
  **Incompatible settings files** from `conf\`, each incompatible one with
  a one-line reason (owner: "that is useful information").
- Each incompatible file offers **Create new compatible copy?**: type a
  name, Save; the copy appears under Compatible.
- Choosing a compatible file opens its flag-game values (the mode's slice
  of the `.conf`) for editing, held inside what the mode accepts, and
  saved into that same `.conf`.
- The settings editor grays out `[Flag]` and `[Periodic]` with
  "- edited in game mode editor".

## Non-goals (this branch)

- **Tightening a mode's rules** (e.g. "my VIE turf needs FlagReward >= 500").
  Owner: leave out. A player's mode follows its type's rules.
- **Modes without flags that need their own setup** (racing with start and
  finish lines, base duel, ...). Each is its own wizard and branch later.
  The window's right side is built per mode type so they can slot in.
- **The Arena settings editor**, renaming the settings editor back to
  "Ship settings" and graying out the other arena sections. That is the
  next branch (see the end of this document).
- Linking a mode to a map or a bot set, map checks (turf flags on the map),
  and the `.arena` file: the arena builder.
- Changing how a flag game plays. The sim already runs all three flag games
  from `[Flag]`; nothing about physics or flag rules changes.

## Anti-goals

- Two places holding flag values that can drift apart (the rejected
  "override" and "copy into the settings" approaches).
- A compatibility check so strict that tuning a value (reward 1000 -> 1500)
  makes a file incompatible.
- Breaking existing zones: the SVS and Trench Wars test zones, existing
  crates and `library/modes` files keep working unchanged.

## Approaches considered

- **A. The mode holds its own flag values and overrides the settings set**
  when an arena is built. Rejected: a second home for `[Flag]`, and the
  settings editor would have to hide values that no longer matter.
- **B. The mode is only a name, type and description.** Rejected: easy to
  pair a mode with a settings set that can't run it.
- **C. The mode copies its values into the settings set** at arena-build
  time. Rejected: duplicates drift.
- **Chosen (owner's refinement of A): mode as a recipe with compatibility
  lists.** Values live only in the `.conf`; a mode type knows what it
  needs; the editor checks, explains, makes compatible copies and edits the
  flag slice. Matches where the original games keep these settings.

## What "compatible" means (owner, 2026-12-09)

"This settings file COULD run properly with the values it has, whatever
those values are, if they are within the specifications of acceptable
values for that particular flag mode."

So a file is compatible with a mode when both hold:

1. **Every `[Flag]` and `[Periodic]` value in the file is a value the game
   can read**: a whole number inside what the game reads for that key
   (`ship_editor::info::value_limits`: 16-bit signed or unsigned, or 32-bit
   for wide keys). Claude's call while planning: the slider ranges in
   `info_table.rs` are only where the sliders stop (e.g. `RewardDelay`
   stops at 15000, 2.5 minutes), so using them would wrongly fail a file
   that pays turf points every 5 minutes.
2. **The mode type's requirements** (below) hold.

A setting the file lacks counts as the value the game would use: 0 for
`[Flag]` keys (as `sim::settings::ArenaFlags` reads them), `FlagReward`
5000, `[Periodic]` `RewardDelay` 0, `RewardPoints` 100, as the game reads
them today (DESIGN "Missing settings").

### Requirements per type

From ASSS `doc/flagstuff.txt` (subgame-era keys, which our game reads),
`py/fg_wz.py`, `py/fg_turf.py`, `scoring/periodic.c`, and the existing
`sim::flaggame`:

| Mode | Needs |
|---|---|
| Free play | nothing: every settings file is compatible |
| Standard VIE flag game | `FlagMode` = 0; `MaxFlags` >= 1; `CarryFlags` >= 1 (0 means flags can't be picked up) |
| Warzone | `FlagMode` = 1; `MaxFlags` >= 1; `CarryFlags` >= 1 |
| VIE turf | `FlagMode` = 2; `CarryFlags` = 0 (ASSS: "be sure to set CarryFlags=0" for turf); `[Periodic] RewardDelay` >= 1 (turf points switched on; Claude's call: points for owned flags are what make it VIE turf) |
| Trench Wars turf | `FlagMode` = 2; `CarryFlags` = 0 (rewards optional: its rounds are won by holding the flag room) |

**Every mode's panel shows all of `[Flag]` and `[Periodic]`** (Claude's
call, after the builder check): the settings editor grays both out, so
this panel must be able to reach every one of those keys, including
`[Periodic]` for carry and warzone games (the sim pays periodic points in
every flag mode) and the flagger keys of a turf file. Free play's panel
has no requirements beyond legal ranges, so any file, including one that
fits no flag mode or has an out-of-range value, can be opened under Free
play and fixed or zeroed there (owner: zero out the flag values and pick a
non-flag mode). An out-of-range value shows as it is in the file; the
first edit brings it inside the range.

Reasons shown for incompatible files are short and name the value, e.g.
"FlagMode is 2, needs 0", "MaxFlags is 0, needs 1 or more",
"FlagReward 70000 is more than the game can read (32767)", "turf rewards are off
(RewardDelay 0)". When several fail, the first is shown, then "(+2 more)".

Check against the built-in sets: `svs` (FlagMode 0, MaxFlags 16,
CarryFlags 1) is compatible with Standard VIE; `trench` (FlagMode 2,
CarryFlags 0, RewardDelay 15000) with VIE turf and Trench Wars turf. Tests
pin both.

## The window

```
 GAME MODES                 | Standard VIE flag game        (built in)
 Free play                  | Type: Carry all flags (FlagMode 0)
 Standard VIE flag game  <  | Collect every flag to win...
 Warzone                    |
 VIE turf                   | Compatible settings files
 Trench Wars turf           |   svs
 My VIE turf                |   my-test-set
 + New mode                 | Incompatible settings files
                            |   trench   FlagMode is 2, needs 0
                            |            [Create new compatible copy?]
```

- **Which files are listed** (Claude's call): the sets in `conf\<name>\`,
  as the settings editor lists them. The built-in SVS and Trench Wars
  settings are listed too, marked "(built in)": they can't be edited, so
  choosing one only offers "Create new compatible copy?" (named "Create a
  copy to edit?" when it is already compatible). `library/ships` (the
  zones' store) is not listed: zones never read `conf\` (DESIGN).
- Same look, font, colours and keys as the Bot editor (Tab between left
  and right, Up/Down, Enter, Esc back to the hangar, Del removes), plus
  mouse clicks on every line and button (as Zone Admin).
- **+ New mode**: choose which mode to start from (any built-in or own
  mode), type a name, Enter. It becomes a file in `library/modes` (the
  folder the library already reads), so crates can name it too.
- **Own modes**: rename (type over the name), edit the description, Del
  to delete (asks "Delete mode X?" Yes / No; if a crate in `crates\` names
  the mode, the question lists those crates and says they will stop
  working). Built-in modes are read-only apart from choosing them; the
  right side says "(built in)".
- **Which modes are "own"** (Claude's call): every file in
  `library/modes`, including ones that were there before this editor and
  ones that replace a built-in mode of the same file name. Deleting a
  replacing file brings the built-in mode back. The library loader records
  where each mode came from.
- **Create new compatible copy?** opens a small window: "Name of the new
  settings file:", a text box, **Save** and **Cancel**. The copy is the
  original `.conf` with only the failing values changed, each to the
  nearest value the mode accepts (e.g. FlagMode -> the mode's value,
  MaxFlags 0 -> 1, CarryFlags 0 -> 1, RewardDelay 0 -> 1). Every other
  line, comment and order stays (same rules as the settings editor's
  Save as). It is written to `conf\<name>\<name>.conf` and appears under
  Compatible, chosen.
- **Choosing a compatible file** shows its flag values under the lists (or
  in place of them, builder's call), with the settings editor's rows:
  friendly name with the real key under it, value, - / + and typing,
  units, unsaved changes marked, Save / Revert. Values stop at the edges
  the mode accepts, so a file can't turn incompatible from here. Settings
  the file lacks show dimmed as in the settings editor and are written on
  first edit. Save writes only edited values (`ship_editor::conf_doc`).
- Leaving with unsaved changes asks Save / Discard / Cancel, as the
  settings editor does.

## Mode files

The existing format (`modes::parse`) gains the new types:

- `kind = none | carry | warzone | turf flags | turf`
  - `none`: Free play (unchanged).
  - `carry`: Standard VIE flag game. New.
  - `warzone`: Warzone. New.
  - `turf flags`: VIE turf (static turf flags and periodic rewards, no
    rounds). New.
  - `turf`: Trench Wars turf rounds (unchanged; `TurfRules`).
- New built-in files: `assets/modes/vie-flags.mode`, `warzone.mode`,
  `vie-turf.mode`, each with a `[Details]` text (Claude drafts, owner
  reviews).
- The new kinds add **no rules at run time**: the sim already plays these
  games from `[Flag]`/`[Periodic]`. In a zone they behave like Free play
  plus their details text. `needs_flags()` stays true only for `turf`.
- An own mode copies its source's file, with the new `name` and its own
  `[Details]`. A copy of Trench Wars turf keeps the round values (hold
  time, warps...); editing those is not in this branch.
- **Renaming (owner, 2026-12-09)** changes `name =` and the file name
  (`library/modes/<new name>.mode`). Every crate in `crates\` whose
  `mode =` names the old file is updated to the new name at the same
  moment, changing only that line, so the player never sees a broken
  crate. (A crate names its mode by file name rather than holding a copy,
  so updating that line is all a crate needs.) The rename is refused, with
  a message, if a mode of the new file name already exists. The rename and
  each crate it updated go in the session log.

## Settings editor change

In the settings editor's panel, `[Flag]` and `[Periodic]` rows are gray,
can't be changed, and carry the line "- edited in game mode editor".
Search still finds them (gray). Nothing else in the settings editor
changes on this branch (brick settings stay editable there; owner,
2026-12-09: they are part of a ship's Brick item).

## `[Territory]` (Claude's call)

Old subgame settings files (both built-in sets) have a `[Territory]`
section. Nothing in the reference folder reads it (not ASSS, not
Gigamon's server, not the Continuum analysis), and our game doesn't
either, so there is no known behaviour to match. It stays where it is,
editable in the settings editor, and is decided with the arena section
list on the next branch.

## Session log

Log opening the editor, making / renaming / deleting a mode, making a
compatible copy (source, name, values changed) and saving flag values
(file, keys) (CLAUDE.md: add events for new systems).

## Left to the builder

- Code layout (likely `client/src/mode_editor.rs` next to `bot_editor.rs`,
  compatibility rules in `crates/modes` so the arena builder can reuse
  them).
- Whether the flag panel sits under the lists or replaces them while open.
- How to share the settings editor's row drawing and editing.
- Exact wording of the details texts and reasons (owner reviews).

## Next project (owner, 2026-12-09; separate branch, not built here)

Recorded so nothing is lost:

- The settings editor becomes **Ship settings**: only ship sections can be
  edited (plus the brick settings). Other sections are grayed out with
  "- edited in arena editor" or "- edited in game mode editor".
- **Arena settings editor** (new Engineering entry): choose a `.conf` (it
  highlights), then a folder of the maps folder in the next column, then a
  map in the column after. A button at the bottom lights up: "edit the
  arena settings of this map with selected ship settings file?" (No goes
  back a step, Yes goes on). The loading screen "transports" the player
  into that map with a settings panel in the ship settings editor's style
  showing only arena settings, to try them out in the map. Saves go to
  that `.conf`, or to a new copy ("fork") for another arena.
- When satisfied: **"link settings file to this arena (map)"**, then a
  window "do you want to link the current settings file to this arena
  (map)?" with No (step back) and Yes (the game records the link, our own
  behaviour). The same menu bar as the ship settings editor (change ship,
  or drop the task and go back to the hangar).
- That link is close to the planned `.arena` file (map + settings + mode);
  design the two together.
- Which sections go to which editor is a list to agree with the owner
  (judgement calls: `[Bullet]`, `[Bomb]`, `[Prize]`, `[PrizeWeight]`).

## Revision: modes only; compatibility moves to the arena builder (owner, 2026-12-09, later)

Owner's new idea: the Game mode editor is **strictly for designing game
modes**. Matching modes with settings files moves to an **arena builder**:
pick a settings file and a map, go into the map, and one panel holds the
arena settings, the game modes, compatible / incompatible settings files
with reasons, compatible copies and the flag values. When it all fits, the
builder makes the `.arena`, holding **its own copies** of the settings
file, the `.lvl` map and the mode file. The arena builder replaces the
separate "Arena settings editor" idea above. Owner chose to trim this
branch now.

Approaches: trim now (chosen) or leave everything in until the arena
builder moves it.

On this branch:
- The Game mode editor's right side keeps the mode's name ("built in" /
  "yours"), [ Delete mode ], its type and its description. The compatible
  and incompatible lists, "Create new compatible copy?" and the flag panel
  leave the window.
- The rules underneath stay, with their tests, for the arena builder:
  `modes::compat` (what each mode needs) and `mode_editor::compat`
  (problems, reasons, compatible copy, limits). The flag panel's editing
  code leaves with the window; the arena builder gets its own panel.
- **`[Flag]` and `[Periodic]` become editable again in the settings
  editor** (Claude's call): with the panel gone, graying them out would
  leave no place to edit them until the arena builder exists. The arena
  builder branch grays them out ("- edited in arena builder").
- DESIGN.md and PROGRESS.md say so.
