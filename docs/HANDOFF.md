> **2026-12-31:** the project under way is the **pilot database** (branch `oath-networking`): step 1 of 7 is built. Read "One pilot database, and tickets" in `docs/DESIGN.md`, the design in
> `docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`, and the end of `docs/PROGRESS.md`. Each step gets a plan of its own and a test build; he approves before the next.

# Hand-off: more game modes

Written 2026-12-29, after the owner squash-merged internet multiplayer (**#31**,
da45015). This is the current hand-off; the other `HANDOFF-*.md` files describe
older projects.

**The owner's next job, in his words:** "discuss creating more game modes for the
game in a new chat".

**Start by talking.** He hasn't said which modes he wants. Brainstorm with him,
one question at a time, and build nothing before he has approved a design.

In this file, **decided** means the owner said it. **My view** is the last
session's advice: he hasn't seen it, and none of it is tested.

## Read first

1. `CLAUDE.md`: his standing rules. He is **not a programmer**: plain words,
   click-by-click steps.
2. This file.
3. `docs/DESIGN.md`: "Goals", "Flag game", "Game mode editor", "Arena builder",
   "Turf flags and periodic rewards", "Base Duel and the Game mode builder", "Game
   modes, the library and zone crates", "Game-mode pictures".
4. `docs/superpowers/specs/2026-12-10-base-duel-design.md`: the last mode built
   from an idea of his, and a good pattern.
5. `docs/leftovers-to-be-considered.md`: L2, L3, L7, L8, L12, F7 to F13. Then the
   end of `docs/PROGRESS.md`.

## What he has already decided

Don't ask these again.

- **Physics never change for a mode.** Same as the original, always. New ideas
  are opt-in: a mode or a zone switches them on, a normal zone never notices.
- **An original mode follows the original.** For King of the Hill, powerball and
  the like, SubSpace/Continuum's behaviour and values are the default; ask about
  differences in the exact wording in `CLAUDE.md`. His **own** modes (Base Duel)
  follow his rules.
- **A mode is a file** of rules and values that players can copy, edit and share,
  with every option on screen. Nobody edits text files.
- **Every mode should be playable alone against bots**: the game is a full
  single-player test bench too.
- **Custom rules later through a sandboxed script language** (Lua or Rhai, a goal
  in DESIGN). Nothing of it is built.
- **King of the Hill** (crowns): built 2026-12-30 (`docs/DESIGN.md`, last section). It was: later, as a module a zone admin can switch on
  in a running zone, or as a mode with its own arena. Some day all of ASSS's
  modules should run in any zone crate.
- Ideas he named: a **TF2-style payload mode**, **racing**, custom digit sheets
  for them (L7); add-on modules such as kill-streak notices (L3); movable
  countdown timers (L8). The goals also name CTF, deathmatch and jackpot.
- Base Duel switches the flag game and warping off; its stats window was built
  so that other modes can use it.
- We are in a **long test phase**: features come and go, approaches may change.

## What exists

| Mode | `kind` in the file | Where its rules are |
|---|---|---|
| Free play | `none` | nothing extra |
| Standard VIE flag game | `carry` | `sim::flaggame`, from the `[Flag]` settings |
| Warzone | `warzone` | the same, `FlagMode` 1 |
| VIE turf | `turf flags` | the same, `FlagMode` 2, and `[Periodic]` rewards |
| Trench Wars turf rounds | `turf` | `modes::turf` |
| Base Duel | `base duel` | `modes::duel`, `baseduel`, `bdscan`, `stats` |
| Sniper 1996 | `none` | `sim::sniper`, switched on by its settings file; unfinished (L12) |

**Not there at all:**

- **The ball.** No powerball in `sim`: no ball, no goals, no `[Soccer]` rules.
  Goal tiles (172) are read from the map and do nothing.
- (Crowns are built since 2026-12-30.) The **jackpot**, **speed games**, `[Cost]` (buying),
  `[Territory]`.
- Rounds, lives, time limits and teams picked by the game, as parts that any mode
  could use. Turf and Base Duel each have their own rounds and countdowns.
- Anything that moves by itself on the map, as a payload cart would.

## How a mode plugs in

- `crates/modes` depends only on `sim`, and is as strict: whole numbers, 100 ticks
  a second, the same result every time.
- `modes::parse` reads a `.mode` file into a `Mode` with a `ModeKind`.
  `modes::Runner` holds what is running: `tick(world, name)` once after each
  `World::step`, reading `world`'s events; `command(...)` for typed commands such
  as `.startbd`. Both give back a list of `Out`: messages with a sound,
  countdowns, round and match won, big announcements.
- A mode may use the world's doors: `warp_to_tile`, `send_to_start`,
  `flags_off`, `warp_off`.
- **One computer runs the rules**: the host's or the server's (`zones::lan::host`).
  The others only show it: `Runner::watch`, `view`/`show` for turf,
  `duel_shown`/`show_duel` for Base Duel.

**A new mode touches all of these.** Base Duel is the example to follow:

| What | Where |
|---|---|
| The rules, with tests | a new file in `crates/modes/src` |
| Its kind, reading and writing the file | `modes::{ModeKind, parse}`, `modes::Runner` |
| Which settings and maps fit it | `modes::compat`, `zones::mode_editor::compat` |
| Choosing and editing it | `client/src/{mode_editor, mode_builder, arena_builder}` |
| Its pictures and digits | `modes::baseduel::GraphicSlot`, `modes::pack`, `client::hud_graphics` |
| **Playing it over LAN and the internet** | `net::msg` (`Round`, `Match`, `Stats`, `Said`), `zones::lan::{host, wire}`, `client::lan::session` |
| Records and `?stats` | `zones::lan::recorder` (`kind_of`), `server::records` |
| Bots that know it | `crates/bots` |
| The "Game mode details" text | the file's `[Details]` |

**Changing messages means raising `PROTOCOL`** (`net::msg`, now 20). Then everybody
needs the new build, so say so with each download. New rules in `sim` need it, too.

## My view, to work out with him

**First talk about the list, then about one mode.** Offer the families below and
let him say what he misses most and what he and his friend would really play. Two
people test at the moment, so a mode that is fun with two people and bots gives
him the quickest answers.

| Family | Examples | Work |
|---|---|---|
| The original's, small | King of the Hill, jackpot | Small: rules on kills and time. Crowns need a picture on ships and radar |
| Kill games with rounds | deathmatch to N kills, last one flying, team elimination, 1v1 and 2v2 duels | Small to medium; needs the common parts below |
| Base and flag games | CTF, attack and defend, more on Base Duel's maps | Medium |
| The ball | powerball, hockey | Large: the ball belongs to the physics and must match the original exactly, over the network too |
| New ideas of ours | payload, racing | Racing: small (gates or map regions in order). Payload: large (a moving thing, a path, bots that push) |

**Build the common parts once.** Before the third mode with rounds, take rounds,
lives, a time limit, a score to win, teams and the countdown out of `turf` and
`duel` into parts that each mode combines. It would also make the messages general:
now each mode has its own (`Round`, `Match`), and every new one breaks old builds.
Raise it when he has picked the first mode; it is a decision about cost.

**Lua or Rhai?** Tempting for "more modes", but a script needs those same parts to
call, and strangers' scripts would run on hosts. So: common parts first, scripts
on top later.

## Questions for him

One at a time, with your advice; first check what his opening message says.

1. **Which modes does he miss most?** From the original, and of his own?
2. **Who plays:** the two of them with bots, small teams, or a full public arena?
3. **Which one first?** My view: a kill game with rounds, or King of the Hill.
4. For that mode: how does it begin (typed command, by itself, enough players), how
   is it won, what happens to who joins in the middle, which ships and maps?
5. **Must bots play it** in the first version, or is moving and shooting enough?
6. Does he want common parts first (slower now, faster later)?

## Where the original's rules are

In `Documents\subspace-eternal\reference\` on his PC (`$HOME/mnt/reference` in
`device_bash`), looked up on 2026-12-29. GPL code (ASSS and its copies) may be ported with
its notices; code without a licence is read for facts only.

| For | Look at |
|---|---|
| King of the Hill | `grelminar-ASSS.zip`: `src/core/koth.c`, `src/packets/koth.h`; `SubspaceServer-Gigamon.zip`: `Scoring/Koth.cs` |
| The ball | ASSS: `src/core/balls.c`, `doc/ballstuff.txt`, `src/scoring/points_goal.c`, `dist/arenas/(default)/balls.conf`; the player's side: `Soccer.cpp` in `nullspace-master.zip` and `zero-master.zip` |
| Jackpot, speed game, buying | ASSS: `src/scoring/jackpot.c`, `src/core/buy.c`; Gigamon: `Scoring/SpeedGame.cs` |
| CTF | `jowie-asss-main.zip`: `src/py/fg_ctf.py` |
| Duels, teams, matchmaking | `Gigamon_SubspaceServerNET_(has matchmaking code)`: `OneVersusOneMatch`, `TeamVersusMatch`, `CaptainsMatch`, `MatchmakingQueues` |
| **Dozens of event games** | `twcore-master/src/twcore/bots/multibot/`: `ctf`, `zombies`, `dodgeball`, `freezetag`, `prez`, `rabbit`, `gangwars`, `jailbreak`, `racesim`, `killrace`, `tugawar`, `lasertag`, `fallout` and more; also `bots/{elim, javelim, birdelim, duel1bot, duel2bot}`. **No licence file found: facts only** |
| Dodge, duel, league bots | `Catid_bots_dir_server_etc.zip` |
| Bots for a ball game | `zero-master.zip`: `zones/hockey`, `zones/svs/PowerballBehavior` |
| Setting names and values | `docs/SETTINGS.md` (`[King]`, `[Soccer]`, `[Flag]`, `[Cost]`); real files in `testdata/`, e.g. `modern/powerball-isoj.conf` |

A walk through the `multibot` list with him would make a good start: he may
remember some of these games fondly.

## Where things stand

- `main` is at **da45015** (#31) and passed all checks. Branch
  `internet-multiplayer` is the same plus notes, this file included.
- Internet play works between two real machines: a directory on Linux
  ("genesis"), one on his PC, zones, pilots, chats, squads, records. How to test:
  `docs/NETWORK-TEST-GUIDE.md`.
- **Waiting:** his test with his friend, whether his PC's directory is reached from
  outside while genesis is off (`76.27.236.55:7700`). If not, port 7700 (UDP) needs opening
  at his router.
- **Before the real network** (not now): it starts completely empty, with a new
  genesis (L52, L48, Q44).

## Building, checking and delivering

- **Branch.** He names branches himself: ask, or offer `more-game-modes`. Begin it
  from `internet-multiplayer`, which has these notes. Downloads are only made for
  the branches named in `.github/workflows/ci.yml`: **add the new name to the
  three long `if:` lines first**, or he gets nothing.
- **Only the Windows download and the Linux directory are built** (decided). Mac
  and others only when he asks: put `[all]` into the commit message. Never
  `[skip ci]`: it also stops `main` from being built after his squash.
- **Pushing:** `git -c push.negotiate=true push`. The checks take about 15 to 25 minutes.
- **Giving him a build:** the download is a link like
  `https://github.com/damageinc86/subspace-eternal/actions/runs/<run>/artifacts/<id>`
  (`gh api repos/damageinc86/subspace-eternal/actions/runs/<run>/artifacts`), with a short
  list of what to click and what he should see. Say who has to update.
- **Pull requests:** `gh pr create` fails here. Use
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=<branch> -f base=main -F body=@file`.
  He presses **Squash and merge** himself.
- **CI** runs fmt, clippy with warnings as errors, and all tests on Windows and
  Linux. Run `cargo fmt --all`, `cargo clippy --workspace --tests --release` and the tests
  of what you changed before pushing. GitHub's Windows machine is slow: a test must
  wait for what it checks, never assume it is there already.
- **His way of working for features:** brainstorm, design document, plan (in
  `docs/superpowers/`), then build with tests first, try it in the real program, one
  fresh review of the whole at the end. Small corrections go straight in.
- Every new menu: lists move with the mouse wheel, everything clickable lights up
  (`ui::hover_fill`), a progress bar for whatever takes longer than a few seconds.
- He tests at once and sends screenshots. For trouble ask for the newest file in
  `logs/`. **Never log keys, passwords, codes, email addresses or messages.**

## Looking at screens yourself

`cargo build -p client`, then `xvfb-run -a ./subspace-eternal` in `target/debug` with
`SSR_SCREENSHOT=/path.png,<frames>` and one of:

- `SSR_SHIP=1`, `SSR_ZONE=n`, `SSR_CHAT="?go duel"`
- `SSR_MODE_EDITOR=1`: the Game mode editor
- `SSR_MODE_BUILDER=1`, or `=<conf folder>/<set>,<maps folder>/<map>` (no extensions)
- `SSR_ARENA_BUILDER="<mode>,<conf folder>/<set>,<maps folder>/<map>"`
- `SSR_STARTBD=1` types `.startbd`; `SSR_STATS_OPEN=1|match` opens the stats
- `SSR_SHOW_REGIONS=1` shows the map's regions

Two copies on one computer play a real LAN game: see "Building, checking and
delivering" in `docs/HANDOFF-internet.md`.
