# C25: the original's modes, commands and settings that we lack

**Status: waiting for the owner's answers.** Nothing here is built. He asked for it on 2027-01-02: "work on bringing in all of these authentic behaviors, and the few smaller commands and
settings. ask for confirmation on the details of these."

Goal: what a player of 1997 to 2010 knows, as it was. Not for Killer Wasp or Sniper 1996. Our own additions stay out unless he asks for them.

Sources: the official disc (`reference/Original_Subspace_Disc_Contents`: each mode's `SERVER.CFG`, `mode details.txt` and map), `template.sss`, the original server's `WhatsNew.txt` and
`commands.txt`, Continuum's texts, C nullspace (`Soccer.cpp`), ASSS (`balls.c`, `points_goal.c`, `jackpot.c`, `periodic.c`, `watchdamage.c`, `objects.c`, `record.c`), Gigamon
(`SpeedGame.cs`, `Voices.cs`, `CarryFlags.cs`). Where Continuum's program can settle a detail it is read first (his rule).

## The modes

| | Rules on the disc | Map |
|---|---|---|
| **Rabbit** | One carries one flag at most (`CarryFlags=2`) and has better guns and bombs, a bomb every 0.35 s, shots at 40% of the cost, one more thrust, 10 x the points for kills (`FlaggerKillMultiplier=9`). After 3 minutes without a kill worth 60 he drops it. Teams of 5. No winner: points only. The text says one flag in the game, the settings say 4. | `_melted.lvl` |
| **Jackpot** | One team carries every flag to win (`FlagMode=0`), up to 16 flags. Half of each victim's bounty goes into the pot (`JackpotBountyPercent=500`); the winners get it. Teams of 6, flags drop after 6 minutes, each kill starts that anew. | `_spiral.lvl` |
| **Running** | As Jackpot, but a flag is kept for as long as its carrier lives. Not on the disc; from Gigamon's example arena. | none of its own |
| **Speed** | The most points when time is up wins; everybody begins with 50 bounty, teams of 3, victory music. Settings: 30 minutes; the text: 1 hour and 30 bounty. Scores begin at 0 on entering and with each game. At the end Continuum shows "Game Over!", the five best, "Your Rank: #2  Your Score: 340 (personal best)". `?time`, `?best`, `*restart`, `*timereset`. | `_jollyr.lvl` |
| **Powerball** | See below. | `_soccer.lvl`, `_romp.lvl` |

### Powerball on the disc

- Two teams: even numbers fly Warbirds, odd ones Javelins (`FrequencyShipTypes=1`); at most 30 play.
- Two balls. Even teams defend the left half's goals, odd ones the right half's (`Mode=1`).
- Each team begins with 3 points; a goal takes one from the other team. Who has all 6 wins (`CapturePoints=3`).
- The carrier can't shoot or bomb. He holds the ball 12 s, then it is thrown by itself; gun or bomb key throws it. Nobody can take it for 0.2 s after a throw.
- Chat: "Team Goal! by NAME", "Enemy Goal! by NAME", "SCORE: Warbirds:4 Javelins:2", "Soccer game over.". `?score`, `*setscore`, `*resetgame`.
- All seven goal modes, up to 8 balls, friction, reach and speed per ship, `UseFlagger`, `BallLocation`, `DisableWallPass`, `DisableBallKilling`, `WinBy`, `Reward`: as their settings say.
- The ball's flight must be the original's to the pixel, over the network too. It is the largest part.

## Commands

| Command | What it does |
|---|---|
| `*ufo` | the staff's UFO ship, on and off |
| `*super`, `*shields` | gives a player Super or Shields |
| `*watchdamage` | tells staff "X took 500 damage from Y L2 bomb having 1400 nrg" |
| `*objon`, `*objoff`, `*objset` | shows and hides a map's pictures, for one player or all |
| `*timer`, `*timereset`, `*restart` | timed games |
| `?best`, `?time`, `?score`, `?sheep` | for everybody |
| `?gamerecord record/play/pause/stop` | records an arena's game on the server and plays it back in an arena (ASSS; the original server had none) |

## Settings that would begin to count

`GreetMessage`, `PeriodicMessage0` to `4` (every so many minutes; a `*` in front: to the whole zone), `SheepMessage`, `TickerDelay` (Continuum's help lines at the bottom), `NearDeathLevel`
(a hit that leaves less energy than that costs 1 bounty), `Spectator:HideFlags`, `Spectator:NoXRadar`, `SpectatorQuiet`, `MaxPerPrivateTeam`, `Wormhole:SwitchTime`, `TimedGame`,
`JackpotBountyPercent`, `ShipChangeInterval`, all of `[Soccer]`, and `Lag:*`/`Chat:Flood*` (ASSS).

`Kill:MaxBonus`, `MaxPenalty` and `RewardBase` stay unread for now: no source says how they are worked out (the template itself: "Let's ignore these for now"). To be looked for in
Continuum's program.

## Voice messages

Continuum: four short recordings per player (32 kB each player), sent to one player in the same arena; "Voice: NAME" is shown; only where `AllowAudioMessages=1`, and a player can refuse them.

## Order

1. Settings and commands. 2. Jackpot, Rabbit, Running. 3. Speed. 4. Powerball. 5. Map pictures by command. 6. Voice messages, recording.

Each new mode has its statistics in the records and `?stats` before it counts as finished (standing rule).

## Questions

1. Rabbit: one flag (the text) or four (the settings)?
2. Speed: 30 minutes and 50 bounty (the settings) or an hour and 30 bounty (the text)?
3. Powerball: exactly the disc's game to begin with?
4. The modes appear in the list where a mode is chosen for an arena; no other menu changes. All right?
5. The disc's own maps in our download?
6. Voice messages: off unless the arena's owner allows them, and each player can refuse them?
7. The order above?
