# King of the Hill (crowns): design

*Owner: damageinc86, 2026-12-30. Branch: `legacy-mode-king-of-the-hill`, from `main`.
Approved 2026-12-30 ("looks great, proceed").*

Marks: **[owner]** he decided it. **[original]** a fact from the original, with its
source in section 9. **[call]** Claude's choice, open to change.

## 1. Why, and what would make it good

The owner wants the original SubSpace King of the Hill, matching the original exactly
[owner]. It is the first of the original's missing modes, and crowns can also be added to
any other arena [owner].

**Goals**
- The 1997 King zone plays as it did: its map, its settings, its rules, its look.
- One tick in the arena builder adds crowns to any arena.
- It is fun alone against bots that understand crowns.
- Every statistic is saved, in LAN and internet games [owner].

**Not in this project:** changed rules, other maps, the original's jackpot and speed games,
a stats window like Base Duel's (the numbers are in `?stats` and the Records window),
statistics for playing alone (left out by the owner's LAN stats design of 2026-12-24).

**It would be a failure if**
- flight, weapons or an arena without crowns changed in any way;
- the SVS bots or the "SVS pub (8)" set flew differently from today [owner];
- crowns needed a second copy of a game mode (the clutter removed on 2026-12-16).

## 2. The rules

All values come from the `[King]` section of the arena's settings file.

| Setting | King zone (disc) | SVS | Missing from the file |
|---|---|---|---|
| `DeathCount`: deaths allowed with a crown | 1 | 0 | 0 |
| `ExpireTime`: crown time, 1/100 s | 30000 (5:00) | 30000 | 18000 (ASSS) |
| `RewardFactor` | 1000 | 1000 | 1000 |
| `NonCrownAdjustTime`: added time | 3000 (30 s) | 3000 | 1500 (ASSS) |
| `NonCrownMinimumBounty` | 75 | 100 | 0 |
| `CrownRecoverKills` | 2 | 3 | 0: can't be won back |

**The values are those of the disc's settings file** [call, told to the owner twice]. The note
`mode details.txt` beside it says one death and three kills; the 1997 server ran on the
settings file. Both numbers can be changed in the arena builder.

**A round**
1. It starts when at least 3 pilots are flying, bots included (ASSS `MinPlaying` 3). This
   is looked at every 5 seconds, so the next round starts at most 5 s after a win.
2. Every pilot flying gets a crown and the full time. Chat: "King of the Hill game starting"
   (ASSS). Who comes in or leaves spectating later has no crown, but can win one.
3. **Dying** with a crown counts one death. More than `DeathCount`: the crown is gone.
4. **Killing a pilot with a crown** sets your own crown's time back to the full time.
5. **Killing one without** adds `NonCrownAdjustTime`, never above the full time, if his
   bounty when he died was at least `NonCrownMinimumBounty`.
6. **Without a crown**, each kill of a pilot with one counts toward `CrownRecoverKills`.
   Then you have a crown again, with full time and no deaths counted. Chat, to you only:
   "1 kill left to earn back a crown." / "You earned back a crown." (ASSS).
7. **The time** runs down on every tick, **twice as fast in a safe zone** [original,
   Continuum]. At 0 the crown is gone.
8. Leaving the arena or going to spectator loses the crown. Changing ship or team does not
   (ASSS).
9. **The last pilot with a crown wins at once** [owner; original help file]. If the last
   crowns go in the same tick, those pilots share the points. Teams don't win together.
10. Points: players flying x players flying x `RewardFactor` / 1000, counted as flag points
    (ASSS). Chat: "King of the Hill: NAME awarded N points".

**Order within a tick** [call]: all kills of the tick first (deaths, times, crowns won back),
then the clocks, then the question whether somebody won. So a crown won back by the very
kill that took the last rival's crown counts.

**Killing yourself** is a death and never a kill [call]. **Killing a teammate** counts like any
other kill (ASSS makes no difference).

**Below 3 pilots during a round:** the round goes on; only a new one waits.

**`ExpireTime=0`** means no crowns (ASSS). The mode asks for 1 or more.

**`?crown`**: how many crown kills you still need, or your time and how many deaths you have
left; "No crowns in this arena." where they are off.
**`?resetkoth`** (ASSS): an owner of the zone starts the round anew.

## 3. What the player sees [original, Continuum]

- **Crown after the name.** `king.bm2` (10 pictures in one second) stands behind a pilot's
  name tag, 4 pixels after the text and 6 pixels higher; not on the ship. Your own name
  has it too. An attached rider has it behind his own name line.
- **Your time** at the top right, 32 pixels under the flag timer: `kingex.bm2`, centred on
  y 149, yellow, with tenths ("287.4"). Only while you have a crown.
- **Radar:** an enemy with a crown is a purple dot (`colors.bm2` row 32). A flag carrier's red
  goes first, then the crown, then the `?target` blue. Teammates keep their colour. An
  enemy's decoy looks like his ship.
- **Roster (F2):** a crown mark before the name (`spectate.bm2`: picture = ticked + 2 x (3 x crown
  + 2 x attached to you + spectator) - 1; a spectator never counts as attached).

## 4. Where crowns run

- **Game mode "King of the Hill"** (`kind = king`): crowns are the whole game; flags off.
  In the arena builder for any map and any settings file whose `ExpireTime` is 1 or more.
- **The switch "Crowns"** in the arena builder [owner], beside the arena's `[King]` values
  ("Game mode - King"), for every other mode. Saved in the pack. Where the mode is
  King of the Hill it shows as on and can't be changed.
- **Zone Admin, Arena settings:** the same switch for your own running zones. On: a round
  begins within 5 s. Off: all crowns go, nobody wins. Saved with the zone.
- **LAN beacons and internet zones** use what the pack says; there is no live switch
  (owner, 2026-12-24: a beacon's settings are locked in).
- Everything saved before today has no switch and stays without crowns.

## 5. The built-in King of the Hill zone

- **Map:** `_nivag.lvl` from the disc's KING folder, unchanged [owner]. It has doors, no
  flags and no safe zones.
- **Settings:** the disc's `SERVER.CFG`, plus one section [call]: the 1997 file has no Shark,
  which came later. A bot of the set flies one, so the Shark gets SVS's values with the start
  bounty 70 and attach bounty 90 of the zone's other ships. The Nightwasp uses the Spider's
  values, as everywhere.
- **Bots:** the new set, deployed when you enter.
- Listed under Local Zones, and usable as a built-in arena in Add Zone.

## 6. Bots

- **New set "King of the Hill"** [owner]: the pilots, ships, teams and skill of "SVS pub (8)".
  In the hangar's Bot set editor and Zone Admin's Bots page.
- **New behaviours "King fighter" and "King duelist"**: copies of Pub fighter and Duelist.
  The originals aren't touched. With crowns off, the copies fly exactly like them.
- What they know is what a player's screen shows: their own time, deaths and kills needed,
  and who has a crown among the enemies they can see.
- What they do with it:
  - *Choosing a target:* crowned enemies count as nearer than they are; more so when the
    bot needs a crown back. An enemy right beside it still goes first.
  - *Last allowed death:* backs off earlier and wants more energy before it rushes.
  - *Time running low* (under a quarter): stops collecting greens and hunts, first for a
    crown, else for somebody with enough bounty.
  - *Without a crown and nothing to lose:* rushes more readily.
  - Doesn't rest in safe zones while it has a crown.
- The weights are first values, tuned by letting bots play many rounds against each other.

## 7. Statistics

**Standing rule [owner, 2026-12-30]:** every game mode and every add-on always records and
saves its statistics, in LAN and internet games, without being switched on. It goes into
`CLAUDE.md` and `docs/DESIGN.md`, so later modes follow it.

**New numbers for each pilot**, in `?stats`, the Records window and the online records:

| | |
|---|---|
| Rounds | played, won |
| Crowns | given at the start, won back, lost by dying, lost by time, lost by leaving |
| Kills | of pilots with a crown, on people and on bots apart; made while crowned |
| Time | with a crown, longest with one crown |
| Points | won in rounds |

- **In King of the Hill, or as an add-on to Free play,** each round is a match of its own, "King
  round", with its table, winner and signatures.
- **As an add-on to a flag game, turf or Base Duel,** the numbers count in that game's record and
  each round's winner is a line in its story. The record holds one match at a time.
- Finished King rounds are told to the directories, as flag games are.
- **Gaps closed with it:** what the game already notices but doesn't write down is looked
  through once (greens taken, bricks, rockets, decoys, portals, for example) and added.
- Older record files stay readable; numbers have names, new ones go at the end.

## 8. How it is built

**Approaches for the switch**
1. **In each arena** [owner picked]: one line in the pack. No copies of modes. Costs a place in
   the builder and in Zone Admin.
2. In the game mode's file: no new menu, but a second copy of every mode.
3. In the settings file: every original file has a `[King]` section with no on or off, so it
   would need a key the original doesn't have.

**Approaches for the rules**
1. **An own part in `modes`, run beside the mode** (picked) [call]. `modes::king` watches the
   world's events after each tick, as turf and Base Duel do. `modes::Runner` holds it as
   an extra beside whichever mode runs. Physics stay untouched.
2. Inside `sim`, like the flag game: close to the ship data, but crowns change nothing in
   flight or fighting, so they don't belong there.

**The parts**
| Part | Where |
|---|---|
| Rules, clocks, messages, tests | `modes::king` (new), `modes::Runner`, `ModeKind::King` |
| Bounty of the pilot killed, at his death | `sim` event data only; no change of behaviour |
| `[King]` values | `sim::settings`, with ASSS's values where missing |
| Switch | `arena_builder::pack` (`crowns = on` in `arena.txt`), crates, builder panel, Zone Admin |
| Mode, settings, map, crate | `assets/`, `zones::library`, `modes::compat` |
| Drawing | `client`: name tags, timer beside `draw_flag_timer`, radar |
| Bots | `bots::set`, `bots::behaviours`, own nodes; a read-only view as Base Duel's |
| LAN and internet | `net::msg`, `zones::lan::{host, wire}`, `client::lan::session` |
| Records | `server::records`, `zones::lan::recorder`, the players' own check of a page |

- **One computer runs the rules**, the host's or the server's; the others show them. In the
  original each player's own program ran his clock and reported its end. Here the host counts, as it
  already judges flags, so a changed game can't keep its crown. Each game counts its
  own time down between messages, so the display runs smoothly.
- **Everybody needs the new build:** the messages change (`PROTOCOL` one higher). The Killer Wasp
  branch may raise it too; whichever is merged second raises it again.
- **Session log:** round start and end, each crown given, won back or lost with the reason, and
  the switch.
- ASSS's `koth.c` is GPL and may be ported with its notice (`THIRD_PARTY_NOTICES.md`).
  Continuum and Gigamon's server are read for facts only.

**Steps**, each playable: (1) rules, mode, zone and screen, alone; (2) the switch; (3) bots; (4) LAN,
internet and records. He gets a Windows build after steps 2 and 4 [call].

**Tests:** every rule of section 2 with the disc's values; arenas without crowns and the SVS
bots give exactly the same result as before, tick for tick; two games over the real
connection; records written, read again and compared by a second player's game; screenshots
of the name crown, timer and radar.

## 9. Where the facts come from

- `Original_Subspace_Disc_Contents\KING`: `SERVER.CFG` (24 Oct 1997), `_nivag.lvl`.
- `Original_Subspace_Disc_Contents\Help\SSOS.html`: "The last player in the zone with a crown is
  'king of the hill' and wins the game"; what each `[King]` setting means.
- `Continuum40.exe`, read for facts: the crown after the name (`0x4146a0`, `0x437370`), the
  roster's marks (`0x4147e0`), the timers' order,
  places and colours (`0x441d00`), the radar colours (`0x42ce28`), added time never above
  the full time (`0x43e3d0`), double speed in a safe zone (`0x44edd0`).
- ASSS `src/core/koth.c`: messages, 3 players, every 5 seconds, winning crowns back.
- Where ASSS differs from the help file (it ends a round only when the last crown is gone, and
  gives full time for every kill), the help file and the settings' own descriptions go
  first. Its source says the added time "doesn't work now".
