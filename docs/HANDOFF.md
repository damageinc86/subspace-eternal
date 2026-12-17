# Hand-off: the next chat

Written 2026-12-16, at the end of the Base Duel bots work. That work is
in **PR #20** (`base-duel-bots-behavior-test` → `main`), which the owner
squash-merges himself. This is the current hand-off. The other
`HANDOFF-*.md` files describe older projects.

**First, check whether #20 is merged:**
`gh api repos/damageinc86/subspace-eternal/pulls/20 -q .merged`. If it
isn't, ask the owner before starting anything that builds on it.

The owner called this a good milestone. He may come back later to
**optimise the Base Duel bots further** (see "Base Duel bots: what's left"
below), but he will say what the next job is. Ask him if he doesn't.

## Read first, in this order

1. `CLAUDE.md`: the owner's standing rules. The ones that matter most:
   - The owner (damageinc86) is not a programmer. Use plain language and
     click-by-click steps.
   - Physics and behaviour match SubSpace/Continuum. If you notice a
     difference, raise it in the owner's exact wording (it's in CLAUDE.md),
     then wait for his answer.
   - Every build writes a verbose session log to `logs/`. Ask for it when
     troubleshooting; he usually attaches it unasked after a playtest.
   - Every list in every menu scrolls with the mouse wheel.
   - Log each session at the end of `docs/PROGRESS.md`, and keep
     `docs/DESIGN.md` up to date.
2. `docs/DESIGN.md`: every decision the owner has made. For the bots, read
   the section "Base Duel bots", top to bottom.
3. The end of `docs/PROGRESS.md`: the 2026-12-16 entries tell the bots'
   story step by step.

## Where things stand

- `main` was at **0cf31aa** (#18) before #20. With #20 merged it gains the
  Base Duel bots. The workspace has about 1,085 tests, all passing; CI
  passed on the last push.
- Version **0.0.1**. Test downloads are named
  `subspace-eternal-v0.0.1-windows-x86_64`, and the program inside is
  `subspace-reborn.exe`.
- **Delivering a test build:** push the branch, wait for CI, then send the
  owner the Actions run link and the artifact name. He downloads it from
  **Artifacts** at the bottom of the run page.
- **CI** (`.github/workflows/ci.yml`) runs fmt, clippy `-D warnings` and
  all tests. It packages test zips only for `main` and the branches named
  in the two `if:` lines.
  - A new branch must be added to **both** lines (lines 52 and 76), or the
    owner gets no build.
  - Those two lines conflict whenever two branches each add a name. Fix it
    by keeping main's line and appending your branch's name.
- **CI's clippy is newer than the local one**, and the local toolchain
  can't update because static.rust-lang.org is blocked. It has rejected:
  - `chunks_exact(N)` with a constant: use `as_chunks::<N>()`
  - `x % n == 0`: use `is_multiple_of`
  - `map_or(true, ..)`: use `is_none_or`
  - `assert!` on a constant: use `const { assert!(..) }`
- **GitHub from these sessions:** GraphQL is blocked, so every `gh pr ...`
  command fails. Use the REST API:
  - Create a PR:
    `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=<branch> -f base=main -F body=@file`
  - Check it: `gh api .../pulls/N -q .mergeable` should say `true`.
  - The owner **squash-merges on GitHub himself**: give him the link and
    the click steps. Merge it yourself only if he asks:
    `gh api -X PUT .../pulls/N/merge -f merge_method=squash`.
  - CI runs: `gh run list --branch <b> --limit 1` and
    `gh run watch <id> --exit-status` work.
- **Pushing:** if a plain `git push` stalls, use
  `git -c push.negotiate=true push`.
- **The owner's approved workflow for features:**
  1. Brainstorm, then a design doc, then a plan.
  2. "Native" execution: you build every task, writing the tests first.
  3. One fresh reviewer on opus checks the whole branch.
  4. Fix the Critical and Important findings, and list the minors for him.
- **Small corrections and playtest fixes** go straight in: tests first,
  then push and send the run link.

## Base Duel bots: how they're built

- **Code:** `crates/bots/src/baseduel/`, a new bot set separate from the
  zero bots (`bots/src/zero/`, left unchanged).
- **Set up from:** the Game mode builder's Bots section. The defaults are
  5 v 5, a Terrier anchor and four Spider rushers per side.
- **Source:** a step-for-step port of **My-Marvin's Devastation bot**
  (jonpad01/My-Marvin; the owner's `baked-cake-marv-master.zip` in the
  reference folder). It has no licence, so it is read for facts and
  rewritten. When changing a behaviour, read the matching Marvin C++
  first.
- **The modules:**

  | File | What it does |
  |---|---|
  | `mod.rs` | The shared `State`, the tree in Marvin's order, warp, `!lagattach` |
  | `brain.rs` | `BaseDuelBrain`: Marvin's `Bot::Update`, plus rusher spacing, anchor unstick keys, facing the enemy and the afterburner |
  | `attach.rs` | When and to whom to attach |
  | `team.rs` | Sorting the teams, regions, toggles |
  | `target.rs` | Picking enemies |
  | `combat.rs` | Shooting, bouncing shots, the anchor's bombs and mines, the rushers' bomb mix and repel, hover distance |
  | `movement.rs` | Following paths, the anchor's base path with its safety rules and last stand, the rusher's path, patrol |
  | `steer.rs` | Marvin's steering, plus speed through corners, thrust while turning, and sideways-only wall feelers |
  | `graph.rs`, `search.rs`, `regions.rs`, `rays.rs`, `influence.rs`, `shooter.rs` | Pathfinding and aiming |

- **Owner-requested changes on top of Marvin.** Every one is written up in
  DESIGN "Base Duel bots", with the owner's words and dates:
  - **Auto-prize:** the attach bounty, plus full energy for attaching
    (`runner.rs auto_prize`).
  - **Anchor safety:** Marvin's switched-off team-threat and weapon-reach
    ideas.
  - **The anchor never sits still,** except for its last stand on its own
    warp-in tile.
  - **Rushers keep 5 tiles apart.** The owner liked this; keep it.
  - **`!lagattach on/off`,** with a 0.7 s lag-attach window
    (`sim::attach::LAG_ATTACH_TICKS`).
  - **Attaching only to a living teammate,** never the bot itself.
  - **Faster travel:** corners at speed, thrust while turning, side walls
    don't brake, and the afterburner.
- **From the bdl finals replay** (`https://ss-replay.pages.dev/?r=bdl-bd202611151432`):
  - Anchors bomb what they see from up to 27 tiles, every 3 s.
  - Anchors back off facing the enemy.
  - Anchors lay mines in open rooms the enemy must cross, in pairs.
  - Rushers drop a bomb every sixth shot and repel when low and close.

  The replay page loads its data as JSON. Analyse it with in-page
  JavaScript in the built-in browser (tracks are delta-encoded; positions
  are in pixels; the map is `/data/maps/bdl-acfb2571.lvl`).
- **Lesson from the owner (important):** replay findings are
  *enhancements* to the existing behaviour, never replacements. A first
  attempt that replaced anchor and rusher movement with replay-derived
  distances broke the bots (anchors circled their own tile), and he had it
  reverted. Change behaviour in small steps, keep Marvin's movement, and
  measure before and after.

## Base Duel bots: measuring

These are ignored tests in `crates/client/src/baseduel_bots_match.rs`.
Run them with `cargo test --release -p client <name> -- --ignored --nocapture`.

- **`replay_stats`:** an hour of bot 5 v 5 on bdeg. It prints the same
  numbers taken from the replay (distances, spacing, stillness, speeds,
  weapons fired, reappear-to-attach time, kills, rounds) next to the
  league's values.
  - `BD_LEAGUE=1` uses the league's settings (`league_settings`).
  - `BD_SEED=n` picks the match.
  - `BD_DUMP=1` prints everyone's state every 10 minutes.
  - One hour is noisy: compare the same seeds before and after a change.
- **`stuck_bots`:** prints the history of any bot still for 10 s outside
  the middle. It skips the anchor's last stand.
- **Others:** `watch_a_match`, `many_matches`, `anchor_deaths`,
  `match_budget`.
- **The regular test** `bots_alone_play_a_match_on_bdeg` (one hour,
  seed 1) must keep at least one round and more than 50 attaches.

## Base Duel bots: what's left

These were measured on 2026-12-16, league settings, one hour.

- **Travel speed:**
  - With no enemy near: ours about 8–9 tiles/s (fastest tenth about 15),
    against the league's 14.7 (21.7).
  - In fights: ours about 6–7, against about 11.
  - Ideas not yet tried:
    - the hover arrive in `MoveToEnemy` still brakes Marvin-style;
    - `arrive_through` caps at normal top speed, not afterburner speed;
    - the path's points are close together on twisty bases.
- **Rusher spacing:** measured about 3.5 tiles to the nearest teammate,
  against the league's 5.4. The rule is 5, but the arrive steering wins in
  narrow corridors.
- **Rounds:** about 1–5 an hour in bot-only matches, against the league's
  8. Our bots re-attach instantly (auto-prize, as the owner asked), so
  wipes are hard.
- **Small things:**
  - An anchor holding its warp-in tile spins slowly in place; it could
    face its target instead.
  - On SVS settings Terriers start without bombs, so anchors bomb only
    after greens (an arena setting, not a bot fault).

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
- Remove any test files you copied into `target/debug` afterwards.

## The owner's PC (linked through the desktop app)

- Reference sources are in `Documents\subspace-eternal\reference\`, which
  is `$HOME/mnt/reference` in `device_bash`. It holds:
  - ASSS (Grelminar's and jowie's fork), Gigamon's C# SubspaceServer
  - SSCB/SSCC/SSCD, dotproduct, mervbot
  - zero (MIT), `baked-cake-marv-master.zip` (My-Marvin)
  - `Continuum40-analysis` (notes, strings, disassembly)
  - packs, maps, ship settings, the Raptor Hangar font sheet
- Licence: GPL code (ASSS) and MIT code (zero) may be ported with their
  notices. Code with no licence (Marvin, Continuum) is read for facts only.

## Base Duel: the game mode (on main)

- **Map regions** (`sim::elvl`, `sim::region`): DCME/eLVL regions are read
  and acted on as ASSS does.
- **Game mode builder** (Engineering, line 2; `client/src/mode_builder/`):
  - Three columns: modes, settings, maps.
  - It scans the map's bases (`<base>_0` / `<base>_1` regions), then you
    fly it with the chosen settings.
  - It has a Bots section.
- **Rules** (`modes::baseduel`, `duel`, `runner`):
  - `.startbd` starts a match, with a 10-second countdown.
  - A round is won by touching the other team's warp-in tile, or when the
    other team is wiped.
  - Each round goes to a new base. A match is first to 5, ahead by 2.
  - Flags are ignored and warping is off.
- **Screen and stats:**
  - Trench Wars counter digits, the round clock, and Raptor Hangar winner
    messages.
  - The "Stats for last match" window has tabs.

## Other open items

- **Unmerged branches** from other agents may still need fixing; the owner
  will say which:
  - `extended-graphics-per-arena`, `extended-graphics-new-attempt`,
    `resolution-video-menu`;
  - older ones: `bots-stage1`, `milestone-1`, the video-freeze branches,
    `feature/*`.
- **Squash merges:** a branch's commits are never "in" main even when its
  work is. Diff it instead: `git diff origin/main...origin/<branch> --stat`.
- **Base Duel deferred minors** from the review of #11 are in
  `docs/PROGRESS.md`.
- **Still waiting on the owner:**
  - arena pack naming;
  - what `?go` to your current arena does in Continuum;
  - Continuum's arena-name limits.
- **Later:**
  - King of the Hill and ASSS-style modules;
  - bots for pack arenas;
  - a zone welcome-message setting;
  - online zones (Milestone 3).
