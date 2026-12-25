# LAN play: design

Status: **approved by the owner, 2026-12-23**, with his changes worked in. Branch `LAN-functionality-test`.
Part 1 is for the owner, in plain words. Part 2 is for the builder.

Marked **(owner)**: he decided it. Marked **(my call)**: chosen for him, his
to change.

## Why

Players running their own servers from zone crates, listed by a directory
server, with a login that belongs to no single game server (owner). LAN play
is the first step and must carry over to that without being rebuilt.

**It has failed if** hosting needs a settings file or technical knowledge, if
playing alone changes in any way, or if joining a game ever costs somebody a
file of their own.

**Not in this project:** play over the internet, the directory server, the
login, a separate server program, real Continuum players joining, handing the
game to another computer when the host leaves, passwords on a LAN game.

---

# Part 1: what you see

## Deploying

```
DEPLOYMENT
  Deploy LAN beacon
  Currently deployed LAN beacons [1]
  Export beacon                          (still "Coming soon")
```

- **Deploy LAN beacon** (owner) replaces "Live deployment". It lists the zone
  crates in your Storage Depot, then the built-in zones (my call: they need no
  download, so they are the quickest test). Choosing one starts it at once.
- **Currently deployed LAN beacons [#]** (owner) lists what you're running:

```
  Warzone Night     3 players     [Shutdown LAN beacon]
  Address for friends: 192.168.1.20:7650
```

- **[Shutdown LAN beacon]** asks "Do you really want to shut down this LAN
  beacon? [Yes] [No]" (owner). Yes sends everybody in it back to the hangar
  with the message "The host shut down this LAN beacon."
- Several beacons can run at once (owner: "[#]").
- A beacon runs the crate as it was made (owner). Any crate will do: one on
  your Local Zones list, or one you just built and never used, offline or on
  a LAN. Deploying it as a beacon doesn't change your Local Zones list. A
  crate edited while its beacon runs is used from the next deployment.
- **Every arena of the zone keeps running** (owner), from deployment to
  shutdown, bots and all, also when nobody is in it. People jump in and out.
- Quitting the game with beacons running warns first: "This also shuts down
  your LAN beacons (3 players inside). Quit? [Yes] [No]" (my call).
- Going to the hangar, flying another zone or opening a menu does not stop
  your beacons.

## Joining

```
LOCAL VS.
  Warzone Night     host: Dave     3 players     1 ms
  Enter an address...
```

- Beacons on your network appear by themselves, your own included. You enter
  your own zone here, like everybody else (owner).
- **Enter an address...** is for networks where they don't appear.
- The first time, the game asks for your player name; the Local VS. window
  shows it and lets you change it (my call). If the name is taken in that zone you become
  "Dave (2)" there.
- A different version of the game is listed greyed out, with "Different
  version: 0.0.1".
- People can join at any time. As in the original, somebody arriving during
  the game doesn't see shots or mines already lying there; flags, scores,
  bricks, doors and greens are right.

## What joining downloads (owner)

The joining player ends up with the same folders and files the host built the
zone from:

```
crates\Warzone Night.crate
arenas\redstar\redstar.arena
conf\pub\pub.conf
maps\red\redstar.lvl
library\modes\my warzone.mode
library\packs\...                 if the mode uses a picture pack
extended graphics\red\won.png     each picture the arena uses
```

- They show up in the arena builder, Game mode builder, Game mode editor and
  graphics editor as they do for the host.
- The host's **real original files** are sent. If the host moved or deleted
  one, the copy inside the arena pack takes its place.
- Built-in maps, settings and modes are not copied; everyone has them.
- The crate waits in Storage Depot, like a newly built one. It is not put on
  Local Zones until the player deploys it there himself (my call).
- Bots are not downloaded: they fly on the host's computer.

**Keep both** (owner). If a player already has a *different* file at that
place, his stays exactly as it was. The host's goes beside it with the host's
name, such as `conf\pub (Dave)\pub.conf`, and the downloaded arena points
there. Coming back later:

| The file he got from this host | What happens |
|---|---|
| still the same as the host's | nothing is downloaded |
| host changed it, player didn't | it is updated |
| player changed it | it is his now: kept, and the host's new one goes beside it |

If a download is cut off, nothing is put in the folders.

## Playing

- **Fights work the Continuum way** (owner, choice A): your computer flies
  your ship and decides when you are hit. The host passes it on and runs
  flags, greens' seeds, doors, bricks, the game mode, scores and the bots.
- Somebody with too much lag is moved to spectator, as in the original
  (owner): by default when his delay averages over 600 ms.
- Only the host has Zone Admin, `?set`, `?bot` and similar commands (my call).
- Menus, chat and Esc never stop the game for the others.
- When the host's game closes or crashes, the others see "Connection to
  server lost" and return to the hangar.
- Windows asks the **host** to allow the game on the network, once. The game
  says so before it happens and shows which button to press. Joining should
  not need it; the first test shows whether that is so.

## Does this fit the login later? Yes

Entering a server is two steps: the **door** (who are you?) and then the
**game**. Choice A is only about the game. On a LAN the door accepts a name.
Online, it will ask for the short-lived pass from the login server instead.
Nothing behind the door changes.

Two rules for the pass, so a dishonest host can't use yours: it is valid for
**that one server** only, and for a few minutes. The game server only *checks*
passes; it never sees a password. Somebody must still run the login server;
who that is, and whether servers may accept more than one, is for the online
project.

The earlier plan, where a key on the player's own PC is his identity
(`docs/DESIGN.md`, "Stats"), gives way to this login. Signed stats can stay.

What A costs online: a changed game can cheat more easily than when the host
decides. The host therefore refuses impossible things (below), as the
original's server did.

## The order of building

Each stage ends in a test build.

1. **Two ships.** Deployment and Local VS. menus, player name, firewall help,
   chat, and ships that see each other fly in the built-in SVS zone. *Test on
   two computers: this is where firewall and wifi trouble shows.*
2. **Fighting.** Weapons, hits, deaths, greens, doors, bricks, attaching.
3. **Your zones.** Downloading crates with the full folder structure.
4. **The whole zone.** Flags, game modes, Base Duel, several arenas with
   `?go`, extended graphics, bots, host's commands.
5. **Finishing.** Long sessions, bad connections, lag limits, several beacons.

---

# Part 2: for the builder

## Approaches

**Who decides** (owner chose A):

| | Trades | |
|---|---|---|
| A. Each computer owns its ship | most work; easier to cheat; own ship reacts at once at any delay | **chosen** |
| B. Host decides | least work; own ship lags online without prediction | |
| C. Lockstep | tiny traffic; everyone waits for the slowest | |

**Transport** (my call):

| | |
|---|---|
| **`quinn` (QUIC)** | **Chosen.** Encrypted; unreliable datagrams for positions and ordered streams for the rest and for files; the server has a key of its own that a login pass can be bound to. Needs tokio. MIT/Apache-2.0 |
| `renet` + netcode | Lighter, but its connect tokens need a secret shared by the token issuer and each server. That doesn't suit servers run by strangers |
| Continuum's own protocol, encryption and keygen (snrrrub) | Only useful if real Continuum clients must connect. Its encryption is old, and those files state no licence (facts only) |

From snrrrub and the other sources we take **rules**, not bytes: which events
are reliable, clock sync, position timing, and a zone's directory entry (name,
description, players), which our LAN listing mirrors.

## Parts

| Crate | Holds |
|---|---|
| `zones` (new) | What reads and writes zones without a screen, moved out of `client`: `zonecrate`, `library`, `arena_builder/{pack,zip,maps}`, mode files, conf folders, bot files. None use macroquad today, but some lean on client modules (`game`, `freeze_log`, `mode_editor`): untangle while moving |
| `net` | Messages and their byte format, protocol version, `Link` (send/receive, reliable or not), quinn link, in-memory link with seeded delay, loss and reordering, LAN discovery, clock sync |
| `server` | `Beacon`: arenas, players, the door, relaying, flags, modes, bots, files. A library; no screen, no macroquad |
| `client` | Menus, the joined game, placing downloads |

- A beacon runs on its **own thread** with its own 100 Hz clock, so dragging
  the window or a slow frame doesn't stop it. A panic ends that beacon, is
  logged, and doesn't take the game down.
- The host's player connects to it over the network code on `127.0.0.1` like
  anybody else: one path to test.
- `sim`, `modes` and `bots` get no sockets and no new dependencies.
- Playing alone keeps using `Game` as it is.

## The world with several owners

- `World` learns which players this computer **owns**. Default: all, and then
  every result must be identical to today (compare the existing deterministic
  tests before and after).
- Owned: the client owns its player; the server owns its bots.
- A player who isn't owned is moved forward but never controlled, damaged,
  killed, prized, warped, or sent through wormholes by this `World`. Weapons
  still collide with and explode on him, without damage.

| Thing | Decided by | How it travels |
|---|---|---|
| Position, energy, toggles, bounty | owner | datagram |
| Shot fired | owner | datagram, with the position; mines to everybody |
| Hit | the one hit | not sent as such; damage totals go along for the stats |
| Death | the one who died, naming killer and bounty | reliable; server adds points and death prize |
| Picking up a green | owner | told to all; server hears it |
| Green and door seeds | server | reliable, with their tick |
| Bricks | owner asks, server places | reliable |
| Flag touched, dropped | owner asks, server decides | reliable |
| Attach, detach, ship, team, spectate | owner asks, server decides | reliable |
| Mode: rounds, warps, countdowns, scores, stats | server | reliable |
| Chat | server passes on by kind | reliable |

The death prize must no longer come from the local random stand-in in
`World::kill`; the server picks it.

**Numbers from the reference sources** (nullspace unless named):

- Position every `Misc:SendPositionDelay` ticks (SVS 10, Trench 13), at least
  5 apart; every 50 while dead, every 100 while spectating; at once when
  firing. A timestamp always moves on by at least 1.
- Position in whole pixels, speed as `i16` pixels per 10 s, 40 directions.
- An older position than the last is dropped, but a shot in it still counts
  (ASSS `handle_ppk`).
- On arrival: move the ship ahead by the delay, tick by tick, then slide to it
  over 200 ms; jump if 4 tiles or more away, or if it just warped.
- Shots start at the sent position and are moved ahead by the delay.
- Clock sync every 5 s: difference = round trip * 3/5 + server time - own
  time; averaged. (Nullspace counts differences up to 10 ticks as 0. That
  suits clocks that already agree; ours start at unrelated numbers. Only the
  quickest answers are averaged: one read during a slow frame looks late.)
- No data for 30 s: disconnected (ASSS `Net:DropTimeout` 3000).

`Game::advance` drops time on a slow computer: when joined, sync again at once
instead of drifting. ASSS limits who gets a position by distance to save
traffic. On a LAN send all, but keep the choice in one function.

**Joining** order: version and name (the door) -> file list -> missing files
-> "Entering arena" -> your id, everybody's ship, team, name and points,
settings, seeds and present greens, door state, bricks, flags, mode state ->
playing. No list of weapons, as in ASSS.

Every arena of the crate runs from deployment to shutdown (owner). Give each
its own thread, and log the time its ticks take: several arenas with bots are
the heaviest thing this program does.

Lag limits (stage 5) follow ASSS `lagaction.c`: `Lag:PingToSpec` 600,
`Lag:SpikeToSpec` 3000 and its other settings, with ASSS's defaults.

**Refused by the server:** positions off the map or not a number the format
allows, weapons above the ship's maximum, a flag touched far from its place,
deaths of players one doesn't own, messages out of turn, floods. Refuse and
log; disconnect only on malformed messages.

## The door

```
Hello { protocol, game version, who: Guest(name) | Pass(bytes) }
trait Door { fn admit(&self, hello) -> Result<Identity, Refusal> }
```

LAN uses a door that admits guests. `Pass` is in the format from the start and
refused with "This server doesn't take logins." `Identity` carries a name and
an optional account id; everything else uses `Identity`, never the name as a
key. The host's own player is recognised by a random secret handed over inside
the program, not by address or name.

Each server has a self-signed certificate, kept between runs. Its fingerprint
is the server's identity: discovery and later the directory carry it, and a
pass will name it as its audience (RFC 8707, RFC 9700). For a typed address
the fingerprint is remembered at the first visit. On a LAN this keeps out
listeners, but not somebody who pretends to be the host; say so in DESIGN.

## Finding each other

- Fixed UDP port 7649. While Local VS. is open, the client asks by broadcast
  on every network adapter every 2 s; each host answers the asker directly
  for all its beacons: name, host, players, port, version, fingerprint. Gone
  after 6 s without an answer.
- Answers go to the asker only, so joining should need no firewall rule.
- Each beacon takes the first free UDP port from 7650. The address shown is
  that of the adapter with a default route.
- Host check: if no request ever reaches the port, the Deployment window
  suggests the firewall steps.

## Downloads

**At deployment** the host collects a file list, kept in memory: path under
the game folder, size, SHA-256. Sources: the crate; for each pack its
`arenas\<folder>`, settings, map, mode, picture pack and used pictures. Match
a crate's pack to `arenas\` by its own name; not found: `arenas\<name>\`.

**`from` paths.** Today `from settings` and `from mode` hold a full path when
the file is on disk, showing the Windows user name and breaking "Overwrite
existing file" elsewhere. Write them relative to the game folder; read old
full paths by the part from `conf\` or `library\` on. The host sends packs
with cleaned paths; his files on disk change only when he next saves them.

**Placing**, all or nothing (as `arena_builder::manage` does with rollback):

1. Receive into a temporary folder, check sizes and SHA-256.
2. Decide each file: missing -> put it; same -> skip; different -> by the
   table in Part 1, else keep both.
3. Keep both renames the *folder* for conf, maps, arenas and pictures, and the
   *file* for crates and modes: ` (Dave)`, then ` (Dave 2)`.
4. Repoint what names the renamed thing: the pack's `from`, the mode's
   `settings folder`, `map folder` and `graphics`, the graphics list, and the
   crate's packs. Traps: a renamed mode needs its `name =` changed too, since
   `manage::update_mode` finds packs by mode name; an older pack's graphics
   hang on the map's `folder/file`, so turn them into the pack's own list
   first.
5. Write `lan-downloads\<host id>-<zone>.txt`: per file the host's SHA-256,
   where it went, and the SHA-256 as written. This drives the table.

The **game itself always plays the host's bytes**, never the placed copies, so
a rename or an edit can't make two computers differ.

**Safety.** Accept only the folders above and `.crate .arena .conf .lvl .mode
.txt .lvz .png`; build paths from checked parts (no `..`, drive, `:`, control
characters, trailing dots, Windows' reserved names; letter case ignored).
Limits: 64 MiB a file, 256 MiB and 2,000 files a zone, and the same when
unpacking (settles leftovers F13's size limit and F21). Parse every file with
the normal readers before placing it. The host's name is cleaned before it
becomes part of a folder name.

## Session log

Deploy, shutdown, port, discovery asked and answered, join steps with times,
refusals with reasons, each file placed, skipped or kept beside, leaving and
why, sync changes, and every 10 s beside the heartbeat: delay, loss, players.
Never certificates' keys, secrets or passes.

## Tests

- Singleplayer unchanged: existing suites pass, and a recorded match gives the
  same result before and after the ownership change.
- Every message survives encode and decode; random bytes never panic.
- Server and two clients in one test over the in-memory link, with 0 and
  150 ms delay, 5 % loss and reordering: ships agree within a few pixels after
  settling; each death is counted once; flags have one holder.
- Placing: each row of the table, keep both with every rename, two arenas from
  one settings file, cut-off download, hostile names, Base Duel reopening in
  the builders, and the host's and joiner's trees compared file by file.
- One real quinn connection over `127.0.0.1` in CI on Windows and Linux.
- By the owner: two computers, at stage 1 and after.

## Left to the builder

Message layout, module names, buffer sizes, and how `zones` is split, as long
as the rules above hold. One plan per stage.
