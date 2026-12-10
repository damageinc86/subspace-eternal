# Hand-off: starting the next feature

Written 2026-12-10, after the Game mode editor, Arena builder (#9) and Add
Zone (#10) work was merged into `main`. This is the current hand-off; the
older `HANDOFF-*.md` files describe earlier projects.

## Read first, in this order

1. `CLAUDE.md`: the owner's standing rules. The ones that matter most:
   - The owner (damageinc86) is not a programmer. Use plain language and
     click-by-click steps.
   - Physics and behaviour match SubSpace/Continuum. If you notice a
     difference, raise it in the owner's exact wording (it's in
     CLAUDE.md), then wait for his answer.
   - Default to SubSpace/Continuum everywhere unless the owner chose to
     customise that one thing.
   - Every build writes a verbose session log to `logs/`. Add events for
     new systems, and ask for the log when troubleshooting.
   - Every list in every menu moves with the mouse wheel. Give any new
     list wheel scrolling from the start.
2. `docs/DESIGN.md`: every decision. The newest sections are "Game mode
   editor", "Arena builder", "Turf flags and periodic rewards" (with the
   flag drop timer), "Add Zone and zones of several arenas", "Mouse wheel
   in every menu" and "Top-right display and the Game mode details
   button".
3. The end of `docs/PROGRESS.md`.
4. The design and plan documents in `docs/superpowers/specs/` and
   `docs/superpowers/plans/`, one pair per feature.

## Where things stand

- `main` is at **e5b8a39 "Add Zone (#10)"**. CI passed on Windows and
  Linux.
- Version **0.0.1**. Test downloads are named
  `subspace-eternal-v0.0.1-windows-x86_64`; they were called
  `subspace-reborn-...` until 2026-12-09. The program inside is still
  `subspace-reborn.exe`. Renaming it touches more places, so the owner
  hasn't decided on it.
- The owner downloads test builds from the GitHub Actions run page
  (scroll to **Artifacts**). For each build, send him the run link and
  the artifact name.
- The branches `game-mode-editor`, `arena-builder` and `add-zone` are
  merged. Start new work from `main`, on a new branch named by the owner.
- CI (`.github/workflows/ci.yml`) runs fmt, clippy `-D warnings` and all
  tests. It packages test zips only for `main` and the branches listed in
  the two `if:` lines. **Add each new feature branch to both lines**, or
  the owner gets no build.
- Pull requests: GraphQL is blocked, so `gh pr create` fails. Use
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=... -f base=main -F body=@file`,
  then merge with
  `gh api -X PUT repos/damageinc86/subspace-eternal/pulls/N/merge -f merge_method=squash`.
  Squash merges leave main with content the feature branches don't share
  in their history. Before opening the next PR from a branch that came
  off another branch, check whether main's tree equals one of your
  branch's commits. If it does, `git merge -s ours origin/main` is safe
  (that's how #10 went in).
- Workflow the owner has approved for features: brainstorm, then a
  design doc, then a plan, then "native" execution (you build every
  task, with tests first), then **one fresh reviewer on opus** for the
  whole branch, then fix Critical and Important findings and list the
  minors. The owner then usually asks for the minors too.
- Checking screens yourself: run `xvfb-run` with
  `SSR_SCREENSHOT=/path.png,<frames>`, plus developer options such as:
  - `SSR_SHIP=1`, `SSR_ZONE=n`, `SSR_MENU=arenas`, `SSR_HANGAR_BAR=1`
  - `SSR_CHAT="?go duel"`
  - `SSR_ADD_ZONE=1|demo`, `SSR_ARENA_PICKER=1`

## The owner's PC (linked through the desktop app)

- Reference sources are in `Documents\subspace-eternal\reference\`,
  which is `$HOME/mnt/reference` in `device_bash`. Earlier sessions
  unzipped them into `$HOME/x` on the PC: `asss_full`, `ns` (nullspace),
  `zero`. The folder holds:
  - ASSS (Grelminar's and jowie's fork)
  - Gigamon's C# SubspaceServer
  - SSCB/SSCC/SSCD and dotproduct
  - mervbot
  - `Continuum40-analysis` (strings and disassembly of Continuum 0.40,
    facts only)
  - graphics and sound packs, maps, ship settings
- Licence: GPL code (ASSS) may be ported with its notices. Code with no
  licence is read for facts only.

## What the last sessions built

- **Engineering menu**: Ship settings editor, Arena builder, Game mode
  editor, Bot editor, Map editor, and so on.
  - The Ship settings editor shows only ship, weapon and ability
    sections.
  - The arena builder shows only arena sections (Flag, Periodic, Prize
    and the like).
- **Game mode editor** (`client/src/mode_editor/`) designs `.mode` files
  only. The kinds are none, carry, warzone, turf flags and turf.
  Renaming a mode updates the zone crates that use it.
- **Arena builder** (`client/src/arena_builder/`):
  - The first window picks a game mode, settings file, map folder and
    map. Incompatible settings show the reason and offer "Create new
    compatible copy?".
  - You then fly the arena live, with the mode active.
  - "Build arena pack" writes `arenas\<name>\<name>.arena` (a zip with
    its own copies of the settings, map and mode). "Save as new settings
    file" saves inside the pack. Existing packs can be opened.
- **Add Zone** (`client/src/add_zone/`), opened from "Add Zone" beside
  "Local Zones" in the Zones menu:
  - Columns: zone name (with "Existing Zone Crate files" above it); main
    arena and subarenas (built-in svs/trench or packs); packs folder by
    folder.
  - Each arena has Replace and Remove.
  - "Export zone .crate file" writes a self-contained zip crate
    (`zonecrate::write_zone`) that holds its own pack copies. Old one-arena
    text crates still work.
  - "Redeploy" puts an existing zone back on the list.
  - "Remove Zone" (red, asks first) hides a zone you made, using
    `crates/removed.txt`; the file stays. The built-in zones can never be
    removed.
- **Inside a zone of several arenas**: the Arenas menu lists its arenas
  (main first, with player counts). `?go name` enters an arena, `?go` on
  its own goes to the main arena, and `?arena` lists them. Arena names are
  lowercase without spaces.
- **HUD**:
  - The flag drop timer shows top right, as in Continuum.
  - `disp.bm2` sits under the energy number, with LED frequency (blue),
    your flags and your team's flags (green) and bounty (red).
  - "Game mode details" sits just right of the energy bar.
  - The turf flag claim plays the flag sound.
- **Small things**:
  - The welcome message shows only in the built-in zones. Player zones
    stay silent until a welcome setting exists.
  - The hangar planet and nebula animations were slowed 15%.

## Open items and loose ends

- **Waiting on the owner:** should the arena builder also name packs
  lowercase without spaces? Right now only arena names inside zones
  follow that rule.
- **To look up in the references, then ask in the CLAUDE.md wording:**
  - what Continuum does when you `?go` to the arena you're already in
    (ours restarts it)
  - Continuum's arena-name limits (length, `#` private arenas)
- **Later, as the owner decided:**
  - King of the Hill (crowns, `[King]`, ASSS `koth.c`), either as a module
    a zone admin can run or as a standalone game mode with its own arena.
  - An ASSS-style module system on our server for any zone crate.
- **Left alone:** the spinning shield (`ssshield.bm2`). The owner saw it
  in some zones and not in others, tied to nothing.
- **Still to come:**
  - bots for pack arenas
  - saving bot lineups in zones of several arenas
  - a zone welcome-message setting
  - online zones (directory server section, "Download zones")
- **Older deferred minors from the arena builder branch:**
  - zip folder entries
  - an inflate size limit
  - the picture cache is keyed by name only
  - warp warnings aren't logged
  - slow folder scans
  - CRLF in `set_name`
  - the Game mode editor's 17+ modes overlapping its heading
  - details for broken modes
- From before: ASSS `Brick:AntibrickwarpDistance` isn't ported. Spawn
  prizes follow nullspace/zero rolls.

## The roadmap (owner's order)

1. ~~Ship/arena settings editor~~ (done).
2. ~~Arena builder~~ (done).
3. ~~Zone crates of several arenas (Add Zone)~~ (done).
4. Next: how arenas are played on our own server (Milestone 3): online
   zones, the directory server, and ASSS-style modules.

The owner may pick something else for the next branch. Ask which one,
and use the brainstorming skill before building.
