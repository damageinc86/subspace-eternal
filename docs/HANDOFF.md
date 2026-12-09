# Hand-off: starting the next feature

Written 2026-12-09, after the Ship/arena settings editor was merged into
`main` and the version was reset to 0.0.1. This is the current hand-off;
the older `HANDOFF-*.md` files describe earlier projects.

## Read first, in this order

1. `CLAUDE.md` – the owner's standing rules. The ones that matter most:
   - The owner is not a programmer: plain language, click-by-click steps.
   - Physics and behaviour match SubSpace/Continuum. Any difference you
     notice is raised in the owner's exact wording, and you wait for his
     answer.
   - New (2026-12-08): default to SubSpace/Continuum everywhere unless the
     owner chose to customise that one thing. A setting missing from a file
     takes the original's value: client settings are 0; server-side ones
     take ASSS's `cfghelp` "def:" value.
   - Every build writes a verbose session log to `logs/`; ask for it when
     troubleshooting.
2. `docs/DESIGN.md` – every decision. Newest relevant section: "Ship
   settings editor with a live arena (owner, 2026-12-08)" and the bullets
   under it (live edits, search, missing settings, brick modes, settings a
   file lacks).
3. The end of `docs/PROGRESS.md`.

## Where things stand

- `main` is at the version reset commit (e3041634). The automatic build
  passed on Windows and Linux. The download is named
  `subspace-reborn-v0.0.1-windows-x86_64`.
- Version: **0.0.1** (owner, 2026-12-09; "v0.0.01" can't be written in
  Cargo's format). The next release is 0.0.2: bump `version` in the root
  `Cargo.toml`. There are no GitHub releases on the repo right now; the
  owner has been downloading the build zips from the GitHub Actions run
  page (scroll to the bottom). The owner's PC has older game folders
  named up to v0.0.37. Each new folder gets `settings.cfg` copied from
  the newest older folder.
- `ship-settings-live-arena` is merged (deleted locally; still on GitHub,
  like older branches such as `video-freeze-issue-investigation-3`, which
  was merged as PR #8). Start new work from `main`.
- CI (`.github/workflows/ci.yml`) runs fmt, clippy `-D warnings` and all
  tests on Windows and Linux. It builds test zips only for `main` and the
  branches listed in that file. **Add a new feature branch to both `if:`
  lines** (the Windows and Linux packaging steps) so the owner gets test
  builds from it.
- Pull requests: GitHub's GraphQL API is blocked in these sessions, so
  `gh pr create` fails. Use
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=... -f base=main -f body=...`.
- Commits end with the attribution lines in the session's system reminder.

## The owner's PC (linked through the desktop app)

- Reference sources: `Documents\subspace-eternal\reference\`. In a linked
  session this is `$HOME/mnt/reference` in `device_bash`. Unzip into
  `$HOME/x` there and search. It holds:
  - ASSS: Grelminar's, plus jowie's fork.
  - Gigamon's C# SubspaceServer.
  - nullspace and zero: client rewrites built by studying Continuum.
  - SSCB/SSCC/SSCD and dotproduct.
  - mervbot-trench (a Trench Wars style bot).
  - `Continuum40-analysis` (strings and disassembly; facts only).
  - Maps and ship settings files.
- Licence: GPL code (ASSS) may be ported with its notices kept. Code with
  no licence is read for facts only.

## What the last sessions built (for context)

- Engineering → **Ship/arena settings editor**:
  - Settings sets live in `conf\<name>\<name>.conf`.
  - Opening a set loads a live preview arena (`assets/maps/editor-preview.lvl`,
    the owner's own map). The settings panel replaces the F2 roster.
  - Target ships stand along the top wall, with three modes: Still, Return
    fire and Bots. In Return fire and Bots, one random target at a time
    fights back.
  - The rest: search across all sections; dimmed settings the file lacks;
    prizes given when you edit prize-only settings; Esc + ship number
    selects that ship's section; an unsaved-changes window with Save,
    Save as, Discard and Cancel.
  - Code: `crates/client/src/ship_editor/`.
- Bricks now follow ASSS's `Brick:BrickMode`: VIE by default, or Ahead,
  Lateral, Cage. `CountBricksAsWalls` is supported. A missing `BrickSpan`
  is 10, a missing `BrickTime` is 6000, and a missing `Flag:FlagReward` is
  5000 (ASSS defaults).
- Freeze fix (PR #8): bot route searches had stalled the game. The
  verbose session log is in `crates/client/src/freeze_log.rs`.

## Open items and loose ends

- ASSS `Brick:AntibrickwarpDistance` isn't ported. It's off by default in
  ASSS.
- Spawn prizes (`InitialBounty`) follow nullspace/zero: a roll that lands
  on an item already at its maximum is used up. With the owner's Trench
  Wars file, about 88% of spawns get MultiFire. No reference guarantees
  100%.
- Bouncing bullets: the editor can't give this prize, because no setting
  belongs to it.

## The roadmap (owner's order)

1. ~~Ship/arena settings editor~~ (done).
2. **Arena builder.** `arenas\<name>\<name>.arena` = a map + a game mode +
   a settings set from `conf\`. Our future server will read it all.
3. **Zone crates** holding several `.arena` files (each zone has
   several arenas).
4. Then how arenas are played: local zones with several arenas in the
   Zones list for single-player, and later the server (Milestone 3).

Heads-up for step 2/3: a `.crate` format already exists
(`client/src/zonecrate.rs`, `crates/*.crate`; see DESIGN "library" and
"Crates"). It holds ONE map, ships, mode, bots and a lineup, which is
not the owner's planned "crate of several .arena files". Raise this with
the owner when designing.

The owner may pick a different feature for the next branch. Ask which
one, and use the brainstorming skill before building. The owner names
branches himself. He has also asked to review the whole branch himself
at the end, rather than have a review after each task.
