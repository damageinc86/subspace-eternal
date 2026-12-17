# Extended graphics live in the arena pack (design)

Owner: damageinc86, 2026-12-16. Replaces the "Extended graphics travel
with the game mode" rule of 2026-12-15 (DESIGN "Per-arena extended
graphics pilot").

## Intent

Extended graphics belong to one particular arena, so they live in that
arena's `.arena` pack. They should not pile up as extra game modes.
Today, saving assignments for a built-in mode (Warzone, VIE turf ...)
makes a copy of the mode named "<mode> - <map>" (then "... 2"), one more
game mode per graphics setup.

The owner's whole workflow becomes:

1. Ship settings editor: edit a settings file, overwrite it or save a new
   one.
2. Arena builder: edit the arena part of that settings file (overwrite or
   save a new one), then build the arena pack.
3. Arena Extended graphics editor: pick the pack, fly it, assign
   pictures, save them **into the pack**.

## Goals

- The Arena Extended graphics editor lists arena packs instead of game
  mode / settings / map columns.
- Assignments and their pictures are saved inside the pack and go
  wherever the pack goes: zones, zone crates (their copies are updated),
  the arena builder when the pack is opened.
- Testing works as it does now: fly the pack's arena with its mode
  running and its settings in force; every Assign/Clear shows at once.
- Base Duel works the same way: build its pack, then do its graphics in
  the graphics editor (`.startbd` works there as now).

## Non-goals

- The Game mode builder showing custom graphics. It tests the mode /
  settings file / map combination (and reads the settings file fresh, so
  an arena-builder overwrite such as `DoorMode=11` for bd2nr is in force);
  the owner doesn't need pictures there.
- Deleting the "<mode> - <map>" mode copies already made. They stay; the
  owner can delete them in the Game mode editor.
- Changing picture packs (`.digits.png` etc.) or the picture browser.

## Anti-goals

- Never create a game mode file from the graphics editor.
- Re-saving a game mode (Game mode builder "Save mode as" over a name,
  which updates every pack holding that mode) must never wipe or change a
  pack's graphics.
- Saving the pack's settings in the arena builder (Save pack, Save as new
  settings file, rename) must never drop the pack's graphics.
- No graphics already made may be lost (see "Old graphics").

## Approaches (owner chose A)

- **A. The graphics editor lists arena packs (chosen).** Same station in
  Engineering, simpler first window; graphics saved into the pack.
  Trade-off: the pack must be built before graphics.
- B. An [Extended graphics] button inside the arena builder; the separate
  editor goes. Fewer stations, but a crowded arena builder window and no
  "just do graphics" entry point. Not chosen.

## The design

### The first window

Engineering → **Arena Extended graphics editor** opens a window listing
the arena packs, grouped by folder as "Open/edit existing .arena pack"
groups them (`pack::folders`). Each row: the pack's name, and under it
its game mode, settings file and map, e.g.

```
redstar_pubtacular
   Warzone · redstar_warzone_flagging.conf · redstar.lvl
```

A pack that can't be read is listed in red with its problem and can't be
picked. The mouse wheel scrolls the list (owner rule). Nothing is
selected on opening (owner rule of 2026-12-15).

Picking a pack lights **[Edit Extended Graphics]**; clicking it (or
double-clicking the pack) starts the test arena at once with the picture
browser open, exactly as today: the pack's settings, map and mode, its
assignments shown. The browser's event list is the pack's mode's events
(as today's `graphic_slots` for that mode).

### Saving

Under the assignments, as today: **[ Clear All Assignments ]**, and
"Save assignments and return to main Arena Extended graphics editor
window? [Yes] [No]". Yes writes the assignments and the PNGs they use
into the pack (through `manage::save`, so its copies inside zone crates
change too) and returns to the pack list with "Saved the assignments into
<pack>." No keeps editing. Leaving with unsaved assignments asks first,
as today.

### Inside the pack

- A new file `graphics.txt` in the pack zip:
  `graphic <slot> = <folder>/<file>` per assignment, or one
  `graphic none = none` when everything was cleared (so a cleared set
  stays cleared). Same slot names and picture names as the mode lines.
- The pictures stay where they are now: `extended/<folder>/<file>`.
- `ArenaPack` gets `assignments: Option<Vec<(GraphicSlot, String)>>`
  (None: the pack has no `graphics.txt`).
- The pack's copy of its game mode is left alone; its own `graphic`
  lines are ignored once the pack has `graphics.txt`.

### Where the graphics are drawn

`Start` carries the pack's assignments. When an arena comes from a pack
(arena builder, zones, zone crates, the graphics editor), its graphics
are the pack's assignments with the pack's pictures. Otherwise (fresh
arenas, the Game mode builder) they come from the mode's `graphic` lines
as today, so nothing already made stops showing.

### Old graphics (none lost)

- **Old packs**: a pack without `graphics.txt` whose mode copy has
  `graphic` lines for the pack's map uses those as its assignments; the
  first save in the graphics editor writes `graphics.txt`.
- **Building a new pack** in the arena builder from a mode with `graphic`
  lines for that map (e.g. "Warzone - redstar") writes those into the new
  pack's `graphics.txt` with their pictures.
- Game mode files keep any `graphic` lines they have; nothing writes new
  ones.

### What goes away

- The graphics editor's game mode / settings / map columns, the "<mode> -
  <map>" copies, `save_assignments` writing mode files,
  `manage::update_mode_graphics`, and the linked-mode fill-in for Base
  Duel in the graphics editor (a pack already has its settings and map).
- DESIGN's "Extended graphics travel with the game mode" section is
  rewritten to this design.

### Session log

Events: "graphics editor: pack <name> chosen", "graphics editor saved N
assignments into pack <name> (M zone crate copies)", and a line when an
old pack's mode lines are used or carried into a new pack.

## Calls left to the builder (marked as Claude's)

- Exact layout of the pack list (one column, full window, like the arena
  picker's "Open/edit existing .arena pack" list), and where
  [Edit Extended Graphics] sits (bottom, as the Yes line of the arena
  builder's first window). Claude's call.
- When a pack's map isn't readable or its mode can't be parsed: listed in
  red, can't be picked. Claude's call.
- A `graphics.txt` line naming an event the pack's mode doesn't have (its
  mode was later re-saved as another kind) is not drawn, and is dropped
  the next time the pack's graphics are saved. Claude's call.
- Only packs in the arenas folders are listed; copies inside zone crates
  are updated through their pack, not edited on their own. Claude's call.
- Renaming or removing a pack ("Open/edit existing .arena pack") keeps or
  removes its graphics with it. Claude's call.
- Developer option for screenshots: `SSR_GRAPHICS_EDITOR=<pack name>`
  opens that pack with [Edit Extended Graphics] pressed. Claude's call.

## Testing

Tests first for: `graphics.txt` written/read (and the `none` line); pack
assignments winning over the mode's lines; old packs falling back to mode
lines; building a pack carrying the mode's lines; Save pack / Save as /
rename in the arena builder keeping assignments; Game mode builder
"Save mode as" over a name leaving pack graphics alone; graphics editor
saving into a pack and its zone crate copies, creating no mode file; the
pack list (readable, broken, wheel). Screenshots of the pack list and the
test arena at 1200x650 and 1920x1080.
