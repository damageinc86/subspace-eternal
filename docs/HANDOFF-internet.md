# Hand-off: playing over the internet

Written 2026-12-25, after the owner squash-merged LAN play (**#28**, ca2a0c8).
> **Finished** (merged as #31, 2026-12-29). The current hand-off is `HANDOFF.md`. What was
> built: `docs/DESIGN.md`, from "Internet play" on.

The other `HANDOFF-*.md` files describe older
projects (`HANDOFF-lan.md`: LAN play, finished but for the leftovers below).

**The owner's next job, in his words:** "start working on Internet multiplayer
(directory server, and server) in the most de-centralized way possible while
still retaining integrity of data."

Start with a brainstorm. Don't build before he has approved a design.

In this file, **decided** means the owner said it. **My view** is the last
session's advice: he hasn't seen most of it, and none of it is tested.

## Read first, in this order

1. `CLAUDE.md`: his standing rules. He is **not a programmer**: plain words,
   click-by-click steps. Behaviour is SubSpace/Continuum's unless he decided
   otherwise; ask about differences in the exact wording given there, and wait.
2. This file.
3. `docs/DESIGN.md`: "Goals" (2), "Licence", "Stats: no central billing
   server", "LAN play" to the end.
4. `docs/superpowers/specs/2026-12-23-lan-play-design.md`, above all "Does this
   fit the login later?" and "The door"; and `2026-12-24-lan-stats-design.md`.
5. `docs/leftovers-to-be-considered.md`: L1, L13, L16, L19, L23.
6. The end of `docs/PROGRESS.md`.

## What he has already decided

Don't ask these again.

- **Players run their own servers** from zone crates; a **directory server**
  lists them. LAN play was the first step to this.
- **Anyone can run a directory; the game can list several; no single party
  controls it.**
- Hosting must be as easy as a lobby in TF2 or Risk of Rain: click, pick, done.
  No settings files, no technical knowledge. Both ways: from inside the game
  ("Host Lobby"), and as a program of its own for a rented machine, one file to
  install, perhaps with a web page to manage it.
- Joining by address, by a join code to share, and from the list. Getting
  through home routers: the router opens the port by itself, both sides
  connect towards each other with the directory's help, or a relay passes it on.
- **Fights work the Continuum way**: each player's computer decides when he is
  hit. The server refuses what is impossible.
- **Our own modern encryption.** Real Continuum players joining was never asked
  for.
- **LAN history never goes online**: not to a profile, server or ranking, and
  not linked to a login. The online record is a separate one that starts empty.
- No security chip, no online time stamps, no key locked to a Windows account,
  no "moving seal key". He decided these for LAN records; ask before proposing
  any of them for online play.
- **Linux and Mac** versions will come: build nothing that only works on Windows.
- A beacon's settings are locked in when the crate is built: no `?set` inside.
- Kills on bots count apart from kills on people.
- **Lag limits: ask before building** (L19). He wants to think them over, more
  so for online play.
- Our licence (AGPL) means every server must tell its players where the source
  code is, for example with `?source`.

## The question to settle first

Two of his wishes pull against each other, and he should hear so plainly:

- On 2026-12-23 he took a developer friend's advice: login through a ready-made
  OAuth server, which gives the game a pass valid for a few minutes when it
  enters a server. In the design this **replaced** the older idea of a key on
  the player's own computer as his identity.
- Now he wants it as **decentralized** as possible. A login server is a centre:
  somebody runs it and pays for it, can shut people out, and when it is down
  nobody can log in.

| | How | For | Against |
|---|---|---|---|
| **A. Own key** | The game makes a secret key the first time. Each server knows the player by it. | No centre at all; nobody to run or pay; LAN play already works this way | Lose the key and you lose yourself, unless it was backed up. Anybody can make a hundred, so bans are weak. Names aren't unique across servers |
| **B. Login server** | One account; short-lived passes | Easy to understand; a lost password can be reset; bans hold better | A centre, with everything that means |
| **C. Own key, logins on top** | A, and a player *may* link his key to an account. A server chooses whether it asks for one, and which login servers it trusts | Works without any centre; a league or strict zone can ask for more | More to build and to explain |

**My view:** C, building A first. It keeps his friend's advice as something a
server can ask for, not something everybody depends on.

Whatever he picks:

- **Don't use the LAN key online.** `player.key` is for LAN games by his
  decision. Online needs one of its own, with a backup a normal person
  understands (words to write down, or a file) and a way to a second computer.
- Players should see each other's name and a short label for the key, never
  the key itself. Think about whether servers can follow one player from zone
  to zone, and ask whether he wants that.
- `Who::Pass` is already in the messages (`net::msg`) and refused today
  (`server::room::admit`), so B or C fits in without a new way in. A pass must
  be valid for one server only (its certificate's fingerprint).

## What "integrity" can and can't mean

Tell him this early, so the design promises nothing false. There are four
different things:

1. **Nobody changes it on the way.** Solved: everything is encrypted, and a
   server is known by its certificate's fingerprint. The directory must carry
   that fingerprint, or the first visit can be faked.
2. **Nobody changes it afterwards.** Solved for LAN: `server::chain`. Entries
   that each hold the fingerprint of the one before, signed by the players
   there, recounted by every player's game, with copies and notes that catch a
   host who cuts his record short. The same machinery fits online.
3. **It was true in the first place.** Can't be solved fully by anyone who runs
   servers he doesn't control: a host with a changed game can lie while people
   play, friends can sign each other's invented matches, and since each
   computer decides its own hits, a changed game can refuse to die.
4. **A ranking over many servers.** It adds up 3, and with free keys anybody can
   invent opponents. **My view:** each zone keeps its own record, players
   choose which zones to trust ("trusted zones" is in DESIGN already), and
   there is no world ranking at first.

No blockchain or shared ledger is needed: 2 is solved without one, and one
wouldn't help with 3 or 4. If he asks, explain it like that.

## The directory

**How the original did it** (seen in the reference folder on 2026-12-25):

- A zone announces itself to **several** directory servers: ASSS's
  `directory.c` reads a numbered list of them and sends an update every 60 s.
- Directories **copied from each other**: `dirserver` in
  `sharvil-subspace-tools.zip` has `UpstreamServers`, "a list of directory
  servers to mirror", asked every 60 s, and its own lists of banned names and
  addresses. A zone's name was held by a password for a day.
- Zones also told each other about their arenas and players: `peer-protocol`.

So "several directories that mirror each other" is the original's way, and
decentralized already.

**My view**, to work out with him:

- Every listing is **signed by the zone's own key** and runs out after a few
  minutes. Then a directory can pass on or leave out a listing but never forge
  or change one, and it doesn't matter from whom one gets it.
- Directories mirror each other. The game asks several at once and merges.
  It ships with a short list that players can add to.
- A directory is one small program without accounts or a database to look after.
- Joining by address or code works with **no directory running at all**.
- Each directory's owner bans on his own list only.
- Finding servers with no directories whatsoever (a DHT, as BitTorrent has) is
  possible. It still needs known addresses to start from, is slower, easier to
  flood, and shows every host's address. Offer it as a later addition.

**Somebody still has to run something:** at least one or two directories, and
a relay, for the first start. Ask who. A relay carries whole games, so it costs
traffic; look up current prices before you name any.

## What the code has today

Everything for a zone over a network works, on a LAN:

| Where | What | Online |
|---|---|---|
| `net::quic` | Encrypted UDP (`quinn`): datagrams for positions, one ordered stream for the rest | **IPv4 only.** At most 128 connections |
| `net::cert` | The server's own certificate; its fingerprint is the server's identity | Ready |
| `net::player` | The player's key, proved anew on each connection | LAN only by decision; a second key can use the same code |
| `net::msg` | All messages, `PROTOCOL` 11. Every version must match exactly | Ask how strict to be once strangers' servers run older versions |
| `net::clock`, `net::memory` | Clock sync; a network in memory with delay, loss and reordering | Ready. Use it for long delays too |
| `net::discovery` | Finding beacons by broadcast | LAN only |
| `server::door`, `room`, `Beacon` | Way in, files, one thread for each arena, relaying, refusing nonsense | A room holds 128. Floods are limited, not meant for attackers |
| `server::book`, `records`, `chain`, `chain::sum` | Scores, records, signatures | Ready to be used for a separate online record |
| `client/src/lan/host.rs` | **The game a server runs** | See the first point below |
| `client/src/lan/{session,witness,copies,notes,download,place}.rs` | The player's side | Mostly as it is |

**What stands in the way:**

- **The server can't run without the game program.** `lan::host`, `lan::zone`,
  `lan::recorder`, `lan::files`, `game::Game`, `zonecrate`, `library` and
  `arena_builder::pack` are all in the `client` crate, which draws with
  macroquad. `server/src/main.rs` and `directory/src/main.rs` are ten lines
  that say "not yet". These parts must move to a crate without a screen (the
  LAN design calls it `zones`; it was never made). Playing alone and LAN play
  must stay exactly as they are.
- **Nothing gets through a home router yet.** LAN beacons listen on the first
  free port from 7650.
- **It has only run on a LAN and in tests.** Stage 5 of LAN play (bad
  connections, several beacons) wasn't done. With 50 to 200 ms between players
  it matters: how other ships are moved, late shots, the 30 s silence limit.
  The tests can do this now, before anything online exists.
- **Everybody is sent every position.** ASSS sends less to those far away.
  Fine at home; measure what 40 players need going up on a home line.
- **The host sits at his computer.** Bots, resets and putting back records are
  done by the player who holds the beacon's secret. A rented machine has nobody
  there: who are its operators, and how do they prove it?
- **No kicking, banning, muting or password.** ASSS has them; strangers make
  them necessary.
- **Joining downloads files from the host.** The limits are there (kinds of
  file, folders, 64 MB a file, 256 MB a zone). Strangers' files deserve another
  careful look, and perhaps a question before the first download.
- A player's address is seen by the host, and a home host's address by
  everybody who sees the list. Say so to him.

## Questions for the owner

One at a time, with your advice; first check what his opening message says.

1. **Identity: A, B or C above?** This decides the most.
2. **What must be true about online stats?** Each zone its own record, or
   something that follows the player from zone to zone?
3. **Who runs the first directory and relay?** Does he have a rented machine,
   or want one? (DESIGN names vultr.com as an example.)
4. **Which comes first:** friends joining a game hosted at home by code, or a
   server on a rented machine? My view: the first, as it needs the least, and
   the router problem shows at once.
5. **How many players** in a zone at most?
6. **Who may do what** on a server without a host sitting at it?
7. **Lag** (L19): what happens to a player with a bad connection?
8. **Can he test from two different internet connections?** Two computers in
   one house don't show router trouble. A phone's hotspot for one of them does.

## A possible order

My view. Each stage ends in a test build.

1. **Long distances, in tests.** What happens at 100 and 200 ms with loss; fix
   what looks wrong. Also IPv6.
2. **The server without a screen:** the `zones` crate, then a server program
   that runs a crate, on Windows and Linux. LAN beacons use the same code.
3. **Playing with a friend over the internet:** by address, then through
   routers, then a code to share.
4. **Identity**, as he decided, and the online record.
5. **The directory** and the list of online zones; mirroring; the relay.
6. **Running a public server:** operators, bans, `?source`, managing it from the
   game or a web page.

It is several projects. Agree on the whole in one short design, then make a
design and a plan for each stage.

## To look up before choosing

None of this was looked up for this file:

- Getting through routers with QUIC: what `quinn` offers now, and ready-made
  parts such as `iroh` (QUIC, hole punching, relays anyone can run) and
  libp2p. How they fit our own certificates, how big they are, their licences.
- Opening ports by itself: UPnP, NAT-PMP and PCP libraries, and how often
  providers put several homes behind one address, where it can't work.
- How decentralized games and networks handle lost keys, name squatting and
  floods of fake servers. Minetest/Luanti's and Xonotic's server lists, and
  Matrix, Nostr and Bluesky's identities are worth a look.
- For B or C: ready-made login servers and their upkeep; RFC 8707 and 9700.
- Attacks through our own servers: nobody may use one to flood a third person
  (answers no larger than the question until an address is proven).

## Reference sources for it

In `Documents\subspace-eternal\reference\` on his PC. Licence rule: GPL code
may be ported with its notices; without a licence, facts only.

| Source | Look at |
|---|---|
| `grelminar-ASSS.zip` (GPL) | `src/core/directory.c`; `net.c`, `game.c`, `lagdata.c`, `lagaction.c`; `capman`, `auth_ban.c`; `doc/new-biller-prot.txt` |
| `SubspaceServer-Gigamon.zip` | `src/Core/Modules/DirectoryPublisher.cs`, `AuthBan.cs`, `Persist.cs` |
| `sharvil-subspace-tools.zip` (GPL v3) | `dirserver/`: `config.txt`, `Peer.h`, `ZoneList.h`, `proto/dirserver.proto` |
| `snrrrub/` (no licence: facts only) | `directory-protocol`, `peer-protocol`, `billing-protocol` |
| `SSCD.zip` | `dir_server.c`, `dir_client.c`, `dirdata.c` |
| `SSCB.zip`, `sius-biller-master(ZacharyRead)/` | What a central account server did: accounts, squads, bans, chats |
| `Catid_bots_dir_server_etc.zip` | `dirserver02/04` |

## Where things stand

- `main` is at **ca2a0c8** (#28) before this hand-off. Its content is the same
  as the last commit of the LAN branch, which passed all checks on Windows and
  Linux. `main` itself wasn't built then (see `[skip ci]` below); merging this
  hand-off builds it. **Check that it did.**
- Version **0.0.1**; the test download is
  `subspace-eternal-v0.0.1-windows-x86_64`.
- The owner tested the last LAN build on 2026-12-25: "that worked great".
- **Left over from LAN play:** stage 5; L16 (a watched player's delay reads 0),
  L18, L19, L20, L22, L23. Start none of them without his word; stage 5 is
  worth proposing as the first step here.
- **Paused, merged:** Warzone Flagging bots (`docs/WARZONE-BOTS.md`), Base Duel
  bots (DESIGN).
- Pull requests **#19, #23 and #24** are out of date. He may close them without
  merging (Q13).

## Building, checking and delivering

- **Branch.** He names branches himself: ask, or offer `internet-multiplayer`.
  Test zips are made only for `main` and the branches named in the two `if:`
  lines of `.github/workflows/ci.yml`. **Add the new name to both lines
  first**, or he gets no download.
- **`[skip ci]` and squashing.** GitHub puts all commit titles of a branch into
  the text of the squash. One `[skip ci]` in there and `main` isn't built: that
  happened with #28. Tell him to empty the description box, or use
  `[skip ci]` in no commit of the branch.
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
- **Two copies on one computer** play a real LAN game (Linux, two `xvfb`
  screens): `SSR_DATA_DIR` gives each its own identity, `SSR_LAN=beacons`,
  `SSR_LAN_DEPLOY=trench`, `SSR_LAN_JOIN`, `SSR_LAN_NAME`, `SSR_LAN_SPOT`.
- **Long random games:** `an_honest_host` in `client/src/lan/session.rs`, with
  `FIRST`, `SEEDS` and `TICKS` set. Run it after any change to messages, rooms
  or records: it found faults that nothing else did.
- **Session logs** never hold keys, secrets or passes.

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
  - `snrrrub/`: the original's protocols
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
