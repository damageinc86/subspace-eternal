# Game mode ideas

The big list from the brainstorm of 2026-12-29, kept at the owner's request so it
can be looked up far into the future. **Ideas only: nothing here is approved or
built.** Codes (P1, K2 ...) are never reused; add new ideas at the end of a group.

- S / M / L: a rough guess at the work.
- ★: should be fun with two people and bots.
- Sources: the reference folder (the rules inside the TWCore "multibot" event bots,
  ASSS, Gigamon's server, Catid's plugins, settings files, names of some 1,300 maps)
  and well-known modern games. TWCore has no licence file: facts only.

**Picked first (owner, 2026-12-29):** X1, reworked as a top-down take on Killer
Queen Black, now called **Killer Wasp**
(`docs/superpowers/specs/2026-12-29-killer-wasp-design.md`). Its slow freighter could later serve P1 (payload) as the cart.

## P. Payload and things that move

- **P1. Payload ★ (L).** Attackers push a cart along a track by flying near it. More pushers make it faster, one defender nearby stops it, and it creeps back if abandoned. Checkpoints add time. Teams then swap, and the furthest or fastest push wins.
- **P2. Payload race (L).** Two carts on two tracks, both teams pushing at once.
- **P3. Tug of war ★ (M).** One cart starts in the middle and each team shoves it toward the other's base. It needs no attacker or defender sides.
- **P4. Convoy (L).** A slow bot freighter crosses the map with a health bar. One team escorts it and the other hunts it.
- **P5. VIP escort ★ (M).** One pilot is the VIP, in a weak ship. Get them to the exit alive.
- **P6. Spaceball ★ (M).** *Trench Wars event.* A huge ball drifts toward your planet, and you push it away by shooting it.
- **P7. Train heist (L).** A train loops the map. Fly alongside to steal cargo, then carry it home.

Payload thoughts:

- A map region is only a patch of tiles with no direction. The owner would paint the track plus a start and a finish, and the game would work out the order.
- redstar.lvl already has base mouths and flag rooms marked. The Warzone bots find their way between them, so that route might serve as a first track without drawing a new map.
- Open question: does a Terrier with five riders count as one pusher or six?

## O. SubSpace originals we don't have

- **O1. King of the Hill ★ (S).** Everyone starts with a crown and a timer, and kills keep it alive. The original files use 5 minutes and 3 crown kills to win a crown back. The last crown wins.
- **O2. Speed game ★ (S).** The most points within a set time wins, and personal bests are saved.
- **O3. Jackpot (S).** Kills feed a pot, and the winner of the flag game takes it.
- **O4. Powerball (L).** The real ball, with passing, goals and up to four teams.
- **O5. Hockey (L, after O4).** Face-offs, goalies and periods.
- **O6. Strikeball (L, after O4).** Its Trench Wars settings are first to 7 goals, 20 minutes, 6 a side. Devastation's settings for it are in `testdata/modern`.
- **O7. Buying (S).** Spend points on items (`[Cost]`). An add-on for any mode.

## K. Kill games with rounds

- **K1. Deathmatch ★ (S).** First pilot or team to N kills.
- **K2. Elimination ★ (S).** Everyone has N lives and the last one flying wins. The reference folder has Warbird, Javelin and base versions.
- **K3. Duel boxes ★ (M).** 1v1 or 2v2 in closed boxes, with a queue and rankings.
- **K4. Team versus (M).** 4v4 with lives, limited items and substitutes, as in Gigamon's matchmaking code.
- **K5. Captains draft (M).** Two captains pick teams in turn, then play any team mode.
- **K6. Step elimination (S).** The winning team splits in two and fights itself, until one pilot is left.
- **K7. Wipeout ★ (S).** Get a kill every so many seconds or you're out, and the time keeps shrinking.
- **K8. Payback (S).** If you're killed, you have seconds to kill your killer or you're out.
- **K9. The Most Dangerous Game ★ (S).** Your life is a clock. Kills add time and deaths remove it. You can "invest" time and get it back with 15% interest if you survive.
- **K10. Hunt (S).** You have one secret target. Killing your prey or your own hunter scores, and killing bystanders costs points.
- **K11. Hot potato (S).** *Victim.* One pilot carries a bomb and needs kills before it blows.
- **K12. Bounty hunter (S).** Pilots above a set bounty become the wanted targets.
- **K13. Ship ladder ★ (S).** *medorP.* You start as a Warbird and each set of deaths moves you to the next ship. After the Shark you're out.
- **K14. Gun game ★ (S).** The reverse: every kill moves you up a ship, and the first through all eight wins.
- **K15. Promotion/demotion (S).** Kill equal or higher ranks to climb. Being killed by a lower rank drops you.
- **K16. Kill confirmed ★ (S).** Kills drop a tag. It only scores when picked up, and teammates can deny it.

## T. Teams that change

- **T1. Zombies / infection ★ (S).** Humans who die turn into zombies. Optionally, zombies earn their way back.
- **T2. Conquer ★ (S).** Whoever kills you, you join their team and ship. It ends when one team owns everybody.
- **T3. Gangs (M).** Beaten rivals become your cronies, up to four. Other bosses can steal them, and a crony takes over if the boss falls.
- **T4. Freeze tag ★ (M).** Shot pilots freeze until a teammate shoots them free. Freeze everyone to win.
- **T5. Cops and robbers (M).** Dead robbers go to jail, and touching the base flag opens it. Cops have limited lives.
- **T6. Jailbreak (M or L).** The dead sit in jail until their team scores a goal. A flag could replace the ball.
- **T7. President ★ (S).** The president has one life and everyone else has endless lives. Lose him and you lose.

## H. One pilot is special

- **H1. Rabbit ★ (S).** Carry the flag as long as you can while everyone hunts you.
- **H2. Golden gun (S).** One pilot has the super weapon. Kill them and it's yours.
- **H3. Juggernaut ★ (S).** One very tough pilot against everyone, and the killer takes over.
- **H4. The Killer (M).** A secret killer's shots eliminate you. Guess right and you become the killer; guess wrong and you're out.
- **H5. The Untouchable (S).** One secret pilot must not be shot. Kill them and you are out.
- **H6. Traitor (M).** Like *Among Us*: a crew repairs stations while hidden traitors sabotage and pick people off, with votes.
- **H7. Capital ships (L).** *Battleship, Starcon.* Each team has flying carriers with lives, and small ships must attach to them. No capital ships left means you lose.
- **H8. Commander (L).** One player per team spends points on ships, warps and doors while the rest fight.

## B. Bases, flags and zones

- **B1. Capture the flag ★ (M).** Steal theirs, bring it home, and yours must be there to score.
- **B2. Base assault ★ (M).** Attack, then swap sides; the fastest conquest wins. It could reuse Base Duel's 48 bases.
- **B3. Control points (M).** Capture points in order. Locked points force a moving front line.
- **B4. Domination ★ (S).** Three zones pay points for as long as you hold them.
- **B5. Hardpoint ★ (S).** One zone pays, and it moves every minute.
- **B6. Bomb and defuse (M).** Plant in one of two rooms and defend it. One life per round, with money between rounds as in *Counter-Strike*.
- **B7. Laser tag turf (S).** The more turf you hold, the more each kill is worth.
- **B8. Paint war ★ (M).** Your ship colours the tiles it flies over, and the most colour wins.
- **B9. Nuke the flag room (S).** An add-on: a timed strike everyone inside must flee.
- **B10. Siege (L).** Walls and gates have health, attackers break in and defenders repair.

## C. Co-op against bots

- **C1. Wave defence ★ (M).** Hold a base against growing bot waves and spend points between them. Our bots already know bases.
- **C2. Boss raid ★ (L).** One giant ship made of turrets with phases to learn.
- **C3. Endless run ★ (L).** Like *Risk of Rain*: the danger rises with time, you stack greens and upgrades, and you see how far you get.
- **C4. Base run ★ (M).** Fight through a chain of bases with limited lives.
- **C5. Lane war (L).** A small MOBA. Bot waves march down lanes and players break the towers.
- **C6. Lasting war (L).** *Distension.* Two armies, ranks, and ship upgrades kept between sessions.

## R. Racing and skill

- **R1. Circuit race ★ (S).** Checkpoint regions, laps and best times.
- **R2. Time trial with ghost ★ (S).** Race a recording of your own best lap.
- **R3. Combat race (S).** The same with weapons and greens on the track.
- **R4. Relay (M).** One teammate per section, handing over by touch.
- **R5. Wormhole surfing (S).** Ride gravity to the finish, with safe-zone checkpoints.
- **R6. Speed limit ★ (S).** Your ship explodes if you fly too slowly, and the limit rises.
- **R7. Minefield run (S).** One rocket, a corridor of mines, first across wins.
- **R8. Turret race (S).** Pilot and gunner attached as a pair.

## A. Arena party games

- **A1. Fallout ★ (S).** Stay inside a shrinking circle.
- **A2. Moving circle (S).** Stay inside a circle that wanders, with optional decoys.
- **A3. Battle royale (M).** Start bare, collect greens, one life, closing circle.
- **A4. Sumo ★ (S).** No damage. Repel rivals out of the ring.
- **A5. Dodgeball (L, needs the ball).** Catch a fresh throw and you're out. Trench Wars used 3 seconds and Catid used 1.
- **A6. Light trails ★ (M).** Ships leave walls behind them, as in *Tron*.
- **A7. Golf (L, needs the ball).** Fewest shots to the goal.
- **A8. Turn-based bombing (L).** *GravBomber.* One player fires at a time and buys weapons with damage points.
- **A9. Prop hunt (M).** Hiders look like asteroids or wall tiles.

## X. Brand new ideas

- **X1. Three ways to win (L).** Inspired by *Killer Queen*. Win by killing the enemy's queen three times, filling your base with cargo, **or** riding a slow beast home. The beast is really the payload cart.
- **X2. Extraction ★ (L).** Collect loot in dangerous space, then reach an exit that opens briefly. Die and you drop it all.
- **X3. Gravity storm (M).** Wormholes appear and wander, so safe space keeps changing.
- **X4. Portal heist (M).** Break into a vault, and only a Terrier's portal gets the team out quickly.
- **X5. Power grid (M).** Capturing generators opens and closes the map's real doors, so the layout itself is what you fight over.
- **X6. Last anchor (S).** Only the Terrier has lives. Riders come back endlessly while the Terrier survives.
- **X7. Blackout (S).** Radar is off except near beacons you capture.
- **X8. Playlist (M).** Each round draws a random mode, with one score across the evening.

## Shared parts, and the order suggested then (Claude's view)

| Shared part | Opens up |
|---|---|
| Rounds, lives, clock, teams | nearly all of K, plus A1, A4 and H3 |
| A zone you stand in | B3, B4, B5, then payload |
| A pilot with a role | H1 to H5, T1, T7, P5 |
| Bot waves | C1, C2, C4 |
| The ball | O4 to O6, A5, A7 |

Payload is really a control zone that moves. Order suggested: K2 Elimination
(builds rounds and lives), B5 Hardpoint (who is standing in the zone), P1 Payload.
T1 Zombies and C1 Wave defence as cheap crowd-pleasers along the way. Leave the
ball until it can be a whole project: it must match the original exactly, over the
network too. The owner then chose X1 first.
