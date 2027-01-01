# Killer Wasp: design

*Owner: damageinc86, 2026-12-29; he named it the same evening (it began as "Freighter War"). Approved 2026-12-29 ("yes i like that", then asked for the
branch). Branch: `possible-game-mode-killer-wasp`, from `main`. Step 1
(playable alone) is built; see section 11.*

A top-down spaceship take on Killer Queen Black (KQB): two teams, three ways to win,
one queen each, and a slow freighter in place of the snail.

Marks: **[owner]** he decided it. **[KQB]** as in the original. **[call]** Claude's
choice, open to change. All times, speeds and sizes are first values to tune by flying;
each is a setting in the mode's file, shown on screen.

Pictures: `docs/mockups/killer-wasp-ship-colours.png` (ships, and the blocker heating up),
`docs/mockups/killer-wasp-laser-sword.gif`.

## 1. Why, and what would make it good

The owner wants brand-new modes the game never had. This one gives every pilot a
useful job, also a weak shot. It must be fun alone with bots, and with two people and bots.

**Goals**
- All three ways to win are real threats in every match.
- Someone who never played KQB understands it after one round.
- The freighter is built so that a payload mode can use it later.

**Not in this project:** real art (placeholders are fine [owner]), several maps,
maps that wrap round at the edges, ranked play.

**It would be a failure if**
- normal zones or the flight physics changed in any way;
- one weapon, or stalling the freighter, decided every round;
- players needed a menu or typed commands during a fight;
- it used KQB's name, art, music or map layouts. We take the rules, not the look.

## 2. Teams and match

- **5 against 5: one queen, four workers** [owner, 2026-12-29]. `team size` in the mode's file changes it (2 to 10). Bots will fill empty seats (step 2).
- **Orange** (frequency 0): neon orange, light tan accents. **Blue** (frequency 1): neon
  light blue, medium and dark blue accents [owner]. Everybody sees the same colours.
- **Start** [owner, 2026-12-29], as in KQB: `.startkw` opens a window with a place for every role of both teams. You click one, your ship and
  name stand there, and you wait for the others (click again: leave it; another team's place: change team). When everybody has picked, the round is
  confirmed: a heavy guitar plays and ends in a sword clang, the window fades away, and everybody waits in his hive, whose openings are closed by
  doors. A 10-second countdown; the doors open and the round is on. The mode has the map's doors (DCME's door tiles) in hand; on a map whose doors
  don't close the hives, ships are held still instead.
  After 60 seconds, who hasn't picked gets a place. A team of two or more has a queen [call].
- First to **3 rounds** [KQB]. After a
  round: the result for 3 seconds, a 5-second countdown behind the doors, everything back in place, the same roles.
- No time limit; an optional one is in the file, off [call].
- **Who is queen:** who picked her place [owner]. If she leaves
  mid-round, a random worker takes over (a bot first, from step 2 on). Her lives don't change.
- A sixth person watches. Someone who joins mid-round takes a bot's place when that
  bot next dies, as a worker.

## 3. Three ways to win

A round ends the moment one of these happens:

| Win | How |
|---|---|
| **Military** | The enemy queen dies for the 3rd time |
| **Cargo** | All 12 of your cargo bays are full |
| **Freighter** | The freighter's nose crosses your finish line |

If two happen in the same instant: military, then cargo, then freighter [call].

## 4. Pilots

One hit kills everyone [KQB]; a shield is the only protection. Everyone comes back in
their own base after 3.2 seconds [KQB], and can't be hurt until they leave it (at most
5 seconds [call]). Greens, flags, warping, attaching, bombs, mines, cloak and every
other item are off.

| | Worker | Warrior | Queen |
|---|---|---|---|
| Ship | Spider [owner] | Lancaster in bulky armour [owner] | Nightwasp [owner] |
| Speed | Slow; the afterburner only turns tighter | Fast | Fastest |
| Lives | Endless | Endless; comes back as a worker | 3 |
| Cargo, docking | Yes | No | No |
| Stations | Uses them | No | Claims them |
| **Ctrl** | Lets go of the dock, or throws the pod; otherwise nothing | Weapon | Deadly dash |

Speed, gravity and winding ways take the place of KQB's height. **Workers are always in the open and fair game for
everybody; queens and warriors can go and fight anywhere** [owner]: no tunnel or door keeps anyone out.

**The queen's dash [owner]:** Ctrl throws her about 6 tiles forward in 0.25 seconds.
Any enemy she touches dies. She can dash again after 0.3 seconds [KQB], at once if she killed (section 17). She has no guns.
Armour is only for looks: a warrior dies from one hit like everybody else [call].

## 5. Cargo

- A worker carries one pod: he picks it up by touching it, and it shows on his ship.
- Flying into an empty bay of his own base delivers it. Nobody can take it out again [KQB].
- If he dies, the pod stays where he was. Warriors and queens can't carry it.
- **Throwing [KQB]:** Ctrl throws the pod forward. A thrown pod that reaches an empty
  bay counts, also off a wall. One throw a second. It hurts nobody.
- About 48 pods on the map. **They don't grow back** [KQB], so a map can run dry; then only the
  other two wins remain. "Come back after N seconds" is in the file, off.

## 6. Upgrade stations

- A station works for a team only **after its queen claimed it** by touching it [owner].
  The enemy queen can flip it. An unclaimed one works for nobody [owner; KQB lets both use it].
- Each station has a chamber that is open above and below, and an upgrade on each side of it [owner, 2026-12-30, as KQB's gates]. A worker with a pod
  flies into the opening; the lid shuts round him (0.25 s); until 1.1 s after he flew in a tap left or right picks the side (Ctrl settles it at once;
  nothing tapped: the side he was nearer to); the chosen upgrade's sign blazes and its power flows into the chamber; at 2.5 s he has it, the lid opens
  and he comes out ahead. What he has already can't be picked.
- It costs the pod you carry [KQB]. Without one, or if the station isn't yours, you just
  fly over it.
- It envelops you for 2.5 seconds [KQB], then you come out on the far side, changed.
- One ship at a time. You can be killed inside; the pod is lost then. If the enemy queen flips the
  station meanwhile, you are put out unchanged, with your pod [call].

| Upgrade | What it does |
|---|---|
| **Laser** | One long, fast shot every 4 seconds [KQB] |
| **Mace** | Hits everything within 2.5 tiles all round for a moment, every 0.6 seconds [KQB]. (2.5 tiles beyond the hull) |
| **Sword** | A laser blade grows from a mount on top of the hull, over the nose and 3 tiles beyond it, and swoops left, then right [owner]; every 0.4 seconds [KQB] |
| **Speed** | Faster ship; pushes the freighter 35% faster. You stay a worker |
| **Shield** | Stops 4 hits [owner], from the front only [owner]. You stay a worker |

- With Speed, weapons are ready sooner [KQB]: laser 2.8 seconds, mace 0.5, sword 0.3.
- **Order matters.** Warriors can't carry pods, so speed and shield must be fetched
  *before* the weapon. A fully equipped warrior costs three pods and three trips.
- **The blade kills where you see it:** what it touches during the swing dies, 60 degrees to
  each side of the nose. It is drawn over the ship and turns about the ship's middle, so it never looks
  cut off [owner]. The mount also marks a sword warrior when he isn't swinging. It swings from the ship, so turning while it is out turns the blade as well [call].
  Placeholder: `docs/mockups/killer-wasp-laser-sword.gif`, in the team's colour.
- Upgrades last until you die.

**Shield details**
- It covers 120 degrees in front, 60 to each side of the nose [call].
- It is down for the moment of your own attack [KQB]. So a shielded warrior can be
  hit while he swings.
- Each stopped hit pushes both ships apart and dims the shield. After the 4th it is
  gone. It doesn't recharge.
- It works while docked too, facing the way the ship faces.

**Head-on:** two attacks that meet nose to nose push both ships back and kill nobody [call].

## 7. The freighter

It follows a painted track [owner], which may bend; the freighter turns with it. It starts in the middle
of the track's length, with a finish line at each end. It has two
docks, one at each end. **A team's dock is at the end away from its own finish line**, so
a docked ship really pushes. The enemy's dock is therefore always at the nose.

**Docking.** A worker who flies into his team's free dock locks in, nose toward his finish
line. A pod he carries stays with him. He can be shot there. The freighter isn't solid: ships and shots
pass over it [call], so nobody can be crushed.

**Pushing.** One docked worker moves it steadily: about 75 seconds from the middle to a finish line
without interruption, about 55 with Speed (45 and 33 since section 20), however long the track is.

**Letting go.** Ctrl undocks him backwards and fires nothing [owner]. He can't be caught
by a dock again for 1 second.

**Blocking** [owner]. When a worker docks while the other team is pushing:

1. The freighter stops. Neither ship can let go.
2. The coil round the blocker's dock starts to glow. His ship heats up to bright red
   and begins to shake.
3. After 4.6 seconds he explodes (3.3 if the pusher has Speed [KQB]) and the freighter moves on.

| Meanwhile | Then |
|---|---|
| The pusher is killed | The blocker is saved. His ship cools to its normal colour in 1 second, and **he becomes the pusher** [owner, KQB] |
| The blocker is killed | The block ends at once and the freighter moves on |
| Both die in the same instant | The freighter sits empty |
| Someone fills the other dock after the change | He is the blocker now, and heats up from the start |

The explosion counts as a death without a killer and hurts nobody else. If two workers dock
at an empty freighter in the same instant, the host draws who pushes. An empty freighter
stays where it is.

## 8. On the screen

- **Top:** for each team her lives, the bays filled (7 / 12) and the rounds won. Between them a small lane
  with the freighter's place on it.
- **On the map:** pods, bays (empty or full), the freighter with its docks in team colours,
  and stations with their two symbols, grey or in the owner's colour.
- **Radar:** freighter, stations and both queens. Everybody sees these, as KQB shows
  the whole board.
- **Which weapon?** Each armour shows its own mark, so you can tell a mace from a laser.
- **Countdowns** under the energy bar in the Trench Wars digits, with leading zeros (his
  game-wide rule). Winners in the Raptor Hangar letters.
- **Messages:** station claimed, queen down (2 left), freighter blocked, last bays.
- **Sounds:** existing ones at first.
- **Stats window**, as in Base Duel: kills, queen kills, deaths, pods delivered, pods thrown in, upgrades,
  freighter distance, blocks, stations claimed.

## 9. The map

First map: made by Claude, mirrored left and right, about 160 x 90 tiles
(`docs/mockups/killer-wasp-first-map.png`). A 1920 x 1080 window shows 120 x 67 tiles, so you see much of it at once.
What stands in for jumping from platform to platform:

- **Shelves:** long walls across the map whose gaps never line up, and half walls that break up straight runs. Every gap is wide enough for every ship.
- **Molasses** [owner, 2026-12-30, instead of gravity pits]: regions called `molasses` (or `molasses 1` ...). Whoever flies through keeps 35% of
  his top speed, the queen's dash too (`molasses speed` in the mode's file). An animated placeholder is drawn over them.
- **The comb:** each cargo bay is a pocket open to one side.
- **A shaft in the middle**, the quick way between the levels.

Five stations: two near the hives (speed and shield), two at the sides (laser and mace), one below the middle (sword and laser).

Any DCME map can be used. The **Game mode builder** scans it for the regions below, as for
Base Duel, and lists in plain words what is missing. Capital letters, spaces, `_` and zeros in front of
a number make no difference: `freq0_cb_01`, `Freq0 CB 1` and `freq0 cb 1` are the same.

| Region | Meaning |
|---|---|
| `freighter track` | A string of tiles the freighter follows [owner]. One tile wide is enough. No gaps |
| `freq0 finish line`, `freq1 finish line` | A line of tiles across the track's end. The freighter reaching freq 0's line **gives freq 0 the win** [owner] |
| `freq0_cb_01` ... `freq0_cb_12`, `freq1_cb_01` ... `freq1_cb_12` | One cargo bay each [owner]. Both teams need the same number; 4 to 20 work |
| `freq0 base`, `freq1 base` | The area where a team comes back, and can't be hurt until it leaves [call] |
| `cargo field 1`, `cargo field 2` ... | Areas where the mode spawns the cargo. It chooses the spots itself and spreads them evenly [owner: the mode spawns it] |
| `freq0 queen pod 1` ..., `freq1 queen pod 1` ... | Where queens come out, section 21 [owner]; none are needed |
| `station 1 laser & mace` | A whole station: one rectangle, 8 x 4 tiles (lying: left side, right side) or 4 x 8 (standing: upper, lower) [owner, 2026-12-30]. Upgrades: `laser`, `mace`, `sword`, `speed`, `shield`. `station 1 laser` + `station 1 mace` as two halves work too |

- **The track has no direction of its own.** The mode takes the way along the painted tiles from one finish line to
  the other. A gap, a side branch or a finish line it doesn't reach is reported by the scan.
- **Stations:** the mode knows who flies into which half. A queen claims the whole station by touching either half; a worker
  gets the upgrade of the half he entered [owner: the mode knows and awards it].
- **Cargo:** how many pods there are is a number in the mode's file (48). Every field gets
  the same number whatever its size; what is left over goes to the fields two by two, so that no team gains. `cargo field 3 x9`
  gives that field nine. In a field the pods lie as far from each other, the edge and walls as possible, in the same spots every round.
- **Fair?** The scan measures the way from each hive to the cargo and warns when one team's is over a tenth longer.
- Regions are invisible. The mode draws freighter, docks, bays, finish lines, stations and pods itself.

A saved mode belongs to its map.

## 10. Bots

A new bot set, "Killer Wasp bots"; the existing sets stay as they are. Four jobs, given out again
whenever something changes:

- **Hauler:** nearest safe pod to an empty bay; drops what he does when a win is close.
- **Pusher and blocker:** docks when the lane is clear; blocks when the freighter nears the enemy's finish.
- **Fighter:** fetches a weapon, then guards the pusher, hunts haulers or goes for the queen.
- **Queen:** claims stations, stays near friends, plays carefully on her last life.

They use the path finding and the dodging the game's bots already have. A team always watches the enemy's closest win.

## 11. How it gets built

**Three ways were considered**

| | Good | Bad |
|---|---|---|
| **A. A mode of its own, built from a map, like Base Duel** (picked) | Proven pattern; works in the builder, arena packs, LAN and internet | Some new parts in the core |
| B. Only settings and ordinary weapons | Little new code | No docking, stations or close-range weapons |
| C. A script language first, this mode as a script | Others could write modes | A big project before anything is playable |

**What the code needs** (checked 2026-12-29 on `internet-multiplayer`)

- Rules in a new file in `crates/modes`, run by `modes::Runner`; a map scan beside
  `bdscan`; its own `ModeKind`.
- New doors in `sim`, all off unless this mode turns them on:
  1. **Change ship in place.** Today `change_ship` sends the ship to a start position.
  2. **Hold a ship** in a dock or station.
  3. **Strikes:** an area that kills, for the dash, mace and sword. Ordinary bullets
     don't do it: their lifetime is one setting for all ships, so a short sword and a
     long laser can't both be bullets. Only the laser is. The sword's area follows the blade, tick by tick.
  4. **Shield** with a count and a direction.
- **Settings:** each warrior type needs its own block, and settings belong to ships. So sword and
  mace borrow the Warbird's and the Javelin's blocks but wear the Lancaster's picture. Speed is the
  normal speed and thrust upgrade, up to that ship's maximum.
- **Online:** the host decides freighter, docks, stations, pods, bays, lives and rounds. Each
  player's own computer decides whether he was hit, as everywhere in the game.
- **Messages:** one general message "state of the running mode" instead of one more made
  for a single mode, so later modes need fewer. `PROTOCOL` goes up: **everybody needs
  the new build.**
- The freighter is written as "something that moves along a line", for payload later.
- The session log gets every dock, block, claim, upgrade, delivery, kill and win.

**Steps, each with a build to try**

1. **Playable alone (built 2026-12-30):** rules, map scan, test map, team colours, placeholders, the bar at the top.
   Test in the Game mode builder with `.startkw`.
2. **Bots** for all four jobs. The first real matches; tune the numbers here.
3. **LAN and internet,** arena packs, stats and records.
4. **Polish:** heat and shake, armour marks, sounds, messages, and what testing brought up.

**How we know it works**
- Tests for every line of the tables in sections 3 to 7, the same result every time.
- A test that a normal zone plays exactly as before with this code in the game.
- Bots against bots, many rounds: none of the three wins should be under about 15% or
  over about 60%, and no round should get stuck.
- A match between two computers, one of them on a bad connection.

## 12. Sources

KQB's facts: killerqueenblack.wiki (cooldowns, berries, queen guide), the Killer Queen arcade site and wiki, Wikipedia,
Giant Bomb, reviews. The seconds come from the wiki's table of about 2019; later updates may have changed them.
Not found: how fast KQB's snail is, and how many pods its maps hold. Those are our own first guesses.

## 12. After the owner's first test (2026-12-30)

- The ways into the hive are 12 tiles wide (they were 5). A cargo bay has only a back wall.
- A pod thrown into the enemy's hive that lands in one of their empty bays counts for them, as in KQB.
- A worker holds his pod in front of the nose, like a powerball; it is thrown from there, and it is what goes into the bay.
- The queen's dash is 9 tiles long (it was 6) and has a quiet slash for a sound. KQB: 0.3 seconds of cooldown after every dash. Here: three in a row with
  0.05 seconds between them, then 0.9 seconds, the same pause in total. In the mode's file: `dashes in a row`, `dash pause`, `dash rest`.
- The laser is a beam that kills everybody on its way, as far as the next wall, 4 seconds to reload (2.8 with speed), as in KQB, where walls stop it
  too. `laser through walls = 1` in the mode's file lets it cross the whole map.
- "Go go go" only when a round begins. A round that is won has its own sound (`kwround`); the match keeps the victory bell.

## 13. Pictures of freighter and station (2026-12-30)

- Our own placeholders, made by `scripts/make_wasp_art.py`: reliefs of metal lit from the top left. The game adds what moves: the team's colour on
  everything that glows, engines and running lights in the direction of the push, coils that glow red, the lid, the stream of power, the flash.
- Previews: `docs/mockups/killer-wasp-upgrade-station.gif`, `killer-wasp-freighter.gif`.

## 14. Areas of any shape (2026-12-30)

- Bays, finish lines and cargo fields are laid tile by tile from five pieces (outer corner, two edges, inner corner, middle), chosen by what
  is beside each quarter of a tile (`crates/client/src/wasp/ground.rs`): any shape fits, holes too. A delivered nugget lies in the bay's middle, or on the
  tile nearest to it. The rails follow the track, slopes included.
- A station has one size (8 x 4 tiles). The scan says so when a painted one is much larger or smaller, or a wall stands in it.
- Tried on a second map where nothing has its usual shape (`scripts/make_wasp_test_map.py`; not in the game).
- Nuggets are turning lumps of gold. Previews: `docs/mockups/killer-wasp-hive.gif`, `-molasses.gif`, `-any-map.gif` (the second map).

## 15. The nugget is a powerball; a station is one rectangle (owner, 2026-12-30)

- "Treat the nugget like a legacy subspace powerball." From `powerb.bm2` and `Soccer.cpp` of nullspace and zero (they agree): 16 x 16 pixels, 10 pictures,
  one round a second; carried with its middle at the ship's radius less 4 pixels (10 for a Spider) and drawn **under** the ship; dim while nobody can catch it;
  sparks every 5 ticks that last 30. `assets/wasp/nugget.png` has the same three rows as `powerb.bm2`. No halo, no glint. (Not confirmed in Continuum's own program.)
- One region makes a station, see section 5's table; `scan::halves` cuts it across its longer side. The first map uses it.
- Preview: `docs/mockups/killer-wasp-nugget.gif`.
- Molasses is a field of gas (owner, 2026-12-30: "more of a gaseous cloudy field, and not really a bubbling up slimy area"): soft puffs, some for every
  tile, that wander, turn and swell; amber smoke with brighter billows. It thins out at the edge and takes any shape. It slows ships as before.

## 16. Throws: caught by friends, knocked away by enemies (owner, 2026-12-30, as in KQB)

- A thrown nugget rolls out with the original ball's formula (`Soccer.cpp`): each tick speed x (1,000,000 - 70 x ticks) / 1,000,000, and turns round at walls.
  From a standing ship 26 tiles in 2.6 seconds; under 20 pixels a second it lies still. (Friction 70 is ours; most zones have 12, which is 56 tiles.)
- **A teammate** catches it on touch: a worker with free hands [call: others let it pass; so does the thrower, until it lies still].
- **An enemy**, whatever his ship, knocks it away on touch: it bounces off him as off a round moving wall and keeps its inertia [call: 1.5 times a throw at most].
  From then on it is dim and nobody can catch it until it lies still; then any worker of either team can take it.
- A knocked nugget still counts in an empty bay it rolls into [call]. Ships held at a dock or in a station don't touch it [call].
- `.kw friend` puts a teammate in front of you to try it.

## 17. The queen's dash, the freighter and the fog (owner, 2026-12-30, afternoon)

- **Dash: KQB plus a reward.** One dash, then 0.3 seconds of pause, as in KQB; a dash that kills has no pause after it, so a queen who hits can chain. This
  replaces three in a row (section 12). In the mode's file: `dashes in a row = 1`, `dash pause = 0`, `dash rest = 30`, `dash again after a kill = 1`.
- **The freighter's hull stays open.** He first wanted ships to bounce off it, then decided against it: the queen must be able to dash through it at whoever
  is docked, as KQB's queen does through the snail at its rider. Don't make it solid.
- **No jets** (owner, same day, after trying the original's exhaust pictures): it is a wagon on a track that a worker pushes. Faint grey smoke seeps out from
  underneath, at the flanks and off the rails behind it, begins and stops slowly.
- Molasses is slight fog: thin, even wisps. The first clouds had light and shadow, whose hollows looked like floating skulls.
- **Workers have the afterburner for tight turns** (owner): thrust 26 instead of 15, no energy used. [Call: their top speed stays 1800, or the speed upgrade
  would be worth nothing.] In the code `Duty::tight`.
- **The first map is open** (owner: "a lot of open space to fly and jump from platform to platform"): no rooms, only short platforms; nuggets and stations
  rest on them. Picture: `docs/mockups/killer-wasp-first-map-open.png`. The old one with rooms: `killer-wasp-first-map.png`.
- The freighter's lights run seven times slower, its radar a little slower.
- **Touching an empty bay with a pod places it, in either hive** (owner): as in the own hive before, now in the enemy's too, where it counts for them, as a thrown
  one does. Throwing and bouncing them in from afar is the quick way, flying in the sure one.

## 18. How the dash ends (owner's report, 2026-12-30: thrown backwards or sideways after a dash)

- She used to get back the speed she had before the dash, whatever way that was. Now a dash always ends **forward**: she glides on at what she flew forward
  before it, at least half and at most all of her top speed. Drift aside or backwards is gone [call].
- Nine tiles in 0.3 seconds as before; the last tenth of a second slows down evenly, so there is no jolt.
- **Walls** (owner): running into one ends the dash and she bounces off as from her ordinary top speed without afterburner, with the map's own bounce factor.
  Brushing along one, up to 27 degrees [call], she doesn't bounce: the dash slides on along it.
- A shield or a clash ends it too, and pushes her away.

## 19. Speed, mace and the round's start (owner, 2026-12-30)

- The speed upgrade is 2.5% faster: worker 2563 (was 2500), warriors 3383 (was 3300; also their afterburner's top speed).
- The mace has a spiked steel head on a chain, with tiny electric pixels; at rest it lies on the hull. Its swing is seen for 0.34 seconds instead of 0.2.
  **Only the picture is slower:** the blow kills in the same 0.2 seconds and the same circle, shown by the faint disc.
- A round begins with `kwgo.wav`: our own tune and instruments, played by an emulated AdLib chip as in a DOS game of 1994 (`scripts/make_round_start_opl.py`).
  The guitar holds the note of the original's GOOO GO GO GO (G sharp) in its rhythm, over a chugging bass and synthetic drums; only the last GOOOOO dives and
  echoes away. He chose it out of eight ("ohhhhh that one is NICE!", 2026-12-30): the taste to aim for with other sounds of our own. Ask before replacing any.
- The match's end is `kwbell.wav`, his own mix: a bell from the emulated chip on the original bell's tones, with echo, and the original bell under it at 25%.
  That and the chip's bell alone are kept in `docs/sound-ideas/`.
- The nine other sounds are played by the same chip (he heard them and took all); each has the length and meaning of the one before it.
- The freighter rumbles while it is pushed (owner): `kwrumble.wav`, a loop that swells and dies with the push and is softer from afar. It is noise with the make-up
  of the original's engine, a little deeper (the chip's version was "just a synth note"), with faint scrapes of steel on steel.
- **Loudness** (owner: ours were all lower than the original's, jarring next to the green's pickup): `scripts/loudness.py` brings every sound of ours to the pickup's
  loudness as ears hear it, peaks held back; the dash 2.5 dB under it, the left/right blip 5. The freighter is played louder, too. New sounds of ours go through it.

## 20. Bots, step 2 (owner, 2026-12-30: "design the killer wasp bot set so that I can play against them locally first")

- They press the keys a player has (`sim::Input`); nothing is easier for them. Everybody's place is known to them, as KQB shows the whole board [call].
- `crates/bots/src/wasp/`: `view` (what the mode tells them each tick; `zones` fills it in), `field` (one flood over the map from a ship gives the way and the
  distance to everything; molasses and the neighbourhood of enemy fighters cost more), `team` (a captain for each team hands out jobs four times a second),
  `pilot` (one bot: goal, way, weapon, getting out of the way). `Behaviour::KillerWasp`; the set is "Killer Wasp bots".
- **A plan for the team** [call]: cargo, fight or freighter, drawn at a round's start and again after a while; it says how many of the workers should become
  fighters and whether one pushes. What is urgent goes before the plan: an enemy one step from a win, an own win within reach.
- **Humans count:** where one pushes, no bot is sent to push.
- **Blocking** only with a friend near who can kill the pusher, or when the freighter is close to the enemy's finish.
- **Skill:** how soon they react, how well they aim, how often they get out of the way.
- **Seats:** people pick; bots take what is left when the last person has picked. Only bots on both teams: the match starts by itself.
- Measured with `crates/zones/examples/wasp_match.rs`, bots against bots. Aim (section 11): each win 15 to 60%, no round without an end.
- **Measured** (237 rounds, Normal against Normal, with the queens' pods): fight 44%, cargo 34%, freighter 22%; Orange 109, Blue 128; no round without an end.
  Easy against Hard: 10 rounds to 60.
- **The push takes 45 seconds, not 75** [call]: at 75 the freighter won 4% of the rounds, at 55 8%, at 35 40%. `push time` in the mode's file.
- **Found on the way:** the two hives' starting spots weren't matched; Orange's queen needed twice as long to her first station, and Blue won two rounds in three.
  Now one hive's spots are the other's mirror image (or the same distance from the freighter), and the seat decides the spot.
- Not yet: bots that throw their pods, catch throws, or do what a teammate types.

## 21. The queens' pods (owner, 2026-12-30, evening)

- **Three pods hang from the map's upper border over each hive**, for which the border went up 12 tiles (the map is 160 x 102 now). One pod for each life:
  the first opens during the countdown, behind the locked doors, and the queen flies out "to use up her first attempt at life"; the second after her first death,
  the third after her second.
- **When she dies** her explosion is seen as ever (0.72 s); then her screen waits at her next pod for the rest of the normal death timer (`EnterDelay`), and so
  does the screen of whoever watches her. The coil round the chamber lights up piece by piece, she takes shape behind the lid's window, it trembles, the lid slides
  apart with steam, and she is there, nose down. A pod she has left stays open and dark, so everybody sees how many lives are left.
- Before a round she is out 3 seconds before the doors open (2 before the later rounds) [call].
- **Regions** `freq0 queen pod 1`, `freq1 queen pod 1` ...: 5 x 6 tiles under a wall. As many for both teams, or none: then queens start as before. With fewer pods than lives
  they are used again from the first.
- **Picture** (`pod` in `make_wasp_art.py`): his third design, "closer to our established graphics theme". A capsule seen from the side, oval or angular, wasn't it; seen from
  above, of the freighter's, dock's and station's own parts, it is. The chamber close to the wall and a plain dark gray bar instead of warning stripes (his changes).
- `.kw die` kills you, to see it.
- Preview: `docs/mockups/killer-wasp-queen-pod.gif`.

## 22. LAN and internet, step 3 (owner, 2026-12-30: "playing with friends lan and internet play, with stats. the next big step.")

- **Who decides what.** Each pilot's own computer: where his ship is, whether an attack hits it, his shield, his death. The host: phase, seats, roles,
  lives, cargo, stations, freighter. A dash is checked along the way it was told, not where the last news of the dasher left him; a dash that meets a
  shield elsewhere ends at once here and not only when that computer says so.
- The host tells the whole state of the match when something in it changes, and once a second in a round (`modes/wasp/net.rs`, `told` and `hear`); between two
  such words every computer runs clocks, freighter and flights on by itself (`watch`).
- **Bots make room** [call]: a team of five with a bot in it is not full for a person. The bot without a place goes first, then a worker, the queen last. A bot comes
  back when he leaves. (In the middle of a match: section 23.)
- When the mode moves a person to another team or out to watch, the host tells his computer (`Sent::Order`) and doesn't listen to older news of his team
  meanwhile. Clicks in the role window aren't shown in the others' chat.
- **Stats** [call: which numbers]: kills, queens among them, deaths, pods home, thrown in, upgrades, claims, time pushing, blocks, time; the best of each below. In the window
  of Base Duel's stats, for five seconds by itself after a match. In the zone's records a match is one game, "Orange won 3 - 1", checked by the players' games.
- **A zone ready to use** [call]: "Killer Wasp", as King of the Hill has one: map, settings, mode and bots built in. After a change of the map run
  `cargo run -p zones --example wasp_mode_file`.
- Arena packs and zone crates take the mode; it brings its map and settings along, as Base Duel does.

## 23. No ship changes, and `.join` (owner, 2026-12-31)

- **Nobody changes ship**, in a match or between matches: roles come from the window where they are picked. Between matches everybody is a worker.
- Picking a role and going to watch (F11) ask for no energy, alone and online, unlike every other mode.
- **Who comes into a match that is on watches.** `.join` opens the window with the places: people "(taken)", bots "Bot: name". F11 or a ship while watching
  opens it too [call]. He may just watch as long as he likes.
- **A bot's place is his at once** (owner, 2026-12-31, later: "a player should never have to wait for the bot to resolve anything"), whatever the bot is doing,
  dead or alive. The bot goes; what it carried, pushed or sat in is free. A worker's place, also of a bot who had become a warrior: he appears in the hive as a
  worker. A queen's: he is the queen and appears just outside the pod that opened first; the lives stay as they are [call]. Before a round he comes out of the
  pod with the others. For a moment nobody can hurt him, as after every return.
- While roles are being picked before a match, who watches may click a role as well and comes in with it [call].
- Who goes to watch in a match gives his place up (a bot takes it) and comes back with `.join`. Nobody changes team in a match.

## 24. Every number there is (owner, 2026-12-31: "a thorough drill-down of their performance, and their team's performance")

- One list of numbers, `modes::wasp::stats::Stat` (78), in seven groups: matches and rounds, roles, kills, deaths, cargo, stations, freighter. The bookkeeping is in
  `wasp/score.rs`. The record book has the same numbers under the same names ("kw-..."), so a new one needs a line in both lists; a test compares them.
- **How a round was won** counts for everybody who was in it, by kind: queen kills, cargo, freighter, time; and lost the same way. Beside it: who **decided** it (the
  last queen kill, the last pod, the push over the line) and who **had a part** in it (did some of what won it) [call].
- A team's column adds its pilots up, but a round won is one round, and the best streak is the best one's.
- **Window**: tabs as before, each with five pages; a click on a pilot shows all his numbers beside his team's and the enemy's. The first page lists the rounds: who won,
  how, who decided it, how long it took. The chat says who decided a round, too.
- **Records** (LAN and internet): the match with everybody's numbers (a click opens a pilot's), his sums, `?stats`. The story of a match says how each round ended.
- A player's game checks what it checked before (kills, deaths, rounds and matches won and lost); the other numbers are the host's word [call].
- Clashes of two strikes aren't counted: the host doesn't hear of those between two other computers.
