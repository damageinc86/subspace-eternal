# C25: the original's modes, commands and settings that we lack

**Status (owner, 2027-01-02):** nothing here is built.

- **Rabbit, Running, Jackpot, Speed, Powerball: later.** "We will eventually make this a game mode to be selected in the arena builder area. so we should leave it for that time in the
  future." What the table says is ready for then. Claude's suggestions, which he didn't reject: Rabbit with one flag, Speed with 30 minutes and 50 bounty, Powerball exactly as on the disc.
- **Maps: not in our download.** "the maps will be shared in a different way, so that users can place them in a folder to select for pairing to a settings file in the arena builder."
- **Voice messages: wanted, in a branch of their own, later.** Off unless the arena's owner allows them; each player can refuse them.
- **The small settings: later, until he has decided where each is edited** (arena pack builder, zone crate editor, arena settings of the Zone Host, or Zone Admin): `GreetMessage`,
  `PeriodicMessage`, `SheepMessage`, `NearDeathLevel` (it is an arena's setting, which he made the condition), `MaxPerPrivateTeam`. The spectators' three: he repeated them without a word
  on when; treated the same.
- **Help lines (`TickerDelay`): not wanted**, "because we will be designing an interactive flying tutorial for subspace eternal in the future".
- **`*ufo`, `*super`, `*shields`, `*watchdamage`: later**, as staff commands in the Zone Host program.
- **`ShipChangeInterval`: left out** ("I agree"). **Map pictures by command, recording: later.**
- **Wormholes: read, asked again** (`docs/CONTINUUM_FACTS.md`): `SwitchTime` is the one thing of this list that is only physics.

- **`MaxBonus`, `MaxPenalty`, `RewardBase`: go on looking** ("feel free to continue looking"). See "Looked for" below.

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

## The small settings, in detail

| Setting | What it does | In our files |
|---|---|---|
| `GreetMessage` | a line for whoever enters the arena | Trench: "Enter the Trench!" |
| `PeriodicMessage0` to `4` | `<every so many minutes> <first after so many minutes> text`; a `*` before the text: to the whole zone | none |
| `SheepMessage` | the answer to `?sheep`; ours always says the disc's line | Trench: a web address; King: "Map created by Nivag" |
| `NearDeathLevel` | `docs/CONTINUUM_FACTS.md` | 0 (off) everywhere |
| `SpectatorQuiet` | 1: spectators can't talk to those who play | 0 everywhere |
| `Spectator:HideFlags`, `NoXRadar` | 1: spectators don't see dropped flags, have no X-Radar | 0 everywhere |
| `MaxPerPrivateTeam` | most on a private team; 0: as `MaxPerTeam` (the original's template; ASSS: closed) | Trench 25, Killer Wasp 5, else 0 |
| `Wormhole:SwitchTime` | how long a wormhole keeps sending ships to the same place; 0: another each time | King 1000 (10 s), else 0 |
| `TickerDelay` | Continuum's help lines, one after the other; where it draws them is still to be read | |
| `ShipChangeInterval` | ASSS only: 5 s between two ship changes if the setting is missing. The original had none, so Claude's advice is to leave it out | none |

## Voice messages

Continuum: four short recordings per player (32 kB each player), sent to one player in the same arena; "Voice: NAME" is shown; only where `AllowAudioMessages=1`, and a player can refuse them.

## Looked for: `Kill:MaxBonus`, `MaxPenalty`, `RewardBase`

- `template.sss`: MaxBonus "if you have flags, can add more points per a kill", MaxPenalty the same downwards, RewardBase "shown added to a person's bty, but isn't added from points for a
  kill". ASSS sends them to the client and says "FIXME: fill this in". No server in the folder works with them, so the client must.
- Continuum's program, 2027-01-02: the settings are kept shuffled (AntiWarpPixels at 0x2a5c of the arena, EngineShutdownTime 0x2bf4, ProximityDistance 0x2d18, BombExplodePixels 0x2dc4,
  NearDeathLevel 0x2f54) and unpacked indirectly, so searching for known places didn't lead to where it is done. The texts for a name and its bounty ("%s(%d)", 0x4ad834) aren't
  referred to openly either. Next: the code that answers a kill message.
- All settings files of ours have 0 or what the disc had, and nothing reads them.

