# Base Duel bots: faithful Marvin port (design)

Owner: damageinc86. Written 2026-12-16. Branch `base-duel-bots-behavior-test`.
Replaces the brain part of `2026-12-15-base-duel-bots-design.md`; the Bots
section of the Game mode builder, the match's read-only view for bots and
the session log lines stay.

## Why

The owner played the first version (session log 2026-12-16 05:58) and
found it "not even close" to Base Duel play: the anchor flew straight into
danger ahead of him, rushers showed no shot assessment, and pathing in the
bases was worse than the SVS bots. The causes, found by reading
My-Marvin again:

- Targets were limited to enemies on screen or radar (zero's rule). Marvin
  in a base takes any enemy in the base, so the anchor often had no target
  and fell back to "fly to the enemy tile".
- Distances along the base were measured from the straight-line nearest
  route point (can cross walls). Marvin walks out from the player over the
  base's own area (breadth-first) to the first route point it reaches.
- Movement used zero's steering and path following. Marvin has its own:
  `Arrive` with closing speed `sqrt(2 * thrust * distance)`, a signed-angle
  controller that flies in reverse when the goal is behind, `Forward` /
  `Reverse` overrides, wall feelers near turns, and path nodes culled only
  once a 1.055-radius-wide ray sees past them.
- Shooting had Marvin's rules but not its aim maths (`CalculateShot`
  intercept, `CanShoot` range and safe-tile checks, bouncing-shot search).

## What the owner decided (2026-12-16)

- **Rebuild the entire Marvin stack as a faithful copy** for proper Base
  Duel behaviour: steering, movement, path finding and following, base
  routes and route search, ray casts, aiming, bouncing shots, the danger
  (influence) map, and every Devastation node in Marvin's order with its
  numbers.
- **Auto-prize**: Base Duel bots are given the bounty attaching needs
  (the settings' AttachBounty) so they can **immediately** re-attach to a
  teammate still in the base. (Replaces "collect greens"; Marvin's
  Devastation has no bounty rule, so this keeps its "attach at once"
  behaviour.)
- Claude's extras on top of Marvin are removed: the anchor firing while
  it holds, "push when one against one", rushers ignoring enemies they've
  passed, the last rusher fighting, the greens chase, the Spawn-area greens
  limit. (Owner agreed to removing them, 2026-12-16.)

## Approaches considered

1. **Port Marvin's stack, reusing zero's identical parts** (chosen by the
   owner, 2026-12-16): Marvin and zero share an origin (plushmonkey). Where
   the code is the same, reuse our zero port (MIT). Where Marvin differs,
   write Marvin's version.
2. Keep zero's movement and only fix targeting and distances: cheaper, but
   the owner wants Marvin's flying and shooting too.
3. The tree only (what was built first): rejected by the owner's play.

## Licence

My-Marvin has no licence: its behaviour is reproduced step for step from
reading it (facts), and every line of code is written here. Pieces taken
from zero (MIT, plushmonkey) keep its notice in `THIRD_PARTY_NOTICES.md`.
The region "edge" pass is zero's own `FillSolid` (MIT), which our zero
port left out.

## The stack (all in `bots/src/baseduel/`, Marvin's names in brackets)

Units as Marvin's: positions in tiles, speeds in tiles/s, thrust
`thrust * 10 / 16` tiles/s², rotation raw units (400 = a full turn a
second), times in seconds, radius `Radius / 16` (14 when 0).

- **Ray casts** [`RayCaster`]: grid walk `RayCast(Solid | Edge, from, dir,
  max)` with hit, distance, position, the bounce normal and Marvin's
  corner fixes; `DiameterRayCastHit` (any of 3 rays),
  `RadiusRayCastHit` (centre, or both sides), `SolidRayCast`,
  `RadiusEdgeRayCastHit`; `FloatingRayBoxIntersect`.
- **Map** [`Map`]: solid tiles as Marvin's `IsSolid` (doors solid unless
  the arena's doors are random), `GetOccupyCenter`, mined tiles (enemy
  mines) for path weights.
- **Regions** [`RegionRegistry`]: zero's fill per ship radius plus the
  solid "edge" pass and tile counts; `IsConnected`, `IsEdge`.
- **Path finder** [`Pathfinder`]: per radius, Marvin's tile weights (100
  within the radius of a wall, else `(5 + r) / distance` within `5 + r`,
  else 1), +10 on a mined tile, zero's edges and diagonal-gap rules, A*
  as Marvin's; path points at `GetOccupyCenter`; `GetPathableNeighbor`
  for blocked ends; `CreatePath` keeps the old path while its end is
  within 3 tiles of the goal and the next point is in sight.
- **Base routes and route search** [`BasePaths`, `PathNodeSearch`]: one
  route per base from the freq 0 to the freq 1 warp-in tile;
  `FindNearestNodeBFS` (4-way walk over the base's area, not through
  edges, falling back to the nearest by distance), `GetPathDistance`,
  `FindForwardLOSNode` / `FindRearLOSNode` with edge-ray sight.
- **Steering** [`SteeringBehavior`, `Bot::Move`, `Bot::Update`]: Seek,
  Arrive (as above, max speed + 1), Face, `Steer(override)` with its
  deadzone (half of 9°, halved again while facing), reverse when the goal
  is behind (or `Reverse`), thrust only once it can face the goal;
  `AvoidWalls` (29 feelers, 35 tiles look-ahead scaled by speed) whenever
  the path's next point is within 20 tiles; `Move(target, distance,
  velocity)`.
- **Path following** [`FollowPathNode`]: drop the first point when on its
  tile, cull while a 1.055-radius diameter ray sees the next point, clear
  when the last point is within 2 tiles, `Move(current, 0)`.
- **Aim** [`Shooter`]: `CalculateShot` (intercept, `hit` only when a time
  exists), `BouncingShotHit` (bounce search with padding), `CanShoot`
  (in range and not on a safe tile).
- **Danger map** [`InfluenceMap`]: 1024×1024 values, `Decay` round the
  bot (distance `max_speed / multiplier + 5`), `CastWeapons` (enemy shots
  on screen, by type and damage, with widths for proximity bombs and
  thors, bouncing on), `AvoidInfluence` along the bot's braking distance.
- **Devastation tree** [`DevastationBehaviorBuilder`]: SortBaseTeams →
  SetRegion (the match tells the base) → Attach (with `SetAttachTarget`,
  halting the tree until attached; F7 off on arrival) → Respawn → Toggle
  status → role selector with Marvin's exact nodes:
  FindEnemyInCenter / FindEnemyInBase (Marvin's validity rules: in the
  base any enemy in the area), Repel, InLineOfSight, the anchor's
  `Burst | MineSweeper | AnchorBasePath+FollowPath`, everyone else's
  `(Burst | Repel | ShootEnemy) + MoveToEnemy`, out of sight
  `BouncingShot + (MineSweeper | RusherBasePath | AnchorBasePath |
  PathToEnemy) + FollowPath`, patrol (centre then base). Values as
  Marvin's (45 + braking + energy, hover 7 / 20, stickiness 2.5, burst 7
  tiles or 10%, anchor repel 20%, mine 8 tiles, safe-tile firing).
- **Roles**: one anchor a team (the Bots section), the rest rushers;
  Marvin's Easy is its "Nerf" (+1 aim box, +5 hover).

## Kept from the first version

The Bots section and its rules, the match's read-only base view, the
session log lines, the runner's join/leave lines, the whole-match test
harness, `sim::weapon::project_bullet` (not needed by Marvin's aim; kept
as a look-ahead tool or removed if unused).

## Auto-prize (owner, 2026-12-16)

A Base Duel bot that is alive with bounty below its ship's AttachBounty is
given exactly that bounty by the bot runner (the game acting as the
server, as ASSS would for a bot set). Logged once per life. Nothing else
about the ship changes.

## Goals and anti-goals

- Goal: bots that play Base Duel the way Marvin's Devastation bots do:
  anchors hold back on the route, rushers path in and shoot only clean
  shots, dead bots re-attach at once.
- Anti-goal: anything that changes zero/Trench Wars bots or the game's
  physics; bots that freeze (the match test must still finish).
- Budget: 32 bots ≤ 2 ms a tick (release); path graphs and regions built
  once per ship radius and map (shared by all bots).

## Testing

Each piece against hand-made maps (ray casts and bounce normals, BFS
nearest node, LOS nodes, weights, A* around walls, Arrive's closing speed,
Steer's keys, AvoidWalls, CalculateShot, bouncing shots, influence casting
and decay), closed-loop tests in the real simulation (a bot steers to a
point and stops; follows a path through an L corridor without touching a
wall; an anchor keeps its distance from an approaching enemy; a rusher
only fires with a solution in range), and the whole-match tests on bdeg.

## Left to the builder

File split, names, how the 1024×1024 grids are shared (per radius in the
runner's cache), test map shapes.
