# Facts read in Continuum 0.40's program

From `reference/Continuum40.exe` and `reference/Continuum40-analysis` on the owner's PC, 2027-01-02. **Facts only** (numbers, rules, order of events): Continuum has no licence, so none
of its code may be copied. Addresses are for finding the place again. Ships' and weapons' functions are reached through tables: own ship 0x4ac370, weapons 0x4ac4c0.

**How to settle a question** (owner, 2027-01-02): first this program; where it can't tell, the whole reference folder (nullspace, zero, snrrrub, ASSS, the documents) until they agree.

| What | In Continuum | Where | Ours |
|---|---|---|---|
| Hit by a bullet, bomb, burst or shrapnel | less than the ship's radius + 4 px away, across and down | 0x422120 | 3.5 px (C34) |
| Proximity reach | (`ProximityDistance` + level from 0) x 18 - 14 px + radius; thor 3 steps more; below 0 it notices nobody | 0x422143 | built |
| Proximity bomb in its first 25 ticks | goes off at once when it notices somebody | 0x422509 | built |
| After that | `BombExplodeDelay`, or as soon as he gets further away; touching him changes nothing | 0x446033 | built |
| `BombSafety` | nobody within steps x 18 px, across or down: 1 for a plain bomb, `ProximityDistance` + level for a proximity one, + 3 for a thor; mines too | 0x43a950, 0x42315e | built |
| Blast | round, by true distance; half of the shooter's own share off | 0x43ab40 | built |
| Thor's blast | 5 x `BombExplodePixels` | 0x43aee4 | 4 x (C42) |
| `BBombDamagePercent` | for every moving bomb of a ship with `BombBounceCount` above 0, its whole flight; not mines or thors | 0x4176de | built |
| Shrapnel starts | where the bomb was a tick before; harmless at first for 25 ticks | 0x43b0b2 | built |
| Repel | at 0, 30 and 60 ticks; speed set, lifetime begins anew | 0x454100, 0x445e70 | lifetime built; pushes C35 |
| Energy to fire | as much as the cost is enough; super: nothing | 0x423792 | the same |
| Gun and bomb cost of a flag carrier | by the level without the upgrade | 0x42308b, 0x42319c | guns the same, bombs C41 |
| Mines reload | `LandmineFireDelay`; EMP ships `BombFireDelay` | 0x423480 | the same |
| Rocket | only when the ship could fire | 0x422fc3 | built |
| Warp key | full energy; no waiting for weapons, which wait 50 ticks afterwards; leaves 0 | 0x423a33 | built, but 1 point (C38) |
| Settling (`AntiwarpSettleDelay`) | after a portal too | 0x423c15 | built |
| Antiwarp | a square of `AntiWarpPixels` to each side | 0x454430 | a circle (C40) |
| Death | energy below 0; exactly 0 lives | 0x445011 | built |
| Own bomb | never kills, leaves 0 | 0x444ea4 | 1 point (C38) |
| Losing something by damage | only if energy was more than 10 points below full; chance 1 in `DamageFactor` x 200 / damage + 1; 1 bounty less | 0x444e53, 0x44507b | the 10 points built; C37 |
| Shared greens | same team, bounty below `PrizeShareLimit`, not in a safe zone; no warp, glue, super, shields, bricks; who rides on the taker always | 0x43a2f0 | built |
| Drop timer | begins anew at a kill worth `FlagDropResetReward`, or of somebody with flags | 0x42793e | built |
| Start square | (players / 8 x 0x2000 + 0x400) / 96 + 256 tiles, at most `WarpRadiusLimit` | 0x43be5b | built |
| Prize messages | " (n%)" or " MAX" for the five upgrades; no " MIN" | 0x430f80 | C39 |
| Turning | 33 a tick with engines shut down; the first 15 ticks at half speed or a setting | 0x43b196 | C45, C46 |

Not read: menus, sound, network and protection code, the ball, bricks, and flying itself (speed, thrust and bounces were only looked at in passing).
