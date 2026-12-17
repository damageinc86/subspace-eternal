# Base Duel bot teams: design

Owner: damageinc86. Written 2026-12-15. Branch `base-duel-bots-behavior-test`.
Status: **waiting for the owner's approval.**

## Intent

The owner wants Base Duel to be playable and testable alone: bot teams
that play the mode properly, with the owner flying with them or against
them. Their brains follow the Devastation Base Duel bot in **My-Marvin**
(jonpad01, `https://github.com/jonpad01/My-Marvin`, also in the owner's
reference folder as `baked-cake-marv-master.zip`). They are built from
the zero parts this game already has (plushmonkey's zero, MIT).

This branch is **Base Duel bot teams only** (owner, 2026-12-15). Testing
happens in the **Game mode builder** first (owner, 2026-12-15).

## Goals

- Bots that play a whole Base Duel match: they wait in the middle, warp
  in on `.startbd`, fight through the base, touch the enemy tile, defend
  their own, respawn and re-attach, and play round after round to the
  end of the match.
- Two roles per team, as in Marvin: one **anchor** and the rest
  **rushers**.
- Mixed teams: the owner on freq 0 with bots, or watching / fighting
  bots on both teams.
- Bots set up from the Game mode builder after a scan.

## Non-goals

- Bots in arena packs and zone crates (that's the later "bots for pack
  arenas" project). The new behaviours do appear in the Bot editor so
  that project can use them later, but nothing else changes there.
- Marvin's zone-server chores: its referee bot (our game already runs
  the match), frequency balancing, spectator handling, chat commands,
  Devastation's "swarm" energy trick, and its warp when a base is empty
  (warping is off in Base Duel, and every round ends anyway).
- New physics. Bots press the same keys as a player (`sim::Input`).

## Anti-goals (a failure even if it "works")

- Bots that fly differently from every other bot. All movement, aiming,
  pathing and attaching is the zero code we already trust.
- Bots that break the match rules or are given powers a player hasn't
  (no teleporting, no seeing cloaked ships without X-radar, and so on).
- Anything that makes the game stutter: bot work stays inside the
  existing per-tick budget (2 ms with 32 bots, at most 2 path searches
  per tick for all bots).

## Licence

My-Marvin has **no licence file** (checked in the zip and the GitHub
repo, 2026-12-15). Under the project's rule, code with no licence is
read for facts only: the trees, thresholds and rules below are facts
taken from it, and all code is written fresh in this project. zero
(MIT) parts are reused as now, with its notice in
`THIRD_PARTY_NOTICES.md`. The owner was told; if My-Marvin gains a
licence later, nothing here needs to change.

## Approaches considered

1. **A new Base Duel brain with Marvin's tree, built from our zero
   parts.** Marvin's roles, base routes and danger map; zero's flying,
   aiming, pathing and attaching. **Chosen by the owner (2026-12-15).**
2. Re-aim the Trench Wars basing bots at the tiles. Cheapest, but its
   roles (Terrier carrier, Shark laying flag mines) don't fit Base Duel,
   and there's no anchor or rusher.
3. Port all of Marvin, with its own movement and pathfinder. Most
   literal, but a second way of flying that would feel different and
   need tuning of its own.

## What the owner sees

### In the Game mode builder

After a scan, the left panel (map, settings, bases found, warnings,
buttons) gets a **Bots** section above the buttons:

```
Bots
 Team 0:  You + < 2 >     Team 1:  < 3 >
 Skill:   < Normal >
 Name        Ship         Team  Role
 Alpha       Lancaster    0     Anchor
 Bravo       Warbird      0     Rusher
 Charlie     Lancaster    1     Anchor
 Delta       Warbird      1     Rusher
 Echo        Warbird      1     Rusher
 [ Add bots ]  [ Remove bots ]
```

- The `< >` counts set each team's size (0-8 bots each); the list
  updates at once. Click a bot's Ship, Team or Role to change it (again
  to keep changing it). The list scrolls with the mouse wheel.
- **[ Add bots ]** brings the listed bots in (in the middle, like a
  player). **[ Remove bots ]** sends them all away. Changing the list
  while bots are in play updates them (as Zone Admin does).
- Each team's first bot is its anchor. Making another bot the anchor
  makes the old anchor a rusher: one anchor per team. A team of one is a
  rusher. If the owner is on a team, the owner counts as a teammate, and
  the anchor is still a bot.
- Defaults (Claude's call): anchor in a **Lancaster**, rushers in a
  **Warbird**, skill Normal, team sizes 2 and 3 (owner on freq 0).
- The lineup is not saved with the mode (bots in packs come later).
  "Change" and "Exit" send the bots away.

### In play

- Between matches, bots patrol the middle and collect greens.
- On `.startbd` they're warped in with everyone (the existing rules).
- **Rushers** follow the route through the base toward the enemy tile,
  fighting what they meet; when no enemy is left in the way they fly
  onto the enemy tile, which wins the round.
- The **anchor** hangs back on the route toward its own tile at a safe
  distance from the nearest enemy, and backs away when shots are coming
  (the danger map). Teammates who die attach to it, or to whichever
  teammate is best placed (below).
- The **last bot alive in the base** (team of 2+) plays like an anchor:
  holds back on the route home, so the team isn't wiped.
- **Dead bots** respawn in the middle and, while their team and the
  enemy are both in the base, attach to a teammate there (the owner's
  rule from 2026-12-10), then detach on arrival.
- Bots use burst, repel, bouncing shots around corners, and repel enemy
  mines near them, as Marvin does.

## The brain (facts from Marvin, built from zero parts)

Each bot runs one tree every tick (the order matters). Marvin names in
brackets.

**Every tick, before the tree decides:**

1. **Team sort** [`SortBaseTeams`]: teammates and enemies on freqs 0/1;
   *team in base*, *enemy in base* (alive, outside the middle);
   *last in base* (no other living teammate outside the middle; never
   for a team of one).
2. **Current base** [`DevaSetRegion`]: Marvin guesses the base from
   where most players are. **Our game knows it**: the Base Duel match
   gives bots the current base and its two tiles (our own tile = guard
   point, enemy tile = target). Between rounds and before a match,
   there's no base.
3. **Attach** [`DevaAttach`]: on freq 0/1, while *team in base* and
   *enemy in base*, a living bot in the middle picks a teammate and
   attaches (F7 on them), and the tree stops there this tick. Choice:
   if an enemy has got nearer our tile than any teammate ("leak"), or a
   teammate nearer theirs, or the bot is the anchor, take the teammate
   nearest our tile; otherwise the teammate nearest the enemy who is
   nearest our tile. Distances are along the base route. Once attached
   and arrived, detach.
4. **Dead**: a dead bot does nothing else (respawn is the game's).
5. **Status** [`DevaToggleStatus`]: X-radar on if the ship has it;
   multifire, stealth and cloak off (Marvin's Devastation defaults).
6. **Danger map** [`CastWeaponInfluence`]: anchors only. Enemy shots in
   flight mark the tiles they will cross; marks fade over time (faster
   with more energy, 1-5x).

**Then the tree:**

- **Find an enemy**
  - In the middle [`FindEnemyInCenter`]: cheapest enemy by flying time
    plus turning time, sticking to the current target unless another
    is 2.5x cheaper.
  - In the base [`FindEnemyInBase`]: nearest enemy along the base
    route. (Revised after review, 2026-12-16: the last bot in the base,
    rusher too, keeps fighting as the anchor does; a pushing rusher only
    takes enemies between it and the enemy tile or within 10 tiles.)
  - Never a target: dead, same team, on a safe tile, not reachable, or
    hidden (cloak, stealth and X-radar rules as our perception already
    does).
- **With a target**, the first that works:
  1. **Repel** [`DevaRepelEnemy`], outside the middle: the anchor below
     20% energy; rushers never (Marvin's Devastation setting).
  2. **In line of sight**:
     - Anchor outside the middle: burst, mine sweep and anchor
       positioning, all at once.
     - Anyone else: burst, else repel, else **shoot** (Marvin's
       `ShootEnemy`: lead aim, guns or bomb, no bomb so close it would
       hurt itself, guns preferred for double barrel or more gun
       damage), while **hovering** at a distance: 7 tiles (rusher) or
       20 (anchor) in a base; in the middle 10-19 tiles by bot (Marvin
       varies it by player id) adjusted by bounty and by energy
       compared with the target's; 0 on a safe tile.
  3. **Out of sight**: a **bouncing shot** (bomb or bullet whose
     bounces reach the target) while also, the first that works:
     mine sweep; the rusher route; the anchor route; a path straight
     to the enemy.
- **No target** [patrol]:
  - In the middle: loop round patrol points of the middle (Marvin uses
    a fixed square ±57 tiles round 512,512; ours come from the middle
    area of the settings file's `[Spawn]`, see below).
  - In the base: fly to the enemy tile (to our own tile if *last in
    base*). On the enemy tile: stay and keep firing (touching it wins
    the round anyway).

**Rusher route** [`RusherBasePath`]: a path to the target; if it will
reach bullet range sooner than a full turn takes, keep thrusting
forward (Marvin's "forward override").

**Anchor route** [`AnchorBasePath`]: pick the furthest point ahead and
behind on the base route that the bot can see. Keep a distance from
the enemy along the route of 45 tiles + braking distance (enemy speed
plus own closing speed, over own thrust) + up to 10 tiles as energy
falls. Closer than that, or the danger map lies within braking
distance ahead: back off toward the rear point, flying in reverse.
Otherwise move to the forward point. Backing off while on a safe tile:
just fire.

**Mine sweep** [`MineSweeper`]: an enemy mine within 8 tiles and a
repel in hand: repel.

**Burst** [`DevaBurstEnemy`], outside the middle: the target within 7
tiles, or below 10% energy.

**Base route** [`BasePaths`]: one path per base from the freq 0 tile to
the freq 1 tile, for the ship's radius; distances "along the route" are
measured on it. Built with zero's pathfinder, at most 2 searches per
tick, cached per base and radius (so a 48-base map spreads the work
over the first ticks, and routes are reused all match).

**Skill**: our Easy / Normal / Hard table (reaction delay, aim error,
dodge chance) applies as for every bot. **Easy** also gets Marvin's
"nerf": a bigger aim box (+1 ship radius) and 5 tiles more hover
distance.

## Where it goes (builder's guide)

- **Bots** crate: a new module for the Base Duel tree and its new nodes
  (team sort, attach choice, danger map, anchor and rusher routes,
  bouncing shot, mine sweep, patrol), on zero's behaviour/blackboard,
  movement, steering, aiming and pathfinder. Two new behaviours,
  **Base Duel anchor** and **Base Duel rusher**, in the behaviour list
  (named in the Bot editor and `?bot do`).
- The bots need the **current base and its tiles**, and the middle
  area: the Base Duel match (`modes::duel`) shares them with the bot
  runner each tick, read-only. Bots never change the match.
- **Game mode builder** (`client/src/mode_builder/`): the Bots section,
  feeding the game's existing bot lineup (`Game::bots`); the bots run
  as in any zone.
- **Session log**: bot added / removed, role, attach (who on whom),
  base route built (base, length, time), a bot stuck more than 10 s
  (position), and a bot touching the enemy tile.
- **Tests first**, as always: each node's rules with small hand-made
  maps; a whole match of bots alone on `bdeg.lvl` reaching a winner
  (bots must win rounds both by tag and by wipe); the time budget.
- Docs: a "Base Duel bots" section in `docs/DESIGN.md`, a
  `docs/PROGRESS.md` entry, and this branch added to both `if:` lines
  of `.github/workflows/ci.yml` so the owner gets test builds.

## Claude's calls (the owner may change any)

- Bots set up in the builder's left panel (the owner confirmed: testing
  in the builder first; the panel itself is Claude's proposal).
- The current base comes from the match, not Marvin's guess.
- Patrol points in the middle: the four corners and midpoints of a
  square at the `[Spawn]` radius round the spawn centre (team 0's spawn,
  or the map centre if none); inside the middle region.
- Default ships Lancaster (anchor) and Warbird (rusher), team sizes 2
  and 3, Normal skill, 0-8 bots a team.
- Easy also takes Marvin's "nerf".
- The lineup isn't saved with the mode.
- "Stuck" logging at 10 s.
- Bots never type `.startbd`: the owner starts each match, as now.
- "Team 0: You" shows whichever team the owner is on (0 or 1); on any
  other freq, both teams are bots only.

## Left to the builder

- Exact node and file names; how the danger map is stored (a grid per
  bot or per team), as long as it fades as described.
- How bot names are chosen (the existing name list is fine).
- Layout details of the Bots section within the existing panel rules
  (it ends above the menu bar; mouse and wheel everywhere).
