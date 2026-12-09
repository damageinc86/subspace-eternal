# Ship settings editor with a live arena — design

Owner: damageinc86. Written 2026-12-08 from a design conversation.
Branch: `ship-settings-live-arena`.

## Intent

Hangar → Engineering → **Ship settings editor** (today "Coming soon.")
lets a user open a settings file, change any value, and *feel* the change
at once: they fly the ship they are editing in a small walled arena, with
every ship of the file lined up as targets, and see how much damage their
guns, bombs and mines do. The settings files they make are the building
blocks of future arenas and zones (see "Where this is heading").

## Where this is heading (context, not built here)

- A **settings file** (`.conf`) holds ship settings *and* arena-wide
  settings (doors, prizes, flags, …). Files keep every section intact.
- A later **arena builder** will combine a map, a game mode and a
  settings file into `arenas\<arena name>\<name>.arena` (our own format).
- A **crate** (`.crate`) becomes a zone: it holds several arenas, each
  with its own map, settings, mode and bots, as one zone launched on a
  server has several arenas. (Today's crates hold one map + settings +
  mode + bots; they will be reworked when the arena builder comes.)

This editor must therefore read and write complete, self-contained
`.conf` files. It does not build `.arena` or `.crate` files.

**Order of work (owner, 2026-12-08):** this settings editor → the arena
builder (`.arena`: map + game mode + settings) → zone crates holding
several arenas → only then decide how arenas are played. Some people will
only ever play single-player and never take a crate to the (future)
server, so local zones with several arenas will need their own place in
the Zones list. The **built-in test zones (SVS, Trench) take no part in
any of this**: they never read `conf\` or edited sets.

## Goals

1. Open Engineering → Ship settings editor → choose a settings file →
   the game goes there through the **normal join/loading screen**
   (starfield, ship, percentage), as for any local zone; the editor is a
   special local zone.
2. In the zone, the **normal game screen** runs on a small walled preview
   map. The area where the F2 roster normally sits is replaced by a wider
   **settings panel** (look: owner's screenshot, in our menu theme).
3. The panel lists **every section and key in the file** — nothing more,
   nothing less — grouped and named in a friendly way, with the real key
   name always shown under the friendly name.
4. Clicking a ship section makes the user's ship **that ship**, entering
   with the normal blue spawn flash (`warp.bm2`), flown as in a live arena
   (guns, bombs, mines, items, abilities).
5. **Every ship defined in the file** stands along one wall facing the
   middle where the user spawns. Most older files have no `[Nightwasp]`
   section: then there is no Nightwasp target.
6. Changes are **live**: every edit applies at once to the user's ship,
   the target ships and the arena, using the file's values plus all
   unsaved edits. **Save** writes the file; **Revert** drops unsaved
   edits; leaving with unsaved edits asks first.
7. Targets mode switch, **Still / Return fire / Bots**, default **Still**
   (owner's choice): Still = targets never move or shoot; Return fire =
   they stay in place, turn to the user and use their guns; Bots = our
   existing bots fly and fight.
8. Each target shows its energy, and a **damage number** floats up from
   it when hit, so damage per shot/bomb is obvious.

## Non-goals

- Building `.arena` or `.crate` files, or the arena builder.
- Online play in the editor; multiplayer previews.
- A map editor (the preview map is a fixed file; see below).
- Changing how settings mean things (physics, damage formulas): the
  editor uses the game's existing rules exactly.

## Anti-goals (would make it a failure even if it "works")

- The preview behaving differently from real play (a separate or
  simplified copy of the game). The preview **is** the real game.
- Losing or rewriting parts of a file the editor doesn't understand:
  unknown sections and keys, ordering and comments must survive a save
  untouched apart from changed values.
- Physics changes. Top project rule: physics identical to
  SubSpace/Continuum.

## Files and folders

- Settings files live in **`conf\<folder>\<file>.conf`** next to the game
  (owner's choice). Proposed (owner may correct): one folder per settings
  set, e.g. `conf\svs\svs.conf`; the editor's file list shows the folders.
- Nothing is copied into `conf\` automatically. **New** starts a set from
  the built-in SVS or Trench settings (as templates) or from any set in
  `conf\`, so an empty `conf\` still has something to start from.
- Zones (including the built-in test zones) never read `conf\`; today's
  `library\ships\*.conf` and built-ins work as before. An edited set is
  used only in the editor's preview arena, and later in arenas built from
  it.
- One folder per set (`conf\<name>\<name>.conf`): builder's call, owner
  did not object.
- **Save as** (new folder name) as well as **Save**, so the originals can
  be kept.

## The settings panel

Look: owner's screenshot, in our menu theme (fonts, colours, frames of
the existing menus and Zone Admin).

- Left column: **Sections** with a search box ("Search parameters…")
  that filters by friendly name or key name; each entry shows a group
  label and the section name, with the number of keys, e.g.
  `Ships · Warbird (81)`, `Weapons · Bomb (12)`, `Arena · Door (2)`.
- Right column: the chosen section's keys under sub-headings (for ships:
  Movement, Energy, Weapons, Items, Abilities, …). Each row: **friendly
  name**, the **real key name** in small text underneath, a **slider**, a
  **number box** with up/down arrows, and the **unit** (raw, %, energy,
  ms, pixels, …).
- Top strip: file name, **Targets: Still / Return fire / Bots**,
  **Revert**, **Save**, **Save as**, **Exit**.
- Changed-but-unsaved values are marked (e.g. a dot or a different
  colour), with the saved value shown on hover.
- Keys and sections with no reference info still appear, by key name, with
  a plain number box (no slider), under their section; sections the game
  doesn't use (server-only, e.g. Latency, Routing, Security) are listed
  under a final "Server" group so the file is always shown whole.

### Reference table (friendly names, groups, units, ranges)

A table in the code, one entry per known key: section group, sub-heading,
friendly name, unit, slider range, short help. Sources: the owner's
screenshot (names may be improved where the key suggests a better one —
owner allowed this), `docs/SETTINGS.md` (ranges seen in 24 real zone
files), and the meanings the game already implements. Slider range: the
widest of the observed range and the file's own value; the number box
accepts any value the setting's type allows.

## The live arena

- **Map**: a small walled arena shipped as `assets/maps/editor-preview.lvl`
  (made by a script so it can be remade; the future map editor can open
  it). A few walls/pillars for bounces and cover; one wall where the
  targets line up, facing the user's spawn in the middle. No doors or
  flags needed in the map at first; arena-wide sections are still
  editable and saved.
- **Zone**: entered like any local zone (join screen). Not listed among
  normal zones and not reachable with `?go`.
- **User's ship**: the ship whose section is open; clicking another ship
  section respawns the user as that ship with the spawn flash. Opening a
  non-ship section keeps the current ship.
- **Targets**: one per ship section in the file, on an enemy frequency,
  in file order along the wall. They respawn at their own spot after the
  file's respawn delay. Still mode: no input at all. Return fire: turn to
  the user and fire guns. Bots: existing bot brains.
- **Live edits**: an edit changes the in-memory settings and applies them
  to the running arena immediately, the way `?set` does today
  (`Game::set_setting` → `World::apply_cfg`).
- **Keyboard**: flies the ship (normal bindings) except while a number box
  or the search box is being typed in. The mouse works the panel.
- The rest of the game screen (HUD, energy, items, radar, chat, sounds) is
  as normal. The arena view is narrower because the panel is wider than
  the roster.

## Approaches considered

1. **The editor is the normal game screen in a special preview zone**
   (chosen by the owner). Everything shown is the real game; live edits
   go into the running arena's settings. Cost: an "editor mode" in the
   main game screen and a narrower arena view.
2. A separate editor screen with its own copy of the game inside. Cleaner
   separation, but drawing, effects, HUD and sound would be rewired or
   duplicated, and the copy could drift from real play. Rejected.
3. Edit first, then launch a test game. Simplest, but not a live preview.
   Rejected.

## Constraints

- `sim` stays dependency-free and deterministic; editor code lives in the
  client. No physics changes.
- Every build's session log (see `docs/DESIGN.md`): log opening the
  editor, file opened/saved/reverted, each edit (section, key, old → new),
  target-mode changes, and errors reading/writing files.
- Owner is not a programmer: everything works from the hangar with the
  mouse/keys; no manual file setup.
- Windows and Linux builds (CI).

## Calls made while reviewing (builder's, owner may correct)

- **Choosing a file**: Engineering → Ship settings editor opens a small
  hangar window listing the folders in `conf\` (and **New**, which starts
  a set from the built-in SVS/Trench settings or an existing set, under a
  new folder name). Choosing one goes to the join
  screen.
- **Prizes and other arena-wide behaviour** run exactly as the file says
  (greens appear if the file's prize settings make them), since the
  preview is the real game. Edits to those sections apply live too.
- **Editing a ship you aren't flying** changes that ship's target at once
  (and your ship when you next pick it).
- **Bots mode → Still**: targets go back to their wall spots (respawn there
  with the flash). Bots use the "Normal" skill.
- **Number boxes** accept any value the setting's type allows (the game's
  own reading of that key decides: unsigned/signed 16-bit or 32-bit);
  out-of-range typing is clamped and logged.
- **Quitting the game or leaving the zone with unsaved edits** asks Save /
  Discard / Cancel.
- The editor zone uses the user's chosen ship graphics, sounds and
  keybindings like any zone.

## Left to the builder

- Panel widget code, exact layout sizes, colours within the menu theme.
- Exact preview map layout (within the above), and the script that makes
  it.
- How to keep unknown text intact on save (e.g. edit values in place in
  the original text rather than regenerating the file).
- Return-fire aiming details.
- Sub-heading assignment and friendly names for keys beyond the
  screenshot (owner to review the list).

## Owner answers (2026-12-08)

- Zones do not use edited sets; built-in test zones take no part.
- Roadmap order as above.
