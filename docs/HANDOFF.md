# Hand-off: LAN play

> **Update 2026-12-24.** The brainstorm is done; stages 1 to 4 are
> built: also the player's own zones. Lag limits are put off (L19); lasting
> stats: steps 1 and 2 of 4 are built. Stage 5 is what remains (bad
> connections). Read
> `docs/superpowers/specs/2026-12-23-lan-play-design.md` (approved; its
> "order of building" is the road map) and the end of `docs/PROGRESS.md`
> before the rest of this file, whose LAN questions are answered there.

Written 2026-12-23, after the owner squash-merged the Warzone Flagging bots
(**#25**, d432603) and their match tester (**#26**, f358936). This is the
current hand-off. The other `HANDOFF-*.md` files describe older projects.

**The owner's next job, in his words:** "next we will be working on LAN
functionality". That is all he has said about it so far. The Warzone bots are
paused; he will come back to them "at a later date".

Start with a brainstorm. Don't build before he has approved a design.

## Read first, in this order

1. `CLAUDE.md`: his standing rules. The ones that matter most:
   - He is **not a programmer**: plain language, click-by-click steps.
   - Physics and behaviour match SubSpace/Continuum. When you notice a
     difference, raise it in the exact wording given there, then wait.
   - Every build writes a session log to `logs/`; log events for every new
     system. Every list scrolls with the mouse wheel.
   - Log each session at the end of `docs/PROGRESS.md`, keep
     `docs/DESIGN.md` up to date, and put unanswered questions in
     `docs/leftovers-to-be-considered.md`.
2. `docs/DESIGN.md`: "Goals" (2: networking), "Licence", "Stats: no central
   billing server", "Technology", "Milestones" and "Reference material".
   Search it for "Milestone 3" and "server".
3. This file's LAN section.
4. The end of `docs/PROGRESS.md`.

## LAN play

### What the owner has already decided

All of it is in `docs/DESIGN.md`; don't ask again.

- Hosting must be as easy as a lobby in TF2, Risk of Rain or Killer Queen
  Black: click buttons, pick values, done. No settings files, no technical
  knowledge.
- The host's own game runs the server inside itself (a "listen server",
  button "Host Lobby"). The same server code later becomes a separate program
  for a rented machine.
- Joining: games on the LAN are found by themselves; also by typing an
  address. Join codes, an online list and connecting through home routers are
  for online play.
- **Local VS.** on the hangar's menu bar is where LAN games go. It now opens
  a note, "Will be for LAN play." (`NOTE_LOCAL_VS` in
  `client/src/hangar/panels.rs`, `Menu::LocalVs` in `client/src/ui.rs`).
- Zones made in the game (crates and arena packs) are what gets hosted. The
  hangar's "Live deployment" line, still "Coming soon", was meant to start a
  local server from a chosen crate.
- Pictures and other files a zone needs download by themselves on joining.
- The transport is modern, encrypted UDP: `quinn` (QUIC) or `renet` were
  named, neither chosen.
- Players will be identified by a key pair of their own instead of a name and
  password, with signed stats. That belongs to the stats milestone.
- Our licence (AGPL) means a server must tell its players where the source
  code is, for example with `?source`.
- Milestone 3, the server, was to wait for his word. He has now given it for
  LAN play. Whether online play is part of this job, he hasn't said.

### What the code has today

**Nothing for networking.** No sockets anywhere; the crates `net`, `server`
and `directory` are placeholders of a few lines.

**What helps:**

- `sim::world::World` holds a whole arena and any number of players:
  `add_player`, `remove_player` (ids stay put, free slots are reused),
  `change_ship`, `change_frequency`, `spectate`, and `step(&[Input])` with
  one `Input` per player. Bots already play as ordinary players this way.
- `sim` and `modes` use whole numbers only, no floating point, and a test
  (`deterministic` in `world.rs`) checks that the same keys give the same
  result twice. That was on one computer, for one player; two computers
  staying alike for a whole match has never been tested.
- `Input` is a small set of keys, so it is cheap to send.
- Where the world stands in for a server, that is confined: green and door
  seeds (`World::seed_source`, `sim::doors`), death prizes
  (`sim::greens`), the flag game (`sim::flaggame`).
- `modes::Runner::tick(&mut World, ..)` runs the game mode apart from the
  screen, and `Runner::manage` of the bots already takes a list of humans.
- Arena packs and zone crates are single files that carry the map, settings,
  mode and pictures; `arena_builder::pack::read_bytes` and
  `zonecrate::read_zone` read them from memory.
- The join screen (`client/src/join.rs`) already shows "Connecting to
  server", "Downloading level" and "Entering arena", for show.

**What stands in the way:**

- `client/src/game.rs`: `Game` owns the world, the bots, the mode and the
  screen's state together, for one human, `me`. `run_tick` does bots, world
  and mode in one go. The part a host must run has to come out of the client
  (the `server` crate was meant for it), and playing alone must stay as it is.
- `Game::advance` drops time when a computer can't keep up. On its own that
  is right; with others it makes the clocks drift apart.
- **Players have no names.** The person playing is `"You"` everywhere: chat,
  permissions (`Permissions::launcher("You")`), the roster, the session log.
  Look for `"You"` in `client/src/main.rs`, `bot_files.rs` and `game.rs`.
- The world can't yet be written out and read back, which someone joining
  halfway needs (ships, shots, mines, greens, flags, doors, bricks, the
  mode's score). There is no serialisation library in the workspace.
- Bots search their routes on side threads and use floating point, so they
  can only run on one computer, the host's.
- Commands such as `?set`, `?flags now`, `?prize` and `?bot` change the
  world directly; over a network somebody must decide who may.
- Menus, chat and Esc must not stop the game for the others. Check what
  stops it now.
- Files from another computer can't be trusted. Before a joining player's
  game opens a host's pack or crate: a size limit on unpacking (leftovers
  F13), a check on picture names (F21) and no writing outside our folders.

### The choice that shapes everything: whose computer decides?

Three ways. Work this out with the owner in plain words (what would he *see*
on a bad connection?), recommend one, and let him choose.

| | How | For | Against |
|---|---|---|---|
| **A. As Continuum** | Each player's computer flies his own ship and tells the others where it is and what it fired; it also decides when he is hit and dies. The server passes this on and runs flags, greens, prizes and scores. | Same feel as the original, also over the internet later; own ship reacts at once; matches "default to Continuum" | Most work: the world now applies hits to everybody, and other ships' positions have to be smoothed; cheating is possible, as in the original |
| **B. The host decides** | Players send their keys; the host runs the one true world and sends it back. | Fits the code: `World::step` already takes everybody's keys; bots, flags and modes just run on the host; hard to cheat | Own ship lags by the trip there and back unless it is predicted; fights feel different from Continuum once the delay grows |
| **C. All in step** | Every computer runs the same world from the same keys, tick by tick. | Very little to send | Everyone waits for the slowest; needs all computers to stay exactly alike; bots' keys must come from the host; bad over the internet |

On a LAN the delay is a few thousandths of a second at most by cable, more
and less even on wifi, so all three can feel right there. What differs is
what still holds when online play comes. `docs/DESIGN.md` ("Physics
reference decision") records that Continuum works as A. I lean towards A for
that reason, or towards B as a first step if he wants to play soon, but
haven't tested either.

### Questions for the owner

One at a time, with your recommendation; first check whether he has already
answered in his opening message.

1. **Who plays, and how?** How many people and computers, all Windows? Can he
   test with two computers? (Decides how we test at all.)
2. **What do they play first?** One mode to begin with, such as Base Duel or
   Warzone, or any arena pack or zone?
3. **Do bots play along** in LAN games, filling up both teams?
4. **Joining halfway:** may people come in during a round, or only before it
   starts?
5. **When the host leaves,** the game ends for everybody: is that fine?
   (Handing over to another player is a lot of work.)
6. **Names:** where does a player type his name: once in Options, or on
   joining?
7. **Who may do what?** Is the host the only one with Zone Admin, `?set` and
   bot commands?
8. **A password** on a LAN game?
9. The choice above: whose computer decides.
10. **Only LAN for now, or online play straight after?** It decides how much
    to build in from the start (encryption, keys, join codes).

He may also want what he hasn't mentioned: spectators, moving to another
arena of a zone together, chat to a team or one player.

### Things to know when building

- **Windows' firewall** asks for permission the first time a program listens
  on the network, and an unsigned program from a zip looks suspicious. The
  owner and his friends need click-by-click help on that screen, and a clear
  message in the game when it is blocked.
- Finding games on a LAN by broadcast fails on some wifi networks ("client
  isolation") and across network adapters, so typing an address must always
  work, and the host's screen should show his address.
- Different versions must refuse each other politely: put a protocol version
  in the first packet.
- **CI runs two computers' worth of game in one program:** put the network
  behind something that tests can replace with one in memory, with delay,
  loss and reordering made up from a seed. Keep sockets out of `sim`,
  `modes` and `bots`.
- Session log (his rule): hosting, finding, joining, leaving and why, delay
  and loss every 10 seconds beside the heartbeat, version refusals, and the
  first tick at which two computers differ. Ask for **both** logs when
  something goes wrong. Never write passwords or keys into it.
- Check every new library's licence for use in an AGPL project, and that it
  builds on Windows in CI.
- You can test on one computer by starting the game twice, but Windows'
  firewall, wifi and finding each other only show on two. Ask him to test
  those early, with the smallest thing that works: two ships that see each
  other fly.
- Continuum's rules for chat reach, lag limits, ship-change limits and team
  sizes come into play with real people. Where ours lack something, use the
  wording in `CLAUDE.md` and wait.

### Reference sources for it

In `Documents\subspace-eternal\reference\` on his PC:

| Source | Look at | Use |
|---|---|---|
| `grelminar-ASSS.zip` (GPL, may be ported with its notices) | `src/core/net.c`, `game.c`, `lagdata.c`, `security.c`, `mapnewsdl.c`, `flagcore.c`; `src/packets/*.h` (`ppk.h` positions, `timesync.h`, `kill.h`, `green.h`) | What a server passes on, to whom and when |
| `SubspaceServer-Gigamon.zip` (GPL) | `src/Core/Modules/Network.cs`, `doc/developer-guide.md` | The same in readable C# |
| `nullspace-master.zip`, `zero-master.zip` (MIT) | `net/Connection.cpp`, `PacketDispatcher.cpp`, `PacketSequencer.cpp`; how other players' ships are moved between packets | The player's side |
| `dotproduct-master.zip` | `ts/net/Protocol.ts` | Another small client and server |
| `subspace-infinity-(assofohdz)` | not looked at yet; has a `LICENSE` and `docs` | A Java remake |

`docs/DESIGN.md` ("Facts already taken from the official server's text
files") has numbers from the 2003 server: positions gathered for 10 ms,
weapon checks, and more. Continuum players connecting to our server was only
ever mentioned as a possibility, not asked for.

## Where things stand

- `main` is at **f358936** (#26) before this hand-off. All checks passed on
  Windows and Linux.
- Version **0.0.1**. The test download is
  `subspace-eternal-v0.0.1-windows-x86_64`; the program inside is
  `subspace-eternal.exe`.
- **Paused, all merged:**
  - Warzone Flagging bots: `docs/WARZONE-BOTS.md` ("When we come back to
    these bots" says where to start), measured with
    `docs/WARZONE-MATCH-TESTER.md`.
  - Base Duel bots: DESIGN "Base Duel bots".
- **"Work on leftovers"** means `docs/leftovers-to-be-considered.md`: every
  question still waiting on him and everything put off.
- Pull requests **#19, #23 and #24** are out of date: what was still useful
  in them is in this file and in the leftovers list. He may close them
  without merging.

## Building, checking and delivering

- **The branch for LAN** is **`LAN-functionality-test`** (owner's name for it,
  2026-12-23). It is in both `if:` lines of `.github/workflows/ci.yml`; test
  zips are made only for `main` and the branches named there. Any other name
  must be added to both lines first, or he gets no download.
- **Delivering a test build:** push, wait for CI (about ten minutes), then
  send him the link to the run and the artifact's name. He downloads it from
  **Artifacts** at the bottom of the page. Once a pull request is open every
  push starts two runs; only the **push** run has the zip:
  `gh api "repos/damageinc86/subspace-eternal/actions/runs?branch=<b>&event=push&per_page=1"`.
- **CI** runs fmt, clippy with `-D warnings` and all tests on Windows and
  Linux. Run `cargo clippy --workspace --all-targets` yourself, not only the
  tests. CI's clippy is newer than the local one and has refused:
  `needless_range_loop` (loop over the slice instead), `chunks_exact(N)` with
  a constant (`as_chunks`), `x % n == 0` (`is_multiple_of`),
  `map_or(true, ..)` (`is_none_or`), `assert!` on a constant
  (`const { assert!(..) }`).
- **Pull requests:** `gh pr create` fails here. Use
  `gh api repos/damageinc86/subspace-eternal/pulls -f title=... -f head=<branch> -f base=main -F body=@file`.
  He **squash-merges on GitHub himself**: check that it is mergeable and give
  him the link.
- **Pushing:** `git -c push.negotiate=true push`.
- After a squash merge a branch's commits are never "in" `main`. Compare with
  `git diff origin/main...origin/<branch> --stat`.
- **His approved way of working for features:** brainstorm, design document,
  plan (in `docs/superpowers/`); you build every task yourself, tests first;
  one fresh reviewer on opus checks the whole branch; fix the Critical and
  Important findings, list the minor ones for him and in the leftovers.
  Small corrections go straight in, with a test and a screenshot.
- Zone crates are held in memory (`library`, `zones` in `main.rs`): a window
  that writes packs must set a flag that `main.rs` reloads on
  (`library_changed`).
- Everything clickable lights up under the mouse (`ui::hover_fill`); any new
  menu needs it.

## Checking screens yourself

Build with `cargo build -p client`, then run
`xvfb-run -a ./subspace-eternal` in `target/debug` with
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
- The folder the game runs from, with `logs/`, is **not** connected. Ask him
  to send the newest log, or to connect that folder.

## Base Duel, packs and graphics

How these work is in `docs/DESIGN.md` ("Map regions", "Base Duel bots",
"Extended graphics live in the arena pack"), and in the entries of
`docs/PROGRESS.md` from 2026-12-10 to 12-16.
