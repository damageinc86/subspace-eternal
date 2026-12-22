# Hand-off: the next chat

Written 2026-12-22, after the owner squash-merged **#22** (extended
graphics live in the arena pack, 8cc4072) and **#21** (arena builder
Overwrite and flag wait, b4372c9) into `main`. This is the current
hand-off. The other `HANDOFF-*.md` files describe older projects.

The owner hasn't named his next job yet: ask him. Open items are listed
at the end.

## Read first, in this order

1. `CLAUDE.md`: the owner's standing rules. The ones that matter most:
   - The owner (damageinc86) is not a programmer. Use plain language and
     click-by-click steps.
   - Physics and behaviour match SubSpace/Continuum. If you notice a
     difference, raise it in the owner's exact wording (it's in CLAUDE.md),
     then wait for his answer.
   - Every build writes a verbose session log to `logs/`. Ask for it when
     troubleshooting.
   - Every list in every menu scrolls with the mouse wheel.
   - Log each session at the end of `docs/PROGRESS.md`, and keep
     `docs/DESIGN.md` up to date.
2. `docs/DESIGN.md`: every decision the owner has made.
3. The end of `docs/PROGRESS.md` (the 2026-12-16 entries cover #21 and
   #22). Note that the merges #12 to #16 (Sniper
   1996, Storage Depot zone crate builder, Arena Builder editing and menus,
   builder/zone crate housekeeping) came from other agents' sessions and
   added **no** PROGRESS.md entries. For those, read their commits and
   their spec/plan files in `docs/superpowers/`.

## Where things stand

- `main` is at **b4372c9** (#21). CI passed on Windows and Linux. The
  workspace has about 1100 tests, all passing.
- Version **0.0.1**. Test downloads are named
  `subspace-eternal-v0.0.1-windows-x86_64`, and the program inside is
  `subspace-reborn.exe`.
- **Delivering a test build:** push the branch, wait for CI, then send the
  owner the Actions run link and the artifact name. He downloads it from
  **Artifacts** at the bottom of the run page.
  - Once a PR is open, every push starts **two** runs. Only the **push**
    run makes the zip; the pull_request run has no Artifacts. Find the
    right one with
    `gh api "repos/damageinc86/subspace-eternal/actions/runs?branch=<b>&event=push&per_page=1"`.
- **CI** (`.github/workflows/ci.yml`) runs fmt, clippy `-D warnings` and
  all tests. It packages test zips only for `main` and the branches named
  in the two `if:` lines.
  - Add each branch to **both** lines, or the owner gets no build.
  - Those two lines conflict whenever two branches each add a name. Fix
    it by keeping main's line and appending your branch's name (that's
    how #17's conflict was fixed).
- **CI's clippy is newer than the local one**, and the local toolchain
  can't update because static.rust-lang.org is blocked. It has rejected:
  - `chunks_exact(N)` with a constant: use `as_chunks::<N>()`
  - `x % n == 0`: use `is_multiple_of`
  - `map_or(true, ..)`: use `is_none_or`
  - `assert!` on a constant: use `const { assert!(..) }`
- **Pull requests:** GraphQL is blocked, so `gh pr create` and `gh pr`
  commands fail. Create one with
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=<branch> -f base=main -F body=@file`.
  - The owner now likes to **squash and merge on GitHub himself**. Open
    the PR, check that `gh api .../pulls/N -q .mergeable` is `true`, and
    give him the link.
  - Merge it yourself only if he asks:
    `gh api -X PUT .../pulls/N/merge -f merge_method=squash`.
- **Pushing:** use `git -c push.negotiate=true push`.
- **The owner's approved workflow for features:**
  1. Brainstorm, then a design doc, then a plan.
  2. "Native" execution: you build every task, writing the tests first.
  3. One fresh reviewer on opus checks the whole branch.
  4. Fix the Critical and Important findings, and list the minors for him.
- **Small corrections** like the Base Duel screen tweaks go straight in:
  tests first, then a screenshot check, push, and the run link.

## Fixing another agent's branch

- If the owner asks you to fix another agent's branch, ask which one;
  list unmerged branches with `git ls-remote --heads origin`. The
  `extended-graphics-per-arena` / `resolution-video-menu` work was redone
  and merged as #18, so those two are stale.
- Squash merges mean a branch's commits are never "in" main, even when
  its work is. So `git rev-list origin/main..branch` overcounts. To see
  what a branch really changes, diff it against main:
  `git diff origin/main...origin/<branch> --stat` for the branch's own
  changes, or `git diff origin/main origin/<branch>` for everything.
- If the branch is old, merge `origin/main` into it first, before any
  fixing, and run `cargo test --workspace` and clippy. Expect a
  `ci.yml` conflict (see above).
- If something is broken, ask the owner what he sees and for the session
  log from `logs/` next to the game. Use systematic debugging: reproduce
  the problem with a failing test, then fix it.

## Lessons from 2026-12-16

- Run `cargo clippy --workspace --all-targets` (or `cargo build -p
  client`), not only `cargo test`: a function marked `#[cfg(test)]`
  (`pack::read` was) builds in tests but breaks the real game build.
- When moving data into a new place (graphics into packs), check every
  path that opens or rewrites it. The whole-branch review caught the
  picker's "Open/edit existing .arena pack" (`edited_start`) dropping the
  pack's graphics; tests that used `start_from_pack` directly missed it.
- Zone crates are held in memory (`library`, `zones` in `main.rs`); a
  window that writes packs must set a flag that `main.rs` reloads on
  (`library_changed`, as the arena builder and graphics editor do).

## Checking screens yourself

Build with `cargo build -p client`, then run
`xvfb-run -a ./subspace-reborn` in `target/debug` with
`SSR_SCREENSHOT=/path.png,<frames>` and developer options:

- `SSR_SHIP=1`, `SSR_ZONE=n`, `SSR_MENU=arenas`, `SSR_HANGAR_BAR=1`
- `SSR_CHAT="?go duel"`, `SSR_ADD_ZONE=1|demo`, `SSR_ARENA_PICKER=1`
- Base Duel:
  - `SSR_MODE_BUILDER=1`, or `=<conf folder>/<set>,<maps folder>/<map>`.
    The names have **no extensions**: `bd/bdeg,bd/bdeg` needs
    `target/debug/conf/bd/bdeg.conf` and `target/debug/maps/bd/bdeg.lvl`
    (the map is in `testdata/bdeg/`).
  - `SSR_STARTBD=1` types `.startbd`.
  - `SSR_STATS_OPEN=1|match` opens the stats window.
  - `SSR_SHOW_REGIONS=1` shows the map's regions.
- Arena builder: `SSR_ARENA_BUILDER="<mode>,<conf folder>/<set>,<maps
  folder>/<map>"`, e.g. `vie-flags,svstest/svstest,svstest/svstest`.
- Graphics editor: `SSR_GRAPHICS_EDITOR=1` shows the pack list;
  `SSR_GRAPHICS_EDITOR=<pack name>` opens that pack with [Edit Extended
  Graphics] pressed. Packs live in `target/debug/arenas/<name>/<name>.arena`
  (a zip: `arena.txt`, the .conf, .lvl, .mode, optional `graphics.txt` and
  `extended/<folder>/<file>.png`).
- The screenshot can't move the mouse, so hover highlights can't be
  checked this way; say so to the owner.
- Remove any test files you copied into `target/debug` afterwards.

## The owner's PC (linked through the desktop app)

- Reference sources are in `Documents\subspace-eternal\reference\`, which
  is `$HOME/mnt/reference` in `device_bash`. It holds:
  - ASSS (Grelminar's and jowie's fork), Gigamon's C# SubspaceServer
  - SSCB/SSCC/SSCD, dotproduct, mervbot
  - `Continuum40-analysis`
  - packs, maps, ship settings
  - `Raptor_Hangar_Font_&_Character_Sheet/`
- Licence: GPL code (ASSS) may be ported with its notices. Code with no
  licence is read for facts only.

## Base Duel: what exists (all on main)

- **Map regions** (`sim::elvl`, `sim::region`): DCME/eLVL regions are read
  and acted on as ASSS does.
- **Game mode builder** (Engineering, line 2; `client/src/mode_builder/`):
  - Three columns: modes, settings folders and files, map folders and maps.
  - It scans the map's bases (`<base>_0` / `<base>_1` regions) with a
    progress bar, then you fly it with the chosen settings.
  - "[ Save mode as... ]" saves the mode.
- **Rules** (`modes::baseduel`, `duel`, `runner`):
  - `.startbd` starts a match. A random base is picked, with a 10-second
    countdown.
  - A round is won by touching the other team's warp-in tile, or when the
    other team is wiped (everyone dead or inside their `[Spawn]` area).
  - There are 5 seconds between rounds, and each round goes to a new base.
  - A match is first to 5, ahead by 2. After it, everyone goes back to
    the middle.
  - Flags are ignored, and warping (Insert key and the Warp prize) is
    disabled.
  - Greens are scattered around the middle, as in Continuum's `[Prize]`.
- **Screen:**
  - The countdowns use the yellow Trench Wars counter digits
    (`client/src/counter_digits.rs`).
  - The round clock (MM:SS) is in the Continuum font, yellow, under
    "Base N   a - b".
  - The winner messages are drawn from the Raptor Hangar gold character
    sheet (`assets/fonts/raptor_hangar_gold_large_sheet.png`, glyph table
    in `client/src/raptor_sheet.rs`). They are at 2/3 of the sheet's
    size, centred, 24 px under the countdown.
- **Stats** (`modes::stats`, `client/src/stats_window.rs`):
  - The "Stats for last match" button has tabs: Last match, This match,
    Last round.
  - After a match it opens by itself for 5 seconds. A click inside keeps
    it open.

## Extended graphics live in the arena pack (#22, on main)

- The owner's workflow: ship settings editor → arena builder (edit the
  arena part of the settings, Overwrite or Save as) → build the pack →
  Arena Extended graphics editor on that pack. See DESIGN "Extended
  graphics live in the arena pack"; spec and plan in `docs/superpowers/`.
- Packs carry `graphics.txt` (`ArenaPack.assignments`; `graphic none =
  none` = saved empty). `Start.assignments` carries it;
  `extended::graphics_of` prefers it over the mode's lines. Older packs
  fall back to their mode copy's lines (`graphics_in_force`).
- The editor (`mode_builder` with `Workspace::ArenaGraphicsEditor`) lists
  packs (`PackRow`, `choose_pack`), flies one, and saves with
  `manage::save_pack_graphics` (pack + zone crate copies). It never
  writes game mode files; the old mode-based code was removed at the
  owner's request. [No] returns to the pack list without saving.
- The chosen picture is previewed at its own size
  (`graphics::preview_box`).

## Arena builder additions (#21, on main)

- "Overwrite existing file?" beside "Save arena specific changes to new
  settings file?", with a Yes/No question; afterwards nothing is left
  unsaved (unless a pack is open). Leaving with unsaved edits offers
  "Save (Overwrite existing file)".
- Editing `EnterGameFlaggingDelay` sets your flag wait at once. (Flags
  being hidden for 2 minutes in SVS settings is Continuum's rule, not a
  bug.) Chat stays off in the arena builder; the owner didn't ask to
  change that.

## Menus and bots (#22, on main)

- Owner rule: everything clickable in every menu lights up under the
  mouse (`ui::hover_fill`, `ui::HOVER`). Any new menu gets it.
- The Arenas list shows 15 arenas before scrolling (`ui::ARENA_ROWS`),
  clear of its button.
- Zone Admin > Bot settings has a "Base Duel bots" page; the Bot set
  editor has a built-in "Base Duel bots" set (5 v 5) whose names the Game
  mode builder uses.

## Base Duel bots (#20, on main)

- New bot set `bots/src/baseduel/` (see DESIGN "Base Duel bots"), set up
  from the Game mode builder's Bots section. Since 2026-12-16 it is a
  step-for-step copy of My-Marvin's Devastation bot (owner's request);
  when changing it, read the matching Marvin C++ first (owner's
  `baked-cake-marv-master.zip` in the reference folder) and keep it
  faithful. `watch_a_match` (ignored test in
  `client/src/baseduel_bots_match.rs`) prints every bot's state when
  something looks wrong.

## Open items

- **Deferred minors from #22's review** (listed to the owner, not asked
  for yet): double-clicking a pack only selects it; the flying panel's
  [Back] after closing the picture window drops unsaved assignments
  without asking (as before); the log lacks zone crate copy counts and
  old-pack fallback lines; the pack list reads each pack twice.
- **A call to confirm with the owner:** building a fresh arena over an
  existing pack's name (after "Overwrite existing arena pack?") replaces
  that pack's graphics too.
- The owner's old "<mode> - <map>" game modes (e.g. "Warzone - redstar")
  can be deleted in the Game mode editor; he knows.

- **Base Duel deferred minors** from the whole-branch review of #11 were
  listed to the owner and he didn't ask for them. They are noted in the
  Stage 2/3 entries of `docs/PROGRESS.md`.
- **Older items still open:**
  - Arena pack naming: should packs also be lowercase without spaces?
    Waiting on the owner.
  - `?go` to your current arena: ours restarts it. Look up what Continuum
    does, then ask in the CLAUDE.md wording.
  - Continuum's arena-name limits: same as above.
  - Later: King of the Hill, ASSS-style modules, bots for pack arenas,
    a zone welcome-message setting, online zones (Milestone 3).
