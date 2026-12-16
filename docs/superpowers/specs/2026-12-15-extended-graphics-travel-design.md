# Extended graphics that travel with the game mode (design)

Owner: damageinc86, 2026-12-15. Branch `extended-graphics-new-attempt`.

## Why

The owner assigns extended graphics (warp-in, countdowns, round results,
...) to a custom Base Duel mode in the Arena Extended graphics editor and
they work there. But the arena builder, an opened `.arena` pack, a zone
crate and real play show none of them. The point: set an arena's look
once, test it, and have it arrive intact in a zone crate, without losing
door or spawn edits made in another editor (and the other way round).

## How it works today (what changes)

- Assignments are kept in a side folder, `library\arena-graphics\<maps
  folder>\<map>.<slot>` (each file names a PNG under `extended graphics\`),
  keyed by map only (`mode_builder::graphic_choice_path`).
- Only the Game mode builder / graphics editor (`ModeBuilder`) loads and
  draws them (`has_graphic`, `draw_world_graphics`, `draw_graphic_*` called
  from `main.rs` through `mode_builder`). Packs, crates, the arena builder
  and zone play never see them.
- Every arena that is played or edited from a pack (arena builder, opened
  pack, zone crate) is made by `arena_builder::start_from_bytes` into a
  `Start`, then `Game::arena`. One loader, so one place to add graphics.

## Goals

1. **Assignments live in the game mode file.** For a Base Duel mode (its
   settings file and map are locked in) there is one set. For other modes
   a set is kept per map the mode is used on (see "Claude's calls").
2. **An arena pack carries them:** its copy of the mode holds the
   assignments, and the pack holds copies of the PNGs they use, so a zone
   crate built from the pack shows them on any PC.
3. **They are drawn wherever the arena is:** the arena builder's flying
   test (new or opened pack), zone crates in real play, and the two mode
   windows. Drawing moves out of `ModeBuilder` into a component the game
   owns, filled from the `Start`.
4. **New graphics editor flow (owner's words):**
   - **[Edit Extended Graphics]** at once enters the test arena (as "Enter
     arena to test graphics assignments? Yes" did); that question is
     removed.
   - Each assignment shows on screen at once (live refresh).
   - The window offers **[Clear All Assignments]** first, then below it
     "Save assignments and return to main Arena Extended graphics editor
     window? [Yes] [No]" (replacing [Back] and the old order).
   - **Yes** saves the assignments into the game mode file for that mode,
     settings file and map, updates every arena pack holding that mode
     (and their copies in zone crates, as the mode overwrite question
     already does), and returns to the main editor window.
5. **Edits in one editor never undo the other's.** Graphics are written
   into the mode (and the packs' mode copies) only; the packs' settings
   files are never touched by the graphics editor. The arena builder's
   settings edits (doors, spawns; saved to the pack and beside the
   original settings file) never touch the assignments.

6. **Building the final pack from the fork keeps everything (owner).**
   The owner's usual last step: pick the forked Base Duel mode in the
   arena builder and build the arena pack for a zone crate, with every
   earlier edit intact (graphics, map, and the door/spawn edits made in
   the arena builder). So when the arena builder saves a new settings
   file (Save arena specific changes to new settings file) for an arena
   whose mode is the owner's own Base Duel mode, the mode file's locked
   settings file (`settings folder` / `settings` lines) is changed to the
   new file, and packs holding that mode keep their own settings. The
   next pack built from the mode locks in the edited settings. Plain
   **Save pack** (no new settings file) changes only that pack.

7. **Opening an existing pack lists only its own game mode (owner,
   2026-12-15).** After "Open/edit existing .arena pack", the game modes
   column shows only the selected pack's mode, not the whole list: that
   window is for renaming, removing, or changing the pack's settings or
   map and saving it back to the same pack, not for building a new one.
   For a Base Duel pack its settings and map stay locked (as now).

## Non-goals

- Moving counters or graphics around the screen (owner: later).
- Editing graphics inside the arena builder (it shows them; the graphics
  editor changes them).
- Zone themes, ASSS-style modules.

## Anti-goals

- Losing assignments the owner already made in the side folder.
- An arena pack or crate that shows graphics only on the PC that made it.
- Any editor silently replacing a settings file or a built-in mode.

## Claude's calls (owner can correct)

- **[No]** to "Save assignments and return...": stay in the editing
  window, nothing saved, assignments still shown, so the owner can keep
  adjusting. Leaving the editor by [Exit] with unsaved assignments asks
  "Leave without saving these assignments? [Yes] [No]".
- **Built-in modes** (Trench Wars turf etc.) can't be changed: **Yes**
  saves the owner's own copy of the mode, named "<mode> - <map>", and
  says so.
- **Non-Base-Duel modes:** one set per map the mode is used on, not per
  settings file, so a settings fork made in the arena builder (doors,
  spawns) keeps its graphics. Base Duel is locked to one settings file
  and map anyway.
- **Existing side-folder assignments** (e.g. the owner's `bd2nr` work)
  are read as the starting assignments when that mode and map are opened
  in the editor, so nothing is lost; the first **Yes** writes them into
  the mode file. The side folder is no longer written.
- **The mode file format:** lines before `[Details]` such as
  `graphic warp-in = deva/deva base duel warp in.png` (Base Duel) and
  `graphic warp-in on bd/bdeg.lvl = ...` (other modes). PNG paths are
  relative to `extended graphics\`.
- **In a pack:** the PNGs go under `extended/<folder>/<file>` inside the
  `.arena` zip; a played pack uses its own copies, never the PC's folder.
- A missing PNG (deleted from `extended graphics\`) is skipped with a
  line in the session log and a note in the editor; the rest still work.

- **Built-in modes, after their copy is saved:** packs that already hold
  the built-in mode are left as they are (no graphics); the copy is a mode
  of its own, listed in the arena builder and the graphics editor, and
  packs built from it carry its graphics. Changing the copy's graphics
  later updates its packs as for any own mode.
- **Picture packs stay separate.** A mode's existing picture pack
  (`graphics = NAME`, e.g. Trench Wars counters) keeps working. Where an
  assigned extended graphic covers the same event, the assigned one shows
  and the pack's pictures for that event are hidden (as the editor
  already does today).
- **Maps are told apart by maps folder and file** (`bd/bdeg.lvl`), so two
  `bdeg.lvl` in different folders keep separate sets; the side-folder
  migration keeps that split.
- **A pack carries only the PNGs its own map's assignments use.** On Yes,
  each pack holding the mode gets the mode's new text and the PNGs for
  its map; a PNG missing on the PC is left as the pack already has it.

## Left to the builder

The component's name and shape, the parser details, how live refresh is
wired, and test layout. Tests first for: the mode file round trip, pack
round trip with PNGs, `start_from_bytes` → graphics present, the new
editor flow (enter arena at once, Yes/No, Clear All), pack/crate updates
on Yes, and migration from the side folder.
