# Warzone Flagging bots: how we got here, and what is next

Written 2026-12-23, when `warzone-flagging-bots-v1` was ready to merge.
This is the overview. The exact rules and numbers are in `docs/DESIGN.md`
(three sections starting "Warzone Flagging bots"), the session notes in
`docs/PROGRESS.md`, and the chat commands in `docs/warzone-bot-team-chat.md`.

## Where it stands

A set of 16 bots, 8 a side, plays the Warzone flag game on its own or with
humans: they collect flags, carry them to a base, defend it, attack the
enemy's, and talk about it on team chat. After the last build the owner said
it "seemed to play a lot better than before".

**To play it:** a zone or arena in Warzone mode, with the "Warzone Flagging
(16)" set (Zone Admin > Bot settings > Warzone Flagging). The map needs a
pair of named regions for each base, made in the map editor: `BM_01` at the
base's mouth and `FR_01` in its flag room, then `BM_02` / `FR_02`, and so on.

**What they do now**

| | |
|---|---|
| Finding the way | Corridors, doors, tight gaps; warping out instead of flying out of a long base |
| Attacking | A captain picks one of four plays: rush, meet and go in together, one sneaks in and the others attach to him, or noise at the door while a cloaked ship takes the flags. What works comes back more often |
| Inside an enemy base | Hold a corner when outnumbered and help is coming, get out when alone and hopeless, regroup before the flag room |
| Defending | A few guards from the moment flags come home; stands at corners all the way in, given up one at a time; one or two hunt whoever slips past; mines; coming in behind the attackers |
| Under attack | Two or three go for the enemy's base while most of the enemy is in ours |
| Fighting | See shots coming and dodge, lead and bank their shots, weigh damage against energy, share targets |
| Gear | Cloak, stealth, X-radar, antiwarp, portals, rockets, decoys, bricks, repels, bursts, thors, greens |
| Talking | Calls on team chat, orders from humans, "how is base?" |

**Checks at this point:** all tests pass on Windows and Linux. The bots cost
0.3-0.5 ms of the 10 ms a game tick has (our own limit is 2).

## How we got here

Each step came from the owner playing and saying what was wrong.

| Step | What he saw | What was behind it | What changed |
|---|---|---|---|
| 1. Finding the way | Bots stopped at the base's mouth | Routes were forgotten at every door change | Base Duel's pathfinding, taught about doors |
| 2. Teamwork | Attack and defence "sorely lacking" | Bots hardly fired or attached | Fighting stances, attaching, rushes, taking bases over |
| 3. Defence in depth | No lines to fall back on | Everybody guarded the flag room | Lines from the entrance in; a teammate called by name always attaches |
| 4. Even start | One team came in first | Bots came in one every 3 s | Both teams on the same tick |
| 5. A pilot's head | A guard let himself be bombed | No idea of shots in the air | Forecast, dodging, fire control: 479 kills to 170 against the version before |
| 6. Base watch | Everybody followed the carriers in | Guards only took posts near the room | Up to four break off at once; chat calls; cloak, antiwarp, portals |
| 7. Making a stand | They ran all the way to the flag room, and nobody hit back | One enemy past a line broke it for all; attackers were stuck behind the enemy | Stands every 70 tiles, hunters, raids |
| 8. The captain | "Still not very dynamic" | His log: two minutes without a kill, up to seven bots after one enemy, jobs changing every half second | Four plays, warping out, flanking, mines, greens |
| 9. The guides | "Did you consult the two guides?" | | What was left in them tried out on his `egfl` map |

Some numbers, bots against bots in 30-minute matches on his Redstar map
(two matches before and two after, same starts):

| | Before | After |
|---|---|---|
| Deepest attacker, share of the corridor still ahead of him (step 7) | 37-41 % | 50 % |
| Somebody in the enemy's base while half of them are in ours (step 7) | 0-4 % of the time | 55-56 % |
| Time in lulls of over 20 s without a kill (step 8) | 1034 and 936 s | 715 and 683 s |
| Longest lull (step 8) | 249 and 194 s | 103 and 95 s |
| Four or more bots after one enemy (step 8) | 47 and 73 s | none |

On `egfl` (four bases) the last two matches had 534 and 507 s in lulls, the
longest 57 and 42 s, and three wins between them.

## What was considered

**Tried team against team** (one side with it, one without; four matches
each on `egfl`; a close result counted for the guides, as their authors were
veterans of the game):

| Idea | Kills with / without | Share of the flags | Result |
|---|---|---|---|
| Strike a thinly guarded base at once | 1684 / 1635 | 57 % | In |
| Get out when nearly alone and outnumbered | 1664 / 1589 | 52 % | In |
| Greens after every death | 1463 / 1387 | 43 % | Only where ships start with fewer than 20 greens |

These are small differences: with nothing changed at all, one side had 55 %
of the flags over two matches. Greening with bare ships came out even in the
two matches tried, so it is in on the veterans' word, not on proof.

**Left out, and why**

- *Saving repels, bricks and thors for the big moment:* only about 1 green in
  230 is a repel here, and a thor is ten times rarer. Bots use what they find.
- *Changing ships during the game:* the set is a mix of ships already.
- *Bombing through walls and holes:* needs good spots marked on each map.
- *Three-team tactics, points at ten-minute marks:* there are two teams, and
  no league scoring.
- *Staying away from base with the last flag:* the win comes when the
  last flag has dropped, not by carrying it, so there is nothing to wait for
  elsewhere.

**Dropped on the way:** four fixed lines (steps of up to 500 tiles were a
rout, not a retreat); two early guards at three quarters of the flags (now
the base watch); one fixed way of gathering before every attack (now the
captain's choice).

## What could come next

Waiting for the owner's answer:

- Should the game itself forbid warps and portals within 70 tiles of the
  start? Bots keep to it, humans need not. (Q14 in the leftovers document.)
- What "swinging" means to him. For now: recharge on the anchor, then let go
  so that his speed throws you forward. (Q15.)

Known weak spots:

- **Lulls.** Between a quarter and nearly half of a match is still in stretches
  of over 20 s without a kill. Carriers wait minutes for their flags to drop, and
  a long corridor takes over a minute to fly.
- **Job changes.** About one in five still comes within a second of the last,
  mostly bots swapping whom they chase.
- **Attaching under antiwarp.** Bots keep trying where the enemy's antiwarp
  forbids it (some 140 times in ten minutes). Going for the ship that has it
  up would be smarter.
- **Portals** mostly serve to escape. Coming home by portal to a raided base
  works in tests but was not seen in the matches measured.
- **A match that went to sleep.** One match in 28 on `egfl` (30 minutes, start
  81): 17 flags picked up where 30-70 are usual, a quarter of all time spent
  going for flags, attackers seldom past the entrance. The same start came out
  normal six times after that; the cause was not found. If it shows again,
  play with `--plans --lulls`.
- **A wait at the enemy's mouth** of some 15 s was seen once in six matches of
  step 5; the cause was not found.

Ideas:

- Marked spots on maps, for bombing through walls and for ambushes.
- Learning which plays work against the human in the game, and keeping it
  from one round to the next (the captain forgets when the game ends).
- Skill levels that differ in teamwork, not only in aim and reflexes.
- Different characters: a careful guard, a reckless rusher.
- Tricks meant for humans, such as decoys to feign a big attack. Matches of
  bots against bots can't tell whether these work.
- Changing ships when the team lacks one.
- Three or more teams.
- The same thinking for other flag modes.

## For whoever works on this next

All in `crates/bots/src/`:

| File | What it decides |
|---|---|
| `warzone_live.rs` | The team's plan, twice a second: who does what |
| `warzone_captain.rs` | Which play, when to go, when it has failed |
| `warzone_lines.rs` | Stands, when to give one up, how many raid |
| `warzone_tree.rs` | Attaching, rushing, what to do after a capture |
| `warzone_team.rs`, `warzone_map.rs`, `warzone.rs` | Basic roles, finding bases, chat orders |
| `warzone_sense.rs`, `warzone_dodge.rs`, `warzone_aim.rs`, `warzone_fight.rs` | One pilot: what he sees, dodging, shooting, moving |
| `warzone_items.rs`, `warzone_greens.rs` | Gear and greens |
| `warzone_nav/` | Finding the way |

- **Start from a session log.** The biggest finds of step 8 were in the
  owner's, not in our own matches.
- **Measure before and after**, on the same starts, and try a new idea on one
  team only. Two matches are not enough to tell a small gain from luck.
- **The match tester** plays and measures bot matches, and tries an idea on
  one team only: `docs/WARZONE-MATCH-TESTER.md`.
- **Not in the repository:** the owner's maps (`redstar.lvl` with his regions,
  `egfl.lvl`) and the two strategy guides. Ask him for them.
- The bots must stay above what they are now: his standing wish is that the
  base behaviours are built on, not taken apart.
