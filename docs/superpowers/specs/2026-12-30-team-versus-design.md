# Team versus: design

*Owner: damageinc86, 2026-12-30. Branch: `kill-game-K4-Team-versus`, from `main`.
Approved by the owner on 2026-12-30 ("i approve"). Built in three parts; see `docs/PROGRESS.md`.*

Marks: **[owner]** he decided it. **[Gigamon]** a rule or value of Gigamon's
`TeamVersusMatch`, `MatchmakingQueues`, `PlayerGroups`, `TeamVersusStats` and
`TeamVersus.conf`, section `4v4pub`. **[call]** Claude's choice, open to change.

## 1. Why, and what would make it good

Idea K4 of the game mode list: 4 v 4 with lives, limited items and substitutes, as in
Gigamon's matchmaking code [owner]. The owner agreed on 2026-12-30 to its public rules, with
every number editable.

**Goals**
- One person alone can type `?next` and be in a 4 v 4 with bots a little later.
- People and bots mix: whoever comes later takes over a bot's seat.
- Leaving, coming back and substitutes never spoil a match for the others.
- With enough people, several matches run side by side and teams are fair.
- LAN and internet zones, all statistics recorded [owner].

**Not in this project:** the league version (rosters, captains, `?allowsub`, full subs,
"burned" items); captains picking teams (K5); more than two teams; replays; more than one
match when playing alone.

**It would be a failure if** flight or weapons changed; an arena without this mode played
differently; the SVS bots flew differently; or a person ever had to wait for bots to finish.

## 2. A match, step by step

1. **`?next`** puts you in the queue; again, it says where you stand. `?cancelnext` (`?cnext`)
   takes you out. `?next -a` queues you again after each match. [Gigamon]
2. **A match is made** at once when eight people wait, or two groups of four, or a group and four
   others [Gigamon]. With fewer, bots take the empty seats [owner] once the first in the queue has
   waited `fill wait`, 20 s [call].
3. **Teams**: groups stay together. The others are split so that the two teams' ratings are as
   equal as possible: all ways to split them are tried [Gigamon]. Bots count too.
4. **Arrival**: who is in another arena of the zone is brought over; 45 s at most [Gigamon].
5. **Ready check**: everybody is at his team's start spot. Turn or fire within 15 s [Gigamon].
   Bots are always ready.
6. **Countdown** of 5 s with the game's counter digits, then ships are reset and it begins.
7. **Lives**: 3 each. Out of lives: you watch. A kill is a point for your team; killing a
   teammate is a point for the other one. [Gigamon]
8. **The end**: a team with nobody left loses. This is looked at 2 s after the last death, so
   both teams can go down together: a draw. After 30 minutes a team 2 points ahead wins;
   else 5 minutes of overtime, in which 2 points ahead wins at once; then a draw. [Gigamon]
9. Everybody goes back to flying freely, and the stats window opens for 5 s, as in Base Duel [call].

**If somebody leaves in steps 4 to 6** the match is called off. The others go back to their old
places in the queue. The one who left can't queue for 5 minutes, who didn't get ready for 3 [Gigamon].
A match made with bots isn't called off [call]: a bot takes the seat. The penalty is the same.

**Between matches** everybody in the arena flies freely. When a match begins, those without a seat
become spectators; until it is over, taking a ship answers "A match is on. Type ?next to play in the next
one, or ?sub to take a free seat." [call]

## 3. Seats, substitutes, coming back

A seat has the lives, the ship and the items; pilots come and go.

- **You leave or spectate**: you have 30 s to come back with `?return`. Then the seat is open to
  others, but it is still yours until somebody sits in it. Leave three times and it is open at
  once, and you can't come back. [Gigamon]
- **Nobody comes**: a bot sits down when the seat opens [call, follows from "bots fill the empty
  seats"]. You can still `?return` and take it back.
- **`?requestsub`** (`?rsub`): you want to be replaced. The change waits until your energy is full, so
  nobody is saved from a death by it. [Gigamon]
- **`?sub`**: sit down in an open seat, or in a bot's. For a bot's seat too, the change waits for the bot's
  full energy. `?cancelsub` (`?csub`) stops waiting. [Gigamon, bots: call]
- **Who sits down** gets the seat's ship, lives and what is left of its items [Gigamon].
- **A whole team gone**: 30 s for somebody to come back, then the others win [Gigamon].
- **Latecomers**: with a bot's seat free in a running match, `?next` says so. A second match
  *with bots* doesn't begin while there is one, so two friends don't end up in two half-empty
  matches [call]. Eight people always get their own match.

**Changing ship**: within 60 s after coming back from a death or after sitting down, twice at most
[Gigamon]. A new ship after a death has full items; after sitting down, what was left. `?sc SHIP` chooses
the ship for your next life.

## 4. Items

A fresh set each life [owner]; what isn't used is lost with the ship. The set is the settings file's
`Initial...` values, so the ship settings editor changes it. The built-in file: 2 repels, 3 rockets, 2 decoys,
2 portals, 1 thor; the Leviathan also 1 brick. Guns level 3, bombs level 2, no greens on the map.

**Greens of killed ships** [owner: yes, replicate]. With `Prize:UseDeathPrizeWeights` = 1, the prize
of a killed ship's green is drawn from `[DPrizeWeight]` instead of `[PrizeWeight]`. In `sim`, off when
missing, so no other arena changes. The built-in file uses it: half of these greens are an item (mostly
decoy or portal), a quarter a full charge, a quarter nothing of use.

`?items` tells your team's repels and rockets [Gigamon].

## 5. Matchmaking [owner: all four parts]

**Ready-made groups.** `?group invite NAME`, `?group accept NAME`, `decline`, `leave`, `kick`, `disband`;
`?group` alone lists it. A group of four queues together when its leader types `?next`. Groups of
another size can't queue as a group [Gigamon]; the answer says how many are missing.

**Several matches at once.** `matches at once` in the mode, 1 to 10, built-in 3 [call; Gigamon 10]. The
zone makes that many copies of the arena when it starts ("teamversus", "teamversus2", ...). A copy nobody
is in stands still and costs next to nothing. There is one queue for all copies, and it sends people
to the copy where their match is. The Arenas list shows copies only while somebody is in them.

**Ratings.** Only a person killing a person on the other team moves a rating [owner, 2026-12-30: "ratings should
only be influenced by human to human kills. bot kills should never influence a pilot's rating's"]. Everybody begins
at 1500. Each such kill counts as a small duel: the killer goes up, the killed one goes down, more when the lower
rated one wins it and more while a pilot is new. The method is the published one of Weng and Lin that Gigamon uses,
here with two "teams" of one pilot [call: he rates whole matches by who won].
- **Never counted**: killing a bot, being killed by a bot, killing a teammate, your own bomb.
- So **winning or losing the match doesn't move a rating** either, nor do assists: with bots in a match, its result is
  partly their doing. The Records window has matches won and lost beside the rating.
- A match in which no person killed another changes nothing, whoever was in it.
- The new ratings are worked out when the match ends, from its kills in their order. A match that was called off
  has none.
- **Making teams**: bots have a fixed strength (Easy 1200, Normal 1500, Hard 1800 [call]), used for nothing but
  splitting the teams evenly. It never touches a pilot's rating.
- A rating belongs to one zone, for LAN zones on the host's computer, and is never added up over zones, as with
  all records. It is worked out from the signed kills, so every player's game can check it.
- `?rating` and `?rating NAME`; also in the Records window.

**Penalties**: section 2. Kept by pilot, so leaving the zone and coming back doesn't help.

## 6. On the screen

```
          [=========== energy ===========]  (Stats for last match)
                       05                      countdown, as in every mode
             Freq 0   7 - 5   Freq 1
              4 left        3 left
                     12:41
```

- Chat after each kill, in Gigamon's manner: "Raptor kb Ann", "Raptor has 2 lives remaining", "Score: 7-5
  Freq 0 -- 4v3".
- "Frequency 0 wins the match!" in the Raptor Hangar letters, as in Base Duel.
- `?matchinfo` lists both teams with lives, ship and who sat there before.
- **Stats window**: the one of Base Duel, with this mode's columns: kills, deaths, team kills, kills alone,
  assists, repels forced from enemies, repels and rockets lost unused, damage given and taken, bomb and gun
  accuracy, times left, time played, rating and its change.

**Energy beside ships** [owner: yes, only where an arena switches it on]. `Misc:SeeEnergy` says whose energy those who
fly see: nobody's, their team's or everybody's (`SEE_NONE`, `SEE_TEAM`, `SEE_ALL`). `Misc:SpecSeeEnergy` says the same for
spectators, who can also be given only the one they watch (`SEE_SPEC`). Drawn as in Continuum (nullspace
`PlayerManager`): the number left of the ship; blue, yellow below half of `InitialEnergy`, dark red below a quarter.
Missing means nobody's, for both. (ASSS's help says so for spectators too, but its code then shows them everybody's.)
The built-in Team versus file has `SEE_TEAM` and `SEE_ALL`, as Gigamon's.

## 7. The mode, the map, the settings

- **Built in**: mode "Team versus (4v4)", a map, a settings file, and the zone "Team versus test zone".
- **Editable**: the Game mode editor gets a list of the mode's numbers for a mode of your own: pilots per team
  (1-8), lives, time limit, overtime, points ahead, all the waiting times, fill with bots, skill of the bots,
  ship changes, matches at once. So 2v2 and 3v3 are copies of the mode. Wheel scrolling, lines light up.
- **Any map** with two start spots [owner]: regions `tv0_1`, `tv0_2`, ... for freq 0 and `tv1_1`, ... for
  freq 1, any number, one is picked for each match. Without such regions, the teams' `[Spawn]` areas of the
  settings file. With neither, the arena builder says why the map doesn't fit.
- **Coming back after a death**: at the settings file's start positions, as always in SubSpace.
- **Licence.** Gigamon's README says "GNU GPLv2" and nothing about later versions. Our AGPL can't take that in.
  So his map can't be built into the game, nor his files or code. We read the rules and write our own; the
  built-in map is a new one, drawn by a script, of about the same size (some 640 x 640 tiles) with cover and
  corridors [call]. The owner can put his copy of `teamversus.lvl` into `maps\` and build an arena with it.
- Flags are off. Greens on the map follow the settings file.

## 8. Bots [owner: in the first version, a set of their own]

Bot set **"Team versus"**, eight bots, behaviour "Team versus fighter": a copy of the SVS fighter, which itself stays
as it is. The mode brings them in and takes them away by itself. On top of the SVS fighting they:
- stay within reach of a teammate, and prefer the enemy a teammate is fighting, the weakest first;
- keep their distance with little energy, and more so on the last life;
- use a repel against what would kill them, a rocket to get away, a portal or a decoy when hard pressed;
- fetch a killed ship's green when no enemy is near.

## 9. How it is built

**Ways considered**

| | What | For | Against |
|---|---|---|---|
| **A (picked)** | A match is rules in `modes`; one queue for the zone; a fixed number of arena copies made at the start | Arenas, records and moving between arenas work as today; the rules can be tested alone | The number of matches is limited beforehand |
| B | Copies made when needed | No limit | The zone, its records and its door assume a fixed list of arenas: large, risky change |
| C | Several matches inside one arena, invisible to each other, as Gigamon's 2v2 boxes | One arena | Ships, shots, sounds, radar and bots would all need "who sees whom" |

**Parts**

| Part | Where |
|---|---|
| Seats, lives, clock, score, subs, end | `modes::versus` (new): whole numbers, 100 ticks a second |
| Queue, groups, making teams, penalties | `modes::matchmaking` (new): works on names and ratings only |
| Ratings | `server::ratings` (new): from the signed kills between people. The kills go from the record when a beacon closes, so each match keeps its list of who killed whom how often, in order |
| Teammates' energy | `sim::settings`, `client` (names on ships) |
| Zone-wide queue, sending people to a copy | `server::arena::House`, `server::door` |
| Playing alone | the same queue with one arena, in `zones::game`. No records or ratings: nothing keeps those for local games yet (L20) |
| Death greens | `sim::prize`, `sim::settings` |
| Messages | `net::msg`: match, seats, queue, "go to arena N". `PROTOCOL` goes up: everybody needs the new build |
| Records | `zones::lan::recorder`, `server::records`, and the check in `client::lan::witness` |
| Bots | `bots::versus` (new) |

The host knows everybody's energy and items already (they are in each position message), so substitutes need
nothing new from the players' games.

**Other branches.** King of the Hill and Killer Wasp also touch `modes::Runner`, the messages and `PROTOCOL` (King of the
Hill is at 21). Ours takes 22 [call]; whoever merges last sorts it out. Nothing of theirs is brought in here.

**Order of work.** 1: the rules, death greens, energy beside ships, map and settings. 2: playing alone with bots; **first build for the
owner**. 3: LAN and internet with one match, substitutes between people; **second build**. 4: records and ratings.
5: groups, copies of the arena, penalties; **third build**. 6: the list of numbers in the Game mode editor; one review of the whole.

**Tests**: every rule above with its number; a match of eight bots to the end, many times over; two people who leave, return and
substitute over a bad connection; two matches at once with sixteen simulated players; that worlds without this
mode give the very same results as before; ratings against the published method's worked examples.

**Session log**: queue, teams with ratings, every change of a seat, ship changes, the end and its reason, penalties.

## 10. Over a network (2026-12-31, on the Killer Wasp branch: the owner wants "the networking for the team versus and king of the hill modes" in the final build)

- The host runs the match; everybody else shows it (`Versus::told` and `hear`). Commands and the wish for a ship go to him as quiet lines (".tv next").
- In a match a player's own computer changes neither ship nor team; the host puts it right if it does. Who comes into the arena watches.
- Who leaves the arena finds his seat again by his name: `?return`. A connection that broke is given up after 30 s; his own 30 s begin then.
- Limited items: his computer is told what his ship may have. Hits and damage are counted from what each player's game says it took.
- **Records**: 23 numbers ("tv-...") in `versus_stats::NUMBERS`; matches as "Freq 1 won 12 - 9" or "Draw 5 - 5". Won and lost count for everybody who kept his seat, out of lives or not.
- **Ratings** (`modes::rating`) are built more simply than section 5 says [call]: each kill between people moves both at once by the same points (Elo's rule, larger while
  they are new) instead of Weng and Lin's method at the end of the match. So a rating is 1500 plus the points won less those lost: two sums, like every other number in the
  signed record, and nobody dodges a loss by leaving. Who meets whom counts as the owner decided: never bots, never the result.
- **Groups** and the **wait** after spoiling a match are as in sections 2 and 5; alone with bots there is no wait.
- Several matches at once and the rules in the Game mode builder: sections 11 to 13.

## 11. Several matches at once from one queue (owner, 2026-12-31)

- `matches at once` (1 to 10, usually 3). When a zone runs, each of its Team versus arenas gets that many copies less one, after all other arenas and named after the
  first ("versus2"). They are never written into the zone's files (`ZoneArena::copy_of`, `lan::zone::Zone::with_copies`), and host and guests make the same ones.
- The copies share a **hall** (`modes::versus_hall`): who is where, queue, groups, ratings, waits. Each copy has its own thread; the first one makes the matches. An arena alone has
  a hall of its own, so there is one way of doing it.
- A match is played in the free copy where most of its pilots are. The others are sent there (`ToClient::Go`, network version 24) with the connection they have. They have 45
  seconds; who doesn't come is treated as one who left before the beginning.
- **Bots fill only one match at a time**: else two friends who queue one after the other would each get a match full of bots. Matches of people only are always made.
- `?next`, `?group`, `?rating` work the same in every copy. `?sub` and `?return` lead to the copy that has the seat; who comes into the zone is told where his seat waits.
- A pilot who comes back while his broken connection still sits in another arena: that arena is asked to let it go (`House::elsewhere`), after 7 silent seconds as within one arena.
- `?stats` adds up the copies, `?scorereset` clears them all; the rating counts every Team versus arena of the zone.

## 12. Leaving before the match begins (owner, 2026-12-31)

- His impression was that there is a short time to `?return` before a match, too. Now there is: the same "time to come back" (30 s), and the match waits. Only then a bot takes
  the seat (or the match is called off) and the wait of five minutes begins. Times out during it don't count for the match.

## 13. Any map: start spots by a scan, and the rules in the Game mode builder (owner, 2026-12-31)

- `modes::versus_spots`. The room that is the arena: the biggest closed one near the middle where ships appear, as the biggest ship sees it with all doors shut. In it four pairs:
  upper left and lower right, upper right and lower left, left and right, top and bottom. Each spot is the open ground nearest to its corner or side (10 tiles of
  room if there are, else 7, 5, 3) and has a radius of up to 12 tiles in which most of the ground is free. A pair needs both.
- One pair is picked by chance for each match, and which team has which side. Ships of a team stand spread out within the radius, never on each other or in a wall.
- Regions `tv0_1` and `tv1_1`, `tv0_2` and `tv1_2`, ... come first; same numbers belong together. "Where teams start: settings" takes Team0 and Team1 under `[Spawn]`.
- Only the start of a match is moved. After a death ships appear as the settings say, as in Continuum, unless the mode says "After a death: start spot".
- Tried on 16 maps of the reference folder (the 4v4 maps of Trench Wars and SVS leagues, Gigamon's `teamversus.lvl`, elim and duel maps):
  `cargo run --release -p modes --example start_spots -- OUT map.lvl ...` draws them.
- **Game mode builder**: Team versus is the third mode. Settings file and map are picked and saved with the mode as for Base Duel, and the arena builder locks them in. Beside
  the arena flown: the spots (a click shows one), all 19 rules with `<` and `>` (`modes::versus_rules::KNOBS`, one table for file and window), rules taken over from
  a saved mode. Changes count at once, or from the next match while one is on. Alone, bots come without waiting.
- "Team versus" is among the built-in settings files.
