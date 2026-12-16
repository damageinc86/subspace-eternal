# Hand-off: Base Duel bot teams

Written 2026-12-15, right after **#18 (0cf31aa)** was squash-merged into
`main` (Hangar 18, extended graphics travelling with game modes, the
graphics editor's new flow, editor menu bars). This is the current
hand-off. The other `HANDOFF-*.md` files describe older projects; two of
them (`HANDOFF-zero-bot-port.md`, `HANDOFF-zero-bot-menus.md`) are the
history of the bot work this project builds on, so read them too.

## What the owner wants next (his words, 2026-12-15)

> "i'd like to begin a new chat about creating base duel bot teams using
> 'brains' replicated from existing open source code."

So: bots that play **Base Duel** in teams, with their thinking ("brains")
**translated from open-source bots**, the way the Trench Wars bots were
translated from plushmonkey's zero (see "What already exists" below). He
has not yet said which source, which ships, how many per team, or how a
user puts bots into a Base Duel arena. Those are the first questions (see
"Questions to settle with the owner").

Start with the brainstorming skill (the owner's approved workflow, below).
Do not start building before he approves a design.

## Read first, in this order

1. `CLAUDE.md`: the owner's standing rules. The ones that matter most:
   - The owner (damageinc86) is **not a programmer**. Plain language,
     click-by-click steps, no jargon in messages to him.
   - Physics and behaviour match SubSpace/Continuum. If you notice a
     difference, raise it in the owner's exact wording (it's in
     CLAUDE.md), then wait for his answer.
   - Every build writes a verbose session log to `logs/` next to the
     game. Ask for it when troubleshooting, and add log events for every
     new system (`crate::freeze_log::event`).
   - Every list in every menu scrolls with the mouse wheel.
   - Log each session at the end of `docs/PROGRESS.md`, and keep
     `docs/DESIGN.md` up to date.
   - `sim` stays dependency-free and deterministic. The `bots` crate
     depends only on `sim` and may use floats (allowed for the zero port).
2. `docs/DESIGN.md`, especially these sections:
   - "Trench Wars bots", "Zero bot port", "Zero bot menus" (how bots
     work today, and the faithful-translation rules the owner set).
   - "Map regions (eLVL)" and the Base Duel parts of "Per-arena extended
     graphics pilot" (how Base Duel works).
   - "Licence" (what may be copied).
3. `docs/HANDOFF-zero-bot-port.md` and `docs/HANDOFF-zero-bot-menus.md`:
   how the zero port was planned and done. The same approach is the
   natural template for Base Duel bots.
4. `docs/superpowers/specs/2026-12-10-base-duel-design.md` and
   `docs/superpowers/specs/2026-11-29-bots-stage1-design.md`.
5. The end of `docs/PROGRESS.md`.

## Where things stand

- `main` is at **0cf31aa** (#18). CI passed on Windows and Linux. The
  workspace has **957 tests**, all passing.
- Version **0.0.1**. Test downloads are named
  `subspace-eternal-v0.0.1-windows-x86_64`; the program inside is
  `subspace-reborn.exe`.
- **Delivering a test build:** push the branch, wait for CI, then send
  the owner the Actions run link and the artifact name. He downloads it
  from **Artifacts** at the bottom of the run page.
  - Link the run of the **push** event, not the pull_request one (the
    pull_request run has no artifacts; the owner hit this once). Find it:
    `gh api "repos/damageinc86/subspace-eternal/actions/runs?head_sha=$SHA" -q '.workflow_runs[] | select(.event=="push") | .id'`
- **CI** (`.github/workflows/ci.yml`) runs fmt, clippy `-D warnings` and
  all tests. It packages test zips only for `main` and the branches named
  in its two `if:` lines.
  - **Add your new branch's name to both lines** as your first commit, or
    the owner gets no build.
  - Those two lines conflict whenever two branches each add a name. Keep
    main's line and append your branch's name.
- **CI's clippy is newer than the local one** (static.rust-lang.org is
  blocked, so the local toolchain can't update). It has rejected:
  - `chunks_exact(N)` with a constant: use `as_chunks::<N>()`
  - `x % n == 0`: use `is_multiple_of`
  - `map_or(true, ..)`: use `is_none_or` (and `map_or(false, ..)`:
    `is_some_and` / `is_ok_and`)
  - `assert!` on a constant: use `const { assert!(..) }`
- **Pull requests:** GraphQL is blocked, so `gh pr create` fails. Use
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=<branch> -f base=main -F body=@file`.
  The owner **squash-merges on GitHub himself**: open the PR, check
  `gh api .../pulls/N -q .mergeable` is `true`, and give him the link.
- **Pushing:** `git -c push.negotiate=true push`.
- **The owner's approved workflow for features:**
  1. Brainstorm, then a design doc, then a plan (superpowers skills).
  2. "Native" execution: you build every task yourself, tests first.
  3. One fresh reviewer on **opus** checks the whole branch.
  4. Fix the Critical and Important findings (each with a test that
     failed first), and list the minors and your rulings for him.
- **Small corrections** go straight in: tests first, a screenshot check,
  push, and the run link.

## What already exists for bots

All in `crates/bots` (about 7,500 lines, plus 9,200 in `zero/`):

- **The zero port** (`crates/bots/src/zero/`): a file-by-file translation
  of plushmonkey's zero bot (https://github.com/plushmonkey/zero, commit
  **b3858f8**, MIT; notice in `THIRD_PARTY_NOTICES.md`; each file names
  its zero source).
  - Flying: `map.rs` (fit/cast rules), `regions.rs` (RegionRegistry),
    `path.rs` (NodeProcessor + Pathfinder), `steering.rs` (Steering +
    Actuator), `movement.rs` (GoTo/FollowPath with stuck recovery). One
    path graph per ship radius, shared by every bot.
  - Thinking: `behavior.rs` (zero's behaviour-tree engine and
    blackboard), `nodes.rs` (zero's nodes), `energy.rs`
    (HeuristicEnergyTracker).
  - Zone code: `trench.rs` (BuildFlagroom, BuildBase), `basing.rs`
    (BasingBehavior), `trench_other.rs` (solo, team, turret).
  - Commands: `commands.rs` (zero's CommandSystem: `!behavior`/`!b`,
    `!setfreq`, `!setship`, ...), answered by private message.
- **Older bots of our own** (not zero's): `PubFighter`, `Duelist`,
  `Turret` in `brain.rs`/`tree.rs`/`basing.rs`/`sector.rs`. The old trees
  in `basing.rs`/`sector.rs` stay only for their unit tests.
- **Behaviour list** offered in menus: `crates/bots/src/behaviours.rs`
  (`Behaviour` enum: PubFighter, Duelist, Turret, BaseSpider/Shark/
  Terrier/Javelin, ZeroSolo, ZeroTurret).
- **Running bots:** `bots::runner::Runner` (on `Game.bots` in
  `crates/client/src/game.rs`) runs a `bots::lineup::Lineup`: which bots,
  ship, frequency, behaviour, and how they arrive (`dispersal`).
- **Deploying bots today:** the Zone Admin section of Settings
  (`crates/client/src/zone_admin.rs`; keyboard-driven) edits a zone's
  lineup, saved in the zone crate's `[Lineup]` section
  (`crates/client/src/zonecrate.rs`). Bot sets: `bots::set`; the bot
  editor: `crates/client/src/bot_editor.rs`.
- **Not yet:** bots in **Base Duel** at all, and bots in **arena pack**
  arenas or the builders' test arenas (`Game::arena` starts with no
  lineup; "bots for pack arenas" is an open item). Check `Game::arena`
  and how a zone crate's arenas get their lineup before designing how a
  user adds Base Duel bots.

## What already exists for Base Duel (all on main)

- **Map regions** (`sim::elvl`, `sim::region`): DCME/eLVL regions are
  read and acted on as ASSS does. A Base Duel map marks each base with
  one-tile regions `<base>_0` / `<base>_1` (each team's warp-in tile);
  the owner's test map `testdata/bdeg/bdeg.lvl` has 48 bases
  (`EG1_0` .. `EG48_1`) plus `SKIP_...` and `STYLE_BDEG` regions.
- **The scan** (`modes::bdscan`): finds every base and both warp-in tiles
  (`modes::baseduel::Base { number, prefix, warp: [(x, y); 2] }`).
- **Rules** (`modes/src/baseduel.rs`, `duel.rs`, `runner.rs`):
  - `.startbd` starts a match: a 10-second countdown, then a random base,
    both teams warped in (freq 0 to its tile, freq 1 to its tile).
  - A round is won by touching the other team's warp-in tile, or when
    the other team is wiped (everyone dead or inside their spawn area).
  - 5 seconds between rounds; each round goes to a new base.
  - A match is first to 5, ahead by 2. Afterwards everyone goes back to
    the middle. Flags are ignored; warping (Insert, Warp prize) is off.
  - Stats (`modes::stats`, `client/src/stats_window.rs`).
- **Game mode builder / Arena Extended graphics editor / Arena builder**
  (`client/src/mode_builder/`, `client/src/arena_builder/`): a Base Duel
  mode is saved linked to one settings file and one map (lines
  `settings folder =`, `settings =`, `map folder =`, `map =`, and the
  scanned `base N = ...` lines). Extended graphics are `graphic ...`
  lines in the mode file and travel with arena packs and zone crates.
- **Editor menu bars** show only Ships and To Hangar (owner): Arenas,
  Zones and Options are for the hangar and zones.

## Open-source "brains" for Base Duel (found 2026-12-15)

### 1. zero (plushmonkey) — MIT, already the project's bot base

A newer copy is in the owner's reference folder as `zero-master.zip`
(June 2026); the repo's `b3858f8` is what we ported. zero has Base Duel
code in its **Devastation** zone controller:

- `zero/zones/devastation/Devastation.cpp`: picks behaviours by arena
  name: `bd` and `bdd` → `BaseduelDevastation`, **`bdeg` →
  `BaseduelExtremeGames`** (the owner's test map is `bdeg`), `egpub` →
  Extreme Games public. Both base-duel types load a `BaseManager` and the
  behaviours `center` and `test` (default `center`), then rebuild the
  region registry.
- `zones/devastation/BaseManager.{h,cpp}` (~170 lines): finds each base's
  two spawn points from map regions, and tracks the current base (on
  teleport, attach, ship/freq change).
- `zones/devastation/base/TestBehavior.cpp` (158 lines): trees by
  **combat role**: `CreateRusherTree`, `CreateAnchorTree`.
- `zones/devastation/nodes/`: `CombatRoleNode.h` (Rusher/Anchor role on
  the blackboard), `GetSpawnNode.h`, `GetAttachTargetNode.h`,
  `BounceShotQueryNode.h`.
- `zones/devastation/center/CenterBehavior.cpp`: fighting in the middle
  between rounds.
- `zones/extremegames/` (~2,000 lines): `ExtremeGames.{h,cpp}`
  (`CreateBases`, `BaseState` per base and player), `BaseBehavior.cpp`
  (844 lines) and `nodes/BaseNode.h` (460 lines): Extreme Games base
  play, probably the most complete base-fighting brain in zero.
- It also uses SVS nodes: `zones/svs/nodes/BurstAreaQueryNode.h`,
  `IncomingDamageQueryNode.h`.
- Read zero's base-duel code as **early or in progress** ("TestBehavior"
  is its name). Compare it with Marvin's before choosing.

Clone it with `git clone --filter=blob:none https://github.com/plushmonkey/zero`
(that works from the cloud workspace), and check out `b3858f8` to match
our port, or compare it with `zero-master.zip`.

### 2. Marvin (`baked-cake-marv-master.zip` in the reference folder)

"My-Marvin", a fork of Marvin, an injection bot for Continuum (it runs
inside the real client and presses keys). It has the most developed
Devastation base-duel play found so far:

- `Marvin/zones/Devastation/Devastation.cpp` (1,065 lines): the
  Devastation behaviour tree: anchor and rusher roles
  (`IsAnchorNode`, `AnchorBasePathNode`, `RusherBasePathNode`), finding
  enemies in base or centre, patrolling a base, moving to the enemy,
  bouncing shots, burst/repel use, attaching, warping, mine sweeping,
  an influence map of enemy weapons (`CastWeaponInfluenceNode`).
- `Marvin/zones/Devastation/BaseDuel.{h,cpp}` (17 KB): a **referee**
  bot for base duel (`StartBDNode`, `PauseBDNode`, `EndBDNode`,
  `RunBDNode` with scores, `BDWarpTeamNode` warps teams between base and
  centre). Our game already referees Base Duel itself, so this is for
  facts (rules, messages), not for the player bots.
- `BaseDuelWarpCoords.{h,cpp}`: reads base safe tiles from map regions.
- `BasePaths.cpp`: paths through a base (entrance to the far end), used
  by the anchor/rusher trees.
- Commands: `commands/BaseDuelCommands.h` (`!bdstart`, `!bdstop`,
  `!bdhold`, `!bdresume`, `!bdpublic`, `!bdprivate`, `!swarm on|off`,
  `!lagattach on|off`, `!anchordistance`), `CombatRoleCommands.h`
  (`!anchor`/`!a`, `!rush`/`!r`, `!nerf`, `!normal`).
- Marvin looks like a close relative of zero (it has the same parts:
  `path/Pathfinder.cpp`, `path/NodeProcessor.cpp`, `RegionRegistry.cpp`,
  `Steering.cpp`, a behaviour engine and blackboard; Marvin is believed
  to have been started by plushmonkey too, but that isn't confirmed:
  check). If so, its trees may map onto our zero port with little new
  framework.
- **Licence: the zip has no licence file.** Under the project's rules
  that means **facts only**: no copying of code, until a licence is
  found. Check the upstream repositories (the original Marvin by
  plushmonkey, and the "My-Marvin" fork) for a licence, and tell the
  owner what you find before translating any of it.

### 3. Others in the reference folder (facts only unless a licence says otherwise)

- `Subspace-MERVBot20-main` and `mervbot-trench.zip`: MERVBot and a
  Trench Wars turf plugin (already used for turf facts).
- `Catid_bots_dir_server_etc.zip` holds a `duel.zip` (a duel plugin,
  1-vs-1 most likely; check).
- `SubspaceServer-Gigamon.zip`: `Zone/arenas/duel/arena.conf` and
  `conf/svs-league/ship-items-dueling` (server-side duel settings).
- `Graphics.zip`: `zones/SSCJ Devastation/bd.lvl`, `bd_safes.lvz`,
  `duel.lvl`: **Devastation's real base duel map** (worth testing bots
  on, besides `bdeg`).

## The owner's PC (linked through the desktop app)

- Reference sources: `C:\Users\Launchbox-PC\Documents\subspace-eternal\reference\`
  (`$HOME/mnt/reference` in `device_bash`). Read zips there with
  `unzip -l` / `unzip -p`; copy what you need into the workspace with
  `device_stage_files` instead of asking the owner to upload.
- Also connected (read-only): `...\subspace-eternal\possible artwork and elements`.
- The folder the game runs from (with `logs/`) is **not** connected. To
  read a session log, ask the owner to send it, or to connect that
  folder.
- Licence rules (DESIGN "Licence"): the project is AGPL-3.0-or-later;
  GPL-2.0-or-later code (ASSS) and MIT code (zero) may be ported with
  their notices; code with no licence is read for facts only. Licensed
  art (Pixel Space) lives only in the private repo
  `damageinc86/subspace-eternal-artwork-assets`, never in this one.

## Questions to settle with the owner (brainstorm)

Ask one at a time, in plain words, and say why each matters:

1. **Which brain?** zero's base-duel/Extreme Games code (MIT, fits our
   port) or Marvin's Devastation trees (more complete, but no licence
   found yet: facts only until one is). A mix (zero's framework with
   Marvin's tactics described from facts) is possible.
2. **How bots join a Base Duel arena:** through the Zone Admin lineup of
   a zone crate holding a Base Duel pack, in the builders' test arenas,
   or both; and whether they type/obey `.startbd`.
3. **Teams:** how many per side, which ships, and whether a human plays
   with bots on his team or against an all-bot team.
4. **Roles:** Marvin and zero both use **Anchor** and **Rusher** roles.
   Does he want those, set per bot in the lineup, or chosen by the bots?
5. **Between rounds and after the match:** what bots do in the middle
   (zero's `CenterBehavior`).
6. **Commands:** keep zero's command set and add Marvin-style role
   commands (`!anchor`, `!rush`)? Behaviours offered in menus get new
   entries in `bots/src/behaviours.rs`.

## Technical notes for the design

- Base Duel bots need, from the world: the **current base** and both
  warp-in tiles (from `modes::bdscan` / the mode's `base N` lines; zero
  derives them from regions in `BaseManager`), the round state
  (countdown, live, between rounds: `modes::duel`), and which team they
  are on (frequency 0 or 1).
- zero's events (`TeleportEvent`, `RegionBuildEvent`, attach, ship/freq
  change) are noticed in our port by comparing with the last tick (see
  DESIGN "Zero bot port"); the round warp is a teleport.
- Warping by Insert is **off** in Base Duel (rules). Bot behaviours that
  warp (zero's stuck-warp, Marvin's `DevaWarpNode`) must respect that.
- Performance: 16 Trench Wars bots cost ~0.46 ms a tick. Measure Base
  Duel bots the same way (`game_report`/`stall_report` tests in `bots`).
- Behaviour must match the source faithfully (owner's rule for the zero
  port: "EXACTLY the same way"). Translate file by file, name the source
  file at the top of each translated file, and record differences as
  rulings.

## Checking screens yourself

Build with `cargo build -p client`, then run `xvfb-run -a ./subspace-reborn`
in `target/debug` with `SSR_SCREENSHOT=/path.png,<frames>` and developer
options:

- `SSR_SHIP=1`, `SSR_ZONE=n`, `SSR_MENU=arenas`, `SSR_HANGAR_BAR=1`,
  `SSR_CHAT="?go duel"`, `SSR_ADD_ZONE=1|demo`, `SSR_ARENA_PICKER=1`
- Base Duel:
  - `SSR_MODE_BUILDER=<conf folder>/<set>,<maps folder>/<map>` (or just
    `<maps folder>/<map>` for the built-in SVS settings). Names have
    **no extensions**: `bd/bdeg` needs `target/debug/maps/bd/bdeg.lvl`
    (copy it from `testdata/bdeg/`).
  - `SSR_GRAPHICS_EDITOR=1` (with `SSR_MODE_BUILDER`): the Arena Extended
    graphics editor, already in its test arena.
  - `SSR_STARTBD=1` types `.startbd`.
  - `SSR_STATS_OPEN=1|match`, `SSR_SHOW_REGIONS=1`.
- Real typing works too: start `Xvfb :77`, run the game with
  `DISPLAY=:77`, and use `xdotool type` / `xdotool key Return`.
- Remove any test files you copied into `target/debug` afterwards.

## Open items carried over

- From #18's review, deferred minors (owner told):
  - Leaving by Quit or a zone with unsaved graphics goes to the hangar on
    Yes instead of quitting / joining.
  - The arena builder's "changed" check for an opened pack ignores its
    pictures.
  - Picture names in mode files aren't checked (`../`), `graphic` lines
    are read in lower case only, a copy name over 40 letters with " 2"
    is refused.
  - Switching map or mode in the graphics editor drops unsaved
    assignments without asking (Exit, hangar and zones do ask).
- The owner once saw the graphics editor's window change after
  `.startbd`; it couldn't be reproduced, and Esc no longer closes it
  while flying. If he sees it again, ask for the session log.
- Older: arena pack naming (lowercase, no spaces?); `?go` to your current
  arena and Continuum's arena-name limits (look up, then ask in the
  CLAUDE.md wording); King of the Hill; ASSS-style modules; bots for pack
  arenas; a zone welcome-message setting; online zones (Milestone 3).
