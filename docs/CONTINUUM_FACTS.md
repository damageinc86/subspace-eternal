# Facts read in Continuum 0.40's program

From `reference/Continuum40.exe` and `reference/Continuum40-analysis` on the owner's PC, 2027-01-02. **Facts only** (numbers, rules, order of events): Continuum has no licence, so none
of its code may be copied. Addresses are for finding the place again. Ships' and weapons' functions are reached through tables: own ship 0x4ac370, weapons 0x4ac4c0.

**How to settle a question** (owner, 2027-01-02): first this program; where it can't tell, the whole reference folder (nullspace, zero, snrrrub, ASSS, the documents) until they agree.

| What | In Continuum | Where | Ours |
|---|---|---|---|
| Hit by a bullet, bomb, burst or shrapnel | less than the ship's radius + 4 px away, across and down | 0x422120 | 3.5 px: the owner keeps ours (C34) |
| Proximity reach | (`ProximityDistance` + level from 0) x 18 - 14 px + radius; thor 3 steps more; below 0 it notices nobody | 0x422143 | built |
| Proximity bomb in its first 25 ticks | goes off at once when it notices somebody | 0x422509 | built |
| After that | `BombExplodeDelay`, or as soon as he gets further away; touching him changes nothing | 0x446033 | built |
| `BombSafety` | nobody within steps x 18 px, across or down: 1 for a plain bomb, `ProximityDistance` + level for a proximity one, + 3 for a thor; mines too | 0x43a950, 0x42315e | built |
| Blast | round, by true distance; half of the shooter's own share off | 0x43ab40 | built |
| Thor's blast | 5 x `BombExplodePixels` | 0x43aee4 | built |
| `BBombDamagePercent` | for every moving bomb of a ship with `BombBounceCount` above 0, its whole flight; not mines or thors | 0x4176de | built |
| Shrapnel starts | where the bomb was a tick before; harmless at first for 25 ticks | 0x43b0b2 | built |
| Repel | at 0, 30 and 60 ticks; speed set, lifetime begins anew | 0x454100, 0x445e70 | built |
| Energy to fire | as much as the cost is enough; super: nothing | 0x423792 | the same |
| Gun and bomb cost of a flag carrier | by the level without the upgrade | 0x42308b, 0x42319c | built; `FlaggerBombFireDelay` in place of the ship's own (0x422f63) |
| Mines reload | `LandmineFireDelay`; EMP ships `BombFireDelay` | 0x423480 | the same |
| Rocket | only when the ship could fire | 0x422fc3 | built |
| Warp key | full energy; no waiting for weapons, which wait 50 ticks afterwards; leaves 0 | 0x423a33 | built |
| Settling (`AntiwarpSettleDelay`) | after a portal too | 0x423c15 | built |
| Antiwarp | a square of `AntiWarpPixels` to each side | 0x454430 | built |
| Death | energy below 0; exactly 0 lives | 0x445011 | built |
| Own bomb | never kills, leaves 0 | 0x444ea4 | built |
| Losing something by damage | only if energy was more than 10 points below full; chance 1 in `DamageFactor` x 200 / damage + 1; 1 bounty less | 0x444e53, 0x44507b | built; what can be lost: table 0x4ab17c |
| Shared greens | same team, bounty below `PrizeShareLimit`, not in a safe zone; no warp, glue, super, shields, bricks; who rides on the taker always | 0x43a2f0 | built |
| Drop timer | begins anew at a kill worth `FlagDropResetReward`, or of somebody with flags | 0x42793e | built |
| Start square | (players / 8 x 0x2000 + 0x400) / 96 + 256 tiles, at most `WarpRadiusLimit` | 0x43be5b | built |
| Prize messages | " (n%)" or " MAX" for the five upgrades; no " MIN" | 0x430f80 | built |
| Turning | 33 a tick with engines shut down; the first 15 ticks at half speed or a setting | 0x43b196 | built |
| A bad prize | no bounty; takes only what the ship has more than it began with, else its energy but for 1 point | 0x42fab0, 0x430f49 | built |
| A good prize the ship can't have | fills its energy | 0x430750 | built |
| After a portal, a brick | weapons wait 50 ticks; as long as after a bomb | 0x423c03 | built |
| Two EMP hits | the longer time stays | 0x43ad2f | built |

**The slow start of a turn (C46; built, owner 2027-01-02), read twice.** The ship notes the last tick in which it didn't turn. Less than 15 ticks after it, it turns at a setting of the ship (offset 0x2cc of its
settings), or, where that is 0, at half its rotation; and never more than one of the 40 pictures a frame. No name for the setting was found, neither in the program nor in any server's
settings. Nullspace (C and Rust), Discretion and dotproduct turn at full speed from the first tick.

**Going through a wormhole (0x43c67b).** Only its centre tile counts (made tile 242 when the map is loaded, 0x451eb1). It takes 80% of the energy, then sends the ship to a start place as a
warp does. `Wormhole:SwitchTime` (0x2e18 of the arena): at 0 the place is drawn at random each time. Else the number it is drawn from is the server's clock divided by `SwitchTime`: for that
long every ship comes out round the same place, give or take 20 tiles (two random numbers of 0 to 19, drawn each time). How near a flying ship must come wasn't seen; nullspace and zero: its
middle on the tile, as ours.

**`NearDeathLevel` (0x444ed5; not built).** Somebody else's hit that leaves less energy than this costs 1 bounty, at most once in 2 s (200 ticks), with a small picture at the ship.

Not read: menus, sound, network and protection code, the ball, bricks, and flying itself (speed, thrust and bounces were only looked at in passing).
