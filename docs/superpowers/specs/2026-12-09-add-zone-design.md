# Add Zone (local zones of several arenas) — design

Owner: damageinc86, 2026-12-09. Follows the arena builder on the roadmap
("zone crates holding several arenas → then how arenas are played").

## Intent

Let a player put together their own local zone from arenas: one main
arena plus any number of subarenas, each either a built-in arena (SVS,
Trench Wars) or an `.arena` pack made in the arena builder. The result is
one self-contained `.crate` file that shows up at once under Local Zones;
inside the zone the Arenas menu lists its arenas and `?go` moves between
them, as in SubSpace/Continuum.

## Goals

- "Add Zone": clickable text to the right of the "Local Zones" line in
  the Zones menu (mouse only; it is not on any other line). It is for
  local zones only: online zones come later with a directory-server
  section and a "Download zones" button.
- The Add Zone window, in the arena builder first window's style (same
  theme, folders-then-items lists, mouse wheel on every list):
  - **Left column:** type the zone's name.
  - **Middle column, titled "Main arena":** the built-in arenas (SVS,
    Trench Wars: map, settings, game mode and their bots) and "Load .arena
    pack". Load .arena pack shows the folders in `arenas\` that hold packs;
    clicking a folder shows its packs; clicking a pack makes it the main
    arena. Exactly one main arena.
  - **Directly under the main arena part, "Select subarenas":** the same
    choices (built-ins and Load .arena pack, same folder → pack steps);
    each pick adds a subarena to the zone's list.
  - **At the bottom: "Export zone .crate file":** asks for a name, Enter
    accepts, the `.crate` is written and the zone appears in Local Zones
    straight away.
- Crates are **self-contained** (owner chose A): the file carries its own
  copy of every pack; built-in arenas are recorded by name only (every
  copy of the game has them). Changing or deleting the original packs
  never breaks an exported zone; to take in pack edits, export again.
- Inside the zone: the bar's **Arenas** item expands to list all the
  zone's arenas, the main arena at the top. Choosing one, or typing
  `?go <arena name>`, leaves the current arena and enters that one from a
  fresh start, as in Continuum. `?arena` lists them.
- Built-in arenas bring their bots (their deploy rules are built in);
  packs have no bots yet.

## Non-goals (now)

- Online zones, the directory server, Download zones.
- Bots in packs; saving bot lineups for arenas of these zones.
- Editing or deleting an exported zone from the game (export again under
  the same or another name instead).

## Anti-goals

- An exported zone that breaks when a pack is moved, renamed or deleted.
- Overwriting the original packs, or an existing crate, without asking.
- Old one-arena crates (SVS, Trench Wars, players' own) stopping working.

## Constraints

- `.arena` packs as the arena builder writes them (zip: `arena.txt`,
  settings, map, mode, `graphics/<pack>/`); read with the existing reader.
- Existing text crates (`name = / map = / ships = / mode = / bots =`,
  `[Lineup]`) keep loading unchanged.
- Each arena plays exactly as it does in the arena builder (mode active,
  every setting live); built-in arenas as they play today.
- CLAUDE.md: SubSpace/Continuum defaults, session log events for the new
  system, wheel scrolling on every list, plain-language messages.

## Approaches

- **A. Self-contained crate (chosen by the owner).** The crate is a zip
  holding a zone text file plus a copy of each pack. Shareable as one
  file; nothing outside can break it; pack edits need a re-export.
- B. Crate names the packs (links). Tiny, edits flow in, but moving or
  deleting a pack breaks the zone and sharing needs every pack too.

## Decided by the owner

Everything in Goals, Non-goals and Approaches above, plus: arena
switching keeps `?go arenaname` and adds the expanded Arenas list; the
main arena is first in that list.

## Calls made in writing this up (owner to check)

1. **Pack folders:** `arenas\` today holds one folder per pack
   (`arenas\X\X.arena`). The window lists every folder under `arenas\`
   holding at least one `.arena` file, and a folder shows all the
   `.arena` files in it, so both the builder's layout and folders the
   player fills with several packs work. Broken packs show in red with
   the reason and can't be picked (as in the builder).
2. **Arena names:** a pack's arena is named by its pack name; built-ins
   by "SVS" and "Trench Wars". Names must differ within a zone (a second
   pick of the same name is refused with a message); `?go` matches names
   ignoring case.
3. **Replace and remove (owner, 2026-12-09):** every filled arena line
   (the main arena and each subarena) shows two clickable texts at its
   right: "Replace arena" (pick another built-in or pack for that same
   line, keeping its place in the order) and "Remove arena" (empty the
   line). After removing the main arena, the normal main-arena choices
   work again; subarenas are added with "Select subarenas" as before.
4. **Export rules:** the name prompt starts with the zone's name; the
   file goes to `crates\<name>.crate`; if that file exists the game says
   so and asks for another name (no overwrite). The button is grayed
   until there is a zone name and a main arena.
5. **File layout:** the new `.crate` is a zip with `zone.txt` (`name`,
   `main`, one `subarena` line per subarena, in order; built-ins as
   `builtin:svs`) and `arenas/<name>.arena` for each pack. The game tells
   a zip crate from an old text crate by its first bytes.
6. **Entering an arena:** your current ship is kept (spectating if you
   were); the join screen shows as when entering a zone.
7. **The Arenas list counts:** as in Continuum, each arena shows how many
   players are in it: the one you're in counts you and its bots; the
   others show 0 (only your arena runs in single player).
8. **Zone Admin in these zones:** "save lineup with the zone" says it
   isn't available for zones of several arenas yet (bots later).
9. **After export** the window closes and the new zone is highlighted in
   Local Zones (enter it with a double click, as any zone).
10. **Built-in arenas' bots:** the built-in zone's bots and saved lineup,
    as entering that zone today gives (your own saved SVS lineup
    included).

## Left to the builder

Window sizes and column widths (fit the screen as the arena builder's
window does), code layout, test names, log wording.
