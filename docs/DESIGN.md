# Subspace Eternal — Design Document

Name: **Subspace Eternal** (owner, 2026-12-24: the name for everything in this
repository, the program `subspace-eternal.exe` included; "Subspace Reborn" was
the working title). A ground-up re-programming of the classic
SubSpace / Continuum, with original physics kept identical, modern networking,
and zero-knowledge setup for players who want to host their own zone.

## Goals (in priority order)

1. **Physics identical to the original.** Same 100 Hz fixed tick
   (centiseconds), same integer math, same tile collisions, same ship-setting
   names and units as classic `.cfg` files (e.g. `Warbird:MaximumThrust`,
   speeds in the original units). Behaviour must be verifiable by automated
   tests against reference values.
2. **Modern, easy networking.** Hosting a zone must be as easy as a TF2 /
   Risk of Rain / Killer Queen Black lobby: click buttons, pick values, done.
   - *Listen server*: "Host Lobby" button in the client runs the server
     embedded in the same process.
   - *Dedicated server*: the same server code as a standalone headless binary
     for a VPS (e.g. vultr.com), with an optional web/GUI admin. One file to
     install, no config editing.
   - Discovery: join by IP, shareable join codes, LAN discovery, and an
     open-source directory/relay service that anyone can run (client can list
     several). No single party controls it.
   - NAT traversal: UPnP/NAT-PMP auto port-forward, UDP hole punching via the
     directory, relay fallback.
   - Transport: modern UDP (QUIC via `quinn`, or `renet`), encrypted.
3. **Live editors and wizards (Reticulum-style).** Live ship-settings editor
   that broadcasts changes to connected clients; zone-setup wizard;
   game-mode wizards with every option exposed as UI (sliders, checkboxes,
   value fields such as round time). No manual config file editing ever.
4. **Built-in bots and game modes.** No DLL injection (MervBot/ZeroBot era is
   over). Common modes (CTF, deathmatch, KOTH, jackpot, flag games, base) are
   built-in modules configured by wizard. Custom logic via a sandboxed
   scripting language (Lua via `mlua` or Rhai) dropped into a folder.
5. **Graphics.** Use the original graphics. Ship-pack selector in the client
   (as players did back in the day). A zone can select a special ship pack in
   the setup wizard ("Browse for ship pack"); joining players download it
   automatically (like old `.lvz` downloads). Rights: the user has confirmed
   there are no rightsholder issues (other "Subspace ..." clones exist and the
   original reverse-engineered client is on Steam).
6. **Legacy import.** Import existing `.cfg` ship settings and `.lvl` maps.

## Future gameplay ideas (not scheduled)

Kept here so later milestones can design for them. Anything from this list
must be **opt-in** (a game mode or zone module) and must never change the
classic physics or settings of a normal zone.

### Licence: GNU AGPL 3.0 or later (owner, 2026-12-01)

The whole project is under the **GNU Affero General Public License,
version 3 or later** (`LICENSE` = the official text, verbatim; notice in
`README.md`). History: Stardock Shared Source (2026-11-28, to allow
Stellar Frontier code) → MIT (briefly, 2026-12-01, never published) →
AGPL. Stellar Frontier is set aside as distant-future inspiration; nothing
in the game refers to it and none of its code was ever copied in.

Why AGPL (owner): so ASSS and OSS code can really be used and changed,
for the end goal of zones built in the standalone game (hangar stations,
editors) and deployed as server packages run by a server-management
program on a VPS.

What it means:
- Anyone may use, change and share the game. Selling is allowed in law,
  but anyone sharing a changed version, **or running a changed version as
  a server that players connect to (section 13)**, must offer its full
  source under the AGPL. (Owner told: it does not ban charging, but no one
  can lock the code up.)
- **Our servers must offer their source to players.** To do (server
  milestone): the zone tells players where the source is (e.g. a line in
  the welcome text and `?source`), pointing to this repository or a source
  zip shipped with the server package.
- **Code from other projects:**
  - GPL "version 2 or any later" (ASSS: checked in its `LICENSE`, "either
    version 2 ... or (at your option) any later version") and GPL-3/AGPL-3
    code may now be copied and changed. Keep its copyright notices, mark
    changed files with what changed and when, and list it in
    `THIRD_PARTY_NOTICES.md`. ASSS exceptions: `util`, `pathutil`,
    `protutil`, `md5` are public domain; `rwlock.c/.h` have an unknown
    licence, so do not copy them.
  - OSS: noted as GPL-2.0-or-later; check each file's header when copying.
  - GPL-2.0-only code cannot be used (incompatible with AGPL-3).
  - MIT/BSD/Apache code and dependencies are fine (keep their notices).
  - No licence (nullspace-rs, MERVBot, zero unless its licence says
    otherwise, Gigamon's SubspaceServer until checked): facts only.

What it has that SubSpace does not:

- **Solar systems:** planets and asteroids on orbits (orbit radius and
  angle per body), several named star systems, travel between systems via a
  "quantum drive" module, optional planet/ship gravity settings.
- **Colonies and territory:** races colonize planets; colonies build and
  defend; loyalty and defection over time; option to allow surrender.
- **Modular ships:** each ship class has a hull volume and a number of
  module slots. Module types: power, engine, fuel, shields, armor, sensors,
  boost, brake, beams, missile tubes (missiles, heat seekers, smart
  missiles, bombs, mines), countermeasures, stealth, ram, docking, factory
  (starbase). Modules have volume, mass, power use and damage values.
- **Ranks unlock ships:** 17 ranks (Cadet to Deity) earned by score and
  kills; higher ranks unlock bigger hulls (Scout -> Destroyer -> Cruiser ->
  Battleship -> Dreadnought -> Starbase), plus freighters and pirates.
- **Races:** several races (Terran, Arcean, Drengin, pirates) with their own
  ship designs and planets.
- **AI robots with duties:** bots assigned roles (colonize, attack, harass,
  protect) that change with rank.
- **Text-defined scenarios:** scenarios are data files built from
  reusable sections with `#INCLUDE` and parameters, so players made "mods".
  It even shipped a "SubSpace" scenario (`subspace.scn`).
- **Nexus:** an online list of servers including player-made scenarios,
  similar to our planned directory service.

Possible fits for this project: a "frontier" game mode (planets, colonies,
territory) built on the same physics; a ship-loadout editor alongside the
ship-settings editor; rank-based ship unlocks tied to the stats ledger;
role-based built-in bots; scenario packs shared like ship packs.

## Milestone 4 plan: prizes and weapons (owner asked for this next)

All rules go in `sim` (integer, deterministic, tested), drawn and heard in
`client`. Reference for exact behaviour: nullspace-rs
(`ship_controller.rs`, `simulation/weapon_simulation.rs`, `prize.rs`,
`weapon.rs`), cross-checked with zero; ASSS for server-side prize and
damage rules (facts only, GPL). Settings names/ranges: `docs/SETTINGS.md`.
Graphics and sounds already in `assets/`.

1. **Energy and ship state:** energy, recharge, afterburner (cost,
   Maximum thrust/speed), Initial/Maximum/Upgrade values, engine shutdown,
   safe zones, death and respawn (EnterDelay), HUD energy bar/number.
2. **Guns:** bullet levels 1-3, speed, alive time, fire delay and energy,
   double barrel, multifire (angle, delay, energy, toggle), bouncing
   bullets, wall hits, damage (incl. ExactDamage and DamageFactor), sounds.
3. **Bombs and mines:** levels 1-3, speed, alive time, explode delay and
   radius, bounce count, proximity, EMP, bomb thrust (recoil, may be
   negative), shrapnel (count, speed, bouncing, damage), mines (MaxMines,
   TeamMaxMines), explosions.
4. **Items:** repel, burst, decoy, rocket, brick, portal, warp, thor;
   toggles stealth, cloak, X-radar, antiwarp (energy drain, statuses).
5. **Prizes ("greens"):** placement and timing (PrizeFactor, PrizeDelay,
   MinimumVirtual, UpgradeVirtual, PrizeMin/MaxExist, PrizeHideCount,
   PrizeNegativeFactor, PrizeWeight table), pickup, negative prizes,
   multiprize, death prizes, prize sharing, all prize effects.

### Phase 1 built (2026-11-28): energy, afterburner, death and respawn

All in `sim` (`ship.rs`, `player.rs`, `spawn.rs`, `rng.rs`, `cfg.rs`),
following nullspace-rs and cross-checked with zero:

- **Energy** is kept in 1/1000 points. A ship starts with
  `InitialEnergy` (full); `InitialRecharge` is added every tick (so the
  setting is energy per 10 s), up to the ship's maximum.
- **Initial values are capped at Maximum when a ship spawns** (energy,
  recharge, rotation, thrust, speed): both references do this. So a file
  with Initial above Maximum is allowed and kept as written, but the ship
  plays at the Maximum value.
- **Afterburner** (Shift): on only while forward or backward is held and
  energy is *more than* `AfterburnerEnergy`; it thrusts with
  `MaximumThrust`, caps speed at `MaximumSpeed`, and costs
  `AfterburnerEnergy` per tick, taken *before* recharge (with recharge above
  the cost the ship stays at full energy, as in Continuum).
- **Engine shutdown** (`Prize:EngineShutdownTime`, x3 for the negative
  prize; a longer running shutdown is kept): no thrust, but turning,
  afterburner cost/speed and recharge carry on.
- **Safe zone**: the tile under the ship's centre is 171. No damage there
  (firing rules come with weapons).
- **Death**: at 0 energy the ship explodes (72 ticks, `explode1.bm2`); the
  wreck drifts with its last speed during the explosion, then leaves the
  map; it comes back `EnterDelay` + 72 ticks after dying (SVS: 2.72 s) at a
  start position, as new, flashing 54 ticks (`warp.bm2`). Changing ship
  also puts the new ship at a start position.
- **Start positions** (`sim::spawn`): `[Spawn]` team areas if set, else a
  random clear spot near the centre that widens with the player count
  (capped by `Misc:WarpRadiusLimit`), or the team's half/quarter with
  `Radar:RadarMode` 1-4; seeded with the game tick through the original
  random number generator. The references differ on small details here
  (see the notes in `spawn.rs`); starts are random either way.
- **HUD** as in the reference client: energy number top right in
  `engyfont.bm2` digits; energy bar top centre (`hlthbar.bm2` frame and
  `gradient.bm2` colours: settings maximum, ship maximum, current energy
  turning to the warning rows below 50% and 25%).
- **Settings files**: `sim::cfg` reads `.cfg`/`.conf` files (case-insensitive,
  missing = 0, 16-bit wrapping); the built-in SVS defaults are read from
  `testdata/svs/svs.cfg` instead of a hand-typed table.
- **Temporary test commands** typed in chat until weapons and prizes exist:
  `?kill` and `?shutdown`. Remove when phase 2/5 make them unnecessary.
- Sounds: see "Sound" below.
- Not yet: ship exhaust, EMP, and the rules that need weapons or prizes
  (bounty, self-damage, prize loss).

### Phases 2-4 built (2026-11-28): the full weapons system

The owner asked for bigger steps, so guns, bombs, mines and all items were
built together. In `sim`: `weapon.rs` (weapons in flight), `world.rs` (an
arena: players, firing, damage, warps, bricks), `prize.rs` (prize effects and
start-up prizes), `trig.rs` (exact any-angle trigonometry). In `client`:
`combat.rs` (keys, drawing, effects, indicators, sounds).

- **Everything in the original's rules:** bullets L1-L3 (and L4 graphics),
  bouncing bullets, multifire (`MultiFireAngle`), double barrel, bombs
  L1-L3 with bounces, proximity (sensor arms, explodes when the target moves
  away or after `BombExplodeDelay`), EMP (no recharge for a while), thor
  (through walls), mines (`MaxMines`, `TeamMaxMines`, not on top of each
  other), shrapnel (even or `Random`, bouncing, inactive first 1/4 s),
  bomb recoil (`BombThrust`), repel (pushes enemy ships and weapons, turns
  mines into bombs), burst (live after its first bounce), decoy, rocket,
  brick walls, portal and warp (full energy needed; portal free), the four
  toggles with energy drain (cloak drops when firing), fire delays and
  energy costs, `DisableFastShooting`, Super and Shields, safe zones (no
  firing: the ship stops instead), damage (random up to full unless
  `ExactDamage`, bomb falloff, the shooter's own nearness halves it), **your
  own bomb never kills you** (leaves 1 point), hits can knock a prize off
  (`DamageFactor`), wormhole gravity on bombs (`GravityBombs`).
- **Start-up prizes:** ships get `InitialBounty` random prizes from the
  `[PrizeWeight]` table on every spawn. SVS gives 0, so an SVS Warbird
  starts with L1 guns and no bombs or items, exactly as in SVS.
- **Exact integer maths:** the references aim multifire, burst, shrapnel,
  repel and gravity with floating point. `sim` computes the exact values
  in integers instead (Taylor series in 10^18 fixed point, exact at 0, 30,
  90 degrees; `isqrt` for scaling to a speed), so results are the same on
  every computer. They agree with the 40-direction table everywhere and can
  differ from a float client by 1 unit in rare borderline cases.
- **Bricks** are placed by the server in the original. Until the server
  exists, `World` lays them with the "lateral" rule of the C# ASSS port
  (across the facing direction, `BrickSpan` long, stopping at walls).
- **On screen:** weapons with their original pictures and animation
  timings, bullet and bomb trails, bullet/bomb/EMP explosions, bomb flash,
  repel, decoys drawn as the owner's ship, team/enemy bricks, the portal
  marker; indicators down both edges as Continuum (right: gun and bomb
  level/type, stealth, cloak, X-radar, antiwarp; left: burst, repel, decoy,
  thor, brick, rocket, portal with counts; a stub when you don't have it);
  portal/shield/super timers; notices in yellow in chat.
- **Keys** (Continuum's, as nullspace-rs sets them up): Ctrl guns, Tab
  bombs, Shift+Tab mines, Shift+Ctrl repel, Delete multifire, Shift+Delete
  burst, Home stealth, Shift+Home cloak, End X-radar, Shift+End antiwarp,
  Insert warp, Shift+Insert portal, F3 rocket, F4 brick, F5 decoy, F6 thor.
- **Sounds:** see "Sound". Firing: `gun1-4`, `bomb1-4`, `ebomb1-4`,
  `mine1-4` by level, `repel`, `decoy`, `burst`, `thor`; explosions
  `explode0` (bullets), `explode2` (bombs), `ebombex` (EMP), `explode1`
  (ships); toggles their own sound on, `off` off, `multion`/`multioff`;
  `warp`, `warppnt` (portal placed), `rocket1` then `rocket2` looping,
  `wall` (bricks). Other ships' sounds are quieter with distance.
- **Graphics follow the level (owner, 2026-11-28):** a weapon's level and
  type choose the row of its picture sheet (see `assets/graphics/README.md`)
  and its sound, so prize upgrades show and sound right. Engine exhaust and
  rocket flames as nullspace-rs `exhaust.rs` (a puff every 8 ticks while
  thrusting, two side by side, three for a rocket; client-only visuals).
- **Test commands** until the server and prize pickups exist: `?prize`
  (one random prize), `?prize all` (every weapon and item the ship may
  have), `?kill`, `?shutdown`, `?sound`. Developer option
  `SSR_AUTOPILOT=bombs` fires bombs for screenshots.
- **Not yet:** bounty/kill rewards (server), turrets/attach, flags,
  powerball. (Wormhole gravity, weapons on the radar, death prizes and camera
  shake: built 2026-11-28, see "Small items built".)
  Screenshots: `docs/screenshots/m4-*.png`.

### Phase 5 built (2026-11-28): prizes on the map

`sim::greens` (rules from plushmonkey's nullspace, cross-checked with
nullspace-rs `PrizeManager`): every `PrizeDelay` ticks (SVS 3 s)
`PrizeHideCount` (30) spots are tried in a square around the map centre
`MinimumVirtual + UpgradeVirtual x players` tiles wide (SVS 262 for one
player); a green is placed on an empty tile while there are fewer than
`PrizeFactor x players / 1000` (SVS: **one per player**), lasting
`PrizeMinExist`-`PrizeMaxExist` ticks (40-80 s), its prize from
`[PrizeWeight]` with one in `PrizeNegativeFactor` bad. Touching it gives
the prize (Warp moves you to a start spot), +1 bounty, the `prize` sound
and the prize message in green (`MAX`/`MIN` at the limit). Greens show on
the radar as 2 x 2 dots in the prize colour (`colors.bm2` row 23).

The seed normally comes from the server, the same for everyone, and the
server replaces it now and then (with its security check packet); a new
seed also restarts the `PrizeDelay` count (C nullspace
`OnSecurityRequestPkt`). Until Milestone 3 `greens::SeedSource` plays the
server's part: a seed from the clock at start-up, then a fresh random seed
every minute (`SeedSource::INTERVAL_TICKS` = 6000), **as ASSS does**:
`core/security.c` makes new green and door seeds 25 s after the server
starts and then every 60 s (Gigamon's C# server: the same), and sends the
current seeds to each player entering the arena. Milestone 3's server
must do the same. `SSR_SEED=n` fixes one seed for
screenshots. As in the reference, a prize that comes out as 0 (all
`[PrizeWeight]` values 0) places nothing. Timing itself is not random in
the original: a round every `PrizeDelay` (SVS 3 s); the randomness is in
the 30 spots tried, the prize and how long it lasts (40-80 s). Not yet: death prizes (`DeathPrizeTime`, server-sent).

Note for the owner: SVS gives one green per player in the arena, so
alone there is only ever one green at a time; with 20 players there are
20. The game-mode editor will be able to change `PrizeFactor`. The test
command `?players N` (owner found the single green too hard to spot,
2026-11-28) spawns greens as if N players were there (`World::green_players`,
test only; `?players 1` back to normal).

**Starting weapons (checked 2026-11-28, owner asked):** SVS ships start
with `InitialGuns` (L1 for most; Terrier L2) and `InitialBombs` 0, except
Leviathan and Weasel (L1). No bombs means no mines either (mines are
bombs). Bombs come from greens, as in SVS. `InitialBounty` is 0 for all.

### Small items built (2026-11-28, session 4)

- **Wormhole gravity (ships):** every tick, between turning and thrust, a
  ship within reach of a wormhole (squared pixel distance + 1 below
  `|Gravity| x 1000`) gains `Gravity x 1000 / distance` speed toward its
  centre (negative pushes away), with an exact integer direction as bomb
  gravity. While pulled, `GravityTopSpeed` is *added* to the top speed:
  ASSS `clientset.def` says "how much faster they can go" (nullspace-rs
  adds; C nullspace/zero use it as a floor, which with SVS's 100 would do
  nothing). SVS: Gravity 1500 (reach about 1225 px), GravityTopSpeed 100.
- **Going through a wormhole:** when the ship's centre lands on the
  wormhole's centre tile (C nullspace and zero; nullspace-rs uses 40 px)
  it goes to a start position, stops, and keeps 20% of its energy (at
  least 1 point), with the warp sound (zubspace). For
  `Wormhole:SwitchTime` everybody comes out round the same place (owner,
  2027-01-02; `docs/CONTINUUM_FACTS.md`); 0, as in SVS: another each time.
- **Weapons on the radar** (zubspace): bombs and thors only if the ship's
  `SeeBombLevel` is set and the bomb's level is at least that (SVS: no
  ship), mines only with `SeeMines` (SVS: Lancaster); decoys always. Bullets,
  shrapnel and repels never show. Since 2026-12-24 (owner), as nullspace and
  zero: bombs and mines flash grey (`colors.bm2` row 35); any bomb, mine or thor
  going off leaves a red flash for 1.25 s (row 37); your portal is a white pixel
  going round a square one and a half times a second.
- **Death prizes:** when a ship dies the server picks a prize (ASSS
  `game.c`: `Prize:TeamkillPrize` for a teamkill if
  `Prize:UseTeamkillPrize`, otherwise a weighted random prize from
  `[PrizeWeight]`, never a bad one) and, if the ship was moving, a green
  appears exactly where it died for `DeathPrizeTime` (SVS 8 s), covering
  one tile from there (C nullspace `SpawnDeathGreen`). Until Milestone 3
  the game picks the prize itself. `?kill` now counts as a real death.
  Not yet: `UseDeathPrizeWeights` / `[DPrizeWeight]`.
- **Camera shake** (C nullspace `Game::Update`): when a bomb, thor or
  proximity bomb hurts you, the view wobbles for `Bomb:JitterTime` ticks
  (SVS 0.72 s) by up to `JitterTime / 100` tiles (at most 2), fading out.
  The ship stays still in the world. Settings > Video > Screen shake scales
  it (100% = original).

### Settings window (owner's mockups, 2026-11-28)

Menu bar item **Options** (Esc then O, or click) opens a Settings window
drawn after `docs/mockups/settings-*.png` (592 x 358, tallfont colours:
red headings, green names, white values, yellow arrows and buttons;
highlighted line (24, 57, 16)). The bar gained an `-= Options =-` button
with an `ESC+O` hint; the whole bar moved 96 px left to stay centred.
Owner, 2026-11-28: **no Accessibility section** (it was going to be font
colour themes, not now).

- **Video:** Resolution (owner, 2026-12-13: replaces the Zoom line; presets
  960x540 to 3840x2160, default 1280x720; the game window's inside in real
  screen pixels, whatever Windows' display scaling; choosing one leaves
  either fullscreen and applies at once; a size too big for the screen
  shrinks to the largest preset that fits; Ctrl+= / Ctrl+- still zoom in
  game), Fullscreen (at once),
  Vsync (next start), **Screen shake** 0-100% (owner: a slider from full
  strength down to none), **Light effects** 0-100% (see below; default 50%).
- **HUD:** HUD size (50-300% of an automatic size: 1x up to about 1350 px
  tall, 2x for 4K), Radar size, Radar zoom, Names on ships (Off / Name /
  Name & bounty, "You(3)"), Chat lines (Auto = 8, more with menus open),
  Name column (4-24 letters), Frame rate (F12 in game).
- **Audio:** Mute (next start), Volume (default 60, as the mockup), Voice
  volume (stored; no voices yet).
- **Keys:** all 34 actions with Continuum's defaults (mockup), Change /
  Add / Clear, "Restore Continuum defaults". A binding is a key plus
  modifiers that must be held ("Shift+Tab") or must not ("(no Shift)
  Tab"); a modifier pressed and let go on its own binds the modifier
  ("Shift"). Binding a key takes it off any other action; adding a Shift
  version of a plain key makes the plain one "(no Shift)" and the other
  way round, so the two never both fire. Repel fires whichever of Shift /
  Ctrl comes second, as in Continuum. Not in the game yet (kept for later):
  Statbox, Statbox up/down, Attach, Detach turrets, Spectate, Graphics.
  Built: all flying and weapon keys, Menu, Big radar, Show fps, Zoom,
  Screenshot (PNG next to the program).
- **Gamepad** (`gilrs`; Linux builds need `libudev-dev`): the left stick
  always steers and thrusts; buttons per action (mockup defaults: d-pad and
  R2/L2 fly, L1/R1 afterburner, south guns, east bombs, west mines, north
  multifire, select warp, start menu). Change / Clear, restore line.
- **Macros:** a key sends a chat line as typed (prefixes work). A macro
  on a key that types a character only fires while the chat line is empty,
  and then the character is not typed.

Keys in the window: Up/Down line, Left/Right value or button, Enter
change, Tab / Shift+Tab section, PgUp/PgDn, Ctrl+S save, Esc close (a
first Esc with unsaved changes warns). Mouse: click, wheel. Changes apply
at once; Ctrl+S writes `settings.cfg` next to the program (`[Video]`,
`[HUD]`, `[Audio]`, `[Keys]`, `[Gamepad]`, `[Macros]`; unreadable values
keep their defaults). Zoom and HUD size are drawn with two camera layers
(`client::view`): the world and the HUD each draw in "window / scale"
pixels.

### Light effects (owner's request, 2026-11-28)

Not in the original; a picture only, never the simulation. Weapons in
flight, exhaust and rocket puffs, and explosions give off light in the
average colour of the picture frame they show at that moment (brightened),
fading with their animation. Shown as a faint glow round the source and
as light on the map tiles nearby (a half-resolution light map; tiles are
drawn a second time through it, adding the light to their own colours, so
empty space stays black). Reach: bullets/shrapnel 56 px, bombs/mines 88,
exhaust 40, rockets 64, repel 96, explosions 160. Settings > Video > Light
effects sets the strength (0% = off, the original look). If the graphics
card can't run the two small shaders, the game simply has no lighting.

### Code from other projects (licences, 2026-11-28)

- **plushmonkey's nullspace (C++), MIT:** may be copied with its notice.
  The weapon, damage and prize rules and the game's notice messages follow
  it; its notice is in `THIRD_PARTY_NOTICES.md` (shipped in every release).
- **zubspace, MIT:** the Continuum sound files came from its repository;
  notice included too.
- **nullspace-rs: no licence published.** That means all rights reserved,
  so it is only read to cross-check rules, never copied. (Earlier notes
  called it MIT by mistake; that was the C nullspace.)
- **oss-client (OSS) and ASSS, GPL-2.0-or-later:** read for facts only
  until 2026-12-01; since the project moved to the AGPL (see "Licence")
  their code may be copied and changed, with their notices kept.

### Signed and unsigned settings (answers the open 16-bit question)

The original settings packet stores every setting at a fixed place with a
fixed type; nullspace-rs `arena_settings.rs` records the layout. That is
the list the owner asked for. In short:

- **Signed (i16):** per ship `Gravity`, `GravityTopSpeed`, `BulletSpeed`,
  `BombSpeed`, `TurretThrustPenalty`, `TurretSpeedPenalty`; and almost all
  arena-wide 16-bit settings (`Kill:EnterDelay`, `Prize:EngineShutdownTime`,
  `Misc:WarpRadiusLimit`, `Misc:BounceFactor`, prize, door, flag, repel,
  brick, shrapnel and flagger settings, `[Spawn]` X/Y).
- **Unsigned (u16):** every Initial/Maximum/Upgrade value, all energy and
  fire-energy costs, fire delays, `BombThrust`, `BurstSpeed`, `Radius`,
  `DamageFactor`, `[Spawn]` radius. Counts (MaxMines, repels...) are 8-bit.

`sim` settings fields use exactly these types, so any value a legacy
file holds is read the way the original read it. **Phase 3 must check
`BombThrust`** (the recoil that pushes your own ship back when you fire a
bomb): the packet type is unsigned, yet one zone file writes
`BombThrust=64536` (-1000 as a signed number); how the original client
applied that needs checking before bombs are built.

### Owner decisions on settings (2026-11-28)

- **SVS is the testing baseline.** `testdata/svs/svs.cfg` defines what
  "correct" means for behaviour and for hand-checked test values. The
  heavily customized zone files in `testdata/modern/` stay only as
  robustness checks (nothing crashes, ends up inside a wall, or breaks the
  rules); never take behaviour cues from them. Odd values there (negative
  speeds, wrapped numbers) were legacy workarounds.
- **No more "off switches" by strange values.** In the old ecosystem zones
  turned features off with tricks (a zero, negative or wrapped value). In
  Subspace Eternal the game-mode editor (Milestone 6) has explicit
  parameters, e.g. "bombs allowed" yes/no, and the game itself enforces
  them on ships and behaviour. Legacy files are still read faithfully, but
  new features are never designed around those tricks.

### Sound (built 2026-11-28)

**Sound set (owner's choice):** the complete 76-file Continuum set,
taken from zubspace's `assets/sound`, is built into the client
(`assets/sounds`, see its README for what each file is for). The owner's
33-file `originals_snd` set (different recordings) is kept as an optional
pack in `assets/sound-packs/originals`. A `sound` or `sounds` folder next
to the program replaces single sounds (`.wa2` or `.wav`), like ship packs
for pictures.

**Safety:** every file is checked and converted to 16-bit stereo
44 100 Hz before the audio library sees it (each output sample repeats the
nearest original one); a damaged or unsupported file is ignored and the
built-in sound used. With no sound device the game runs silently. Linux
builds need the ALSA headers (`libasound2-dev`, in the GitHub workflows).

**When each sound plays: follow zubspace** (github.com/pkieltyka/zubspace,
MIT; owner's decision: "go with the version that contained the sounds").
The owner remembers all the sounds playing, including while flying.
Cross-check with plushmonkey's C nullspace (MIT) and oss-client (GPL, facts
only); nullspace-rs and zero have no sound. Built so far:
- engine (**owner, from playing Continuum, overrides zubspace**): while
  thrusting in either direction `rev` loops (the engine sound); while the
  afterburner key (Shift) is held `thrust` loops instead, **even with too
  little energy for the afterburner to run** (owner, 2026-11-28: it used to
  restart rapidly as energy trickled back, which was jarring; the sound
  follows the keys, the physics is unchanged); both stop the moment the key
  is let go; nothing while the engines are shut down or the ship is dead;
- low energy: **no sound** (owner, 2026-11-28: the rapid `alarm` beep that
  zubspace plays below 25% energy is too annoying; removed). The `alarm`
  file stays built in (`?sound alarm`);
- wall bounce: `bounce` when still moving at 3 tiles/s or more after the
  bounce (480 in the original speed unit; both zubspace and nullspace);
- ship explodes: `explode1` (all three references);
- respawning after death: silent (owner).
Weapons, items and toggles: see "Phases 2-4 built". Still to come: prize
pickups (`prize`), flags (`flag`), powerball (`goal`, `ballbnc`, `catch`,
`throw`), chat sounds (`bong1-26`), victory music.
Positional volume for other ships' sounds: nullspace uses
`1 - distance / radius` (radius = half the screen's larger side in tiles).
- Chat test command `?sound` lists the sounds and `?sound NAME` plays one,
  so the owner can check them by ear.

## Graphics files

The original default graphics are **built into the client**
(`assets/graphics`, see its README for every file's layout and animation
timing). Load order for each picture: a tileset built into the `.lvl` map
(tiles only) > a `graphics` folder next to the program (any capitalisation,
`.bm2` or `.bmp`; this is how ship packs work) > built-in > simple stand-in
(only if a picture cannot be read). Pure black is see-through.

Drawing rules follow nullspace-rs: tiles 1-190 from the tileset except
flags (170), goals (172) and doors (162-169, shown closed for now);
outside the map shows border tile 20; fly-over tiles (173-175) are drawn on
top of ships; asteroids, stations, wormholes and goals use their own
animated pictures (`over1-5.bm2`, `goal.bm2`).

## Owner's archive (2026-11-28; not stored in the repo)

Claude's workspace is temporary, so a later session must ask the owner to
re-upload what it needs. Index of what the owner has (zip names as sent):

- `Graphics.zip` (400 MB): default `graphics` (core set now in
  `assets/graphics`; also bullets, bombs, mines, explosions, prizes,
  fonts `tallfont/largefont/hugefont/specfont`, energy bar, radar edges,
  turrets, repel, rocket, warp, backgrounds `bg01-14`, stars `star01-07`,
  `*roll.bm2` ship spin animations, `junk*.bm2` ship debris) plus ~58
  alternative packs (ship sets, bullet/bomb/repel/explosion/font packs).
- `other_graphics_related_things.zip` (142 MB): sounds (`originals_snd`,
  `subsounds`), `oldmaps`, `original` assets, VIE artwork (`vie1`,
  `vie2`, `vieicons`), many ship sets, Photoshop ship-maker kits, intro
  (`ss-intro`, `Opening`), Trench Wars sets, `twister_sourcecode`.
- `Continuum.zip` (181 MB): the owner's Continuum folder: 24 zone folders
  with each zone's `.lvl` maps and `.lvz` packs (good test material for
  Milestone 8), 18 zone `.conf` settings (all now in `testdata/modern`),
  `zone.dat` zone list, mervbot. Contains personal profile, key and bot
  files: never commit those.
- `Images.zip` (6 MB): large ship artwork per ship, logos, backgrounds.

## The style of our own graphics (owner, 2026-12-30)

He saw Killer Wasp's upgrade station and freighter: "absolutely perfect ... exactly the style and theme that I will be looking to incorporate throughout
subspace eternal, on a broad scale". So new pictures are made like these, in every mode and menu, unless he asks for something else there. It is no order
to replace the original game's graphics by itself: ask him before an existing picture changes.

The models: `docs/mockups/killer-wasp-upgrade-station.gif`, `docs/mockups/killer-wasp-freighter.gif`; made by `scripts/make_wasp_art.py`, moved by
`crates/client/src/wasp/station.rs` and `art.rs`. What makes the style:

- **Lit metal, as if pre-rendered in the nineties.** Seen from straight above, with real relief: raised plates with bevelled edges, sunk floors, seams,
  rivets, ribs, pipes. Light from the top left, bright edges there, short shadows to the lower right, darker corners, a little dirt and grain.
- **Built from working parts.** Cradles, domes, collars, hatches, warning stripes, containers: one sees what it is for and how it moves.
- **Quiet colours for the body, neon for what is alive.** Cool grey steel (about 128,136,152), dark plates (74,80,94), nearly black floors (34,38,48);
  muted rust, ochre, teal and green for cargo. What glows is a separate picture, white, which the game tints: team colour, grey when nobody owns it, red
  for danger.
- **Light tells what happens.** At rest it breathes or runs slowly round a rim; in use it streams, pulses, counts down as a ring; at the end a flash, a
  ring that spreads and sparks. Movements begin and end gently.
- **Small and sharp.** Made 6 times as large, shrunk to the game's own pixels, never blurred.
- **Our own designs**, never copies of another game's pictures.

## Look and menus (owner's mockups, 2026-11-28)

Mockups in `docs/mockups/` (made by the owner in Photoshop):
`hangar-with-menu-bar.png` (no bezel) and `in-game-with-bezel.png`.

- **Hangar ("Hangar 18")**: the home screen is itself a flyable map
  (players' ships visible with names, e.g. "An Alien Entity(3)"). A menu bar
  along the bottom: `-= SHIPS =-`, `-= ARENAS =-`, `-= ZONES =-`,
  `-= CREATE ZONE =-`, `-= LOCAL VS. =-`. Ship list pop-up above SHIPS:
  `1 = Warbird` ... `8 = Shark`, `S = Spectator`.
- **Create Zone** opens a *Zone Setup Wizard* in classic Windows-98 dialog
  style (Back / Next / Cancel), with buttons per arena type (Pub, Dueling,
  Basing). Each opens a settings dialog with tabs, e.g. *Pub Arena
  Settings*: "Length of Round" slider (1:30 to 3:30), "Display winning
  frequency stats at end of round" checkbox, "If teams are uneven by [N]
  or more players then auto-even the teams". This is the model for all
  wizards (goal 3): every option as a slider, checkbox or drop-down.
- **In game**: the classic Continuum HUD (team chat line at top, player
  list with "Team Sort", energy bar and timer at top centre, radar bottom
  right, clock) plus the same bottom menu bar: `-= SHIPS =-`,
  `-= ARENAS =-`, `-= ZONES =-`, `-= TO HANGAR =-`, with key hints above
  (`ESC+#` for ships, `ESC+A` for arenas). Pop-ups open above their
  button: arena list (Arena-name / Count), zone list (PING / ZONE NAME /
  PLAYERS, official zones then a "USER ZONES" section).
- **Bezel mode** (option): the play area is framed by decorative art
  (planets, comet) on a wide screen; without bezel the play area fills the
  screen.
- **Built (2026-11-28, Milestone 2):** the in-game menu bar at 1:1 mockup
  pixel sizes along the bottom centre: rounded 3-pixel grey "tube" frames,
  dark green inside, "ESC+#"/"ESC+A" hints. Lists use the original
  `tallfont.bm2`; Zones uses the stone frame cut from the mockup
  (`assets/ui/zones-frame.png`). Its sample zone lines were taken out of
  the picture itself (2026-11-29, owner: the flat lines drawn over them
  didn't match): text pixels were filled from the clean lines above and
  below, keeping the art's shaded green lines everywhere, and the art's
  "specks" (single teal-grey pixels on the green lines, about 1 in 280) are
  kept, with new ones scattered at the same density and colours where the
  text was (owner noticed they were missing, v0.0.13).
- **Menu bar changes (owner, 2026-11-28, v0.0.11):** no "ESC+key" hints
  (the bar is centred without them); Esc opens Ships as before, whose list
  ends with "S = Spectator" and "Q = Quit Game" (Q quits). While the bar
  is open, Left/Right (gamepad d-pad left/right) move to the next / previous
  menu, wrapping, and open it (Options only lights up; Enter opens the
  Settings window); PgUp/PgDn (d-pad up/down) choose a line, shown with a
  faint green bar and yellow text, Enter (gamepad south) takes it, gamepad
  east closes. While the bar is open the ship doesn't turn and the gamepad
  drives the menu only. Buttons are darker and see-through (fill
  (5, 14, 5) at 55%, frame dimmed to 70% at 60%), the green text as
  bright as before; the open menu's button is lit faintly in neon green
  ((59, 136, 51) at 45%, the owner's example colour); open pop-ups are 90%
  solid so chat doesn't show through. Labels are centred (they were
  measured at a different size than drawn). Settings shows just "Settings
  saved." after Ctrl+S.
- **Fullscreen and screen recording (owner, 2026-11-29, v0.0.16):** on
  Windows, Fullscreen is a borderless window one pixel taller than the
  monitor (`client::fullscreen`, Win32 calls). A borderless window exactly
  the monitor's size gets promoted by the NVIDIA OpenGL driver to exclusive
  fullscreen, and NVIDIA's recorder then captured a black screen; the extra
  (unseen) pixel keeps it an ordinary window. Mac/Linux use the windowing
  library's fullscreen. Owner confirmed recording works (v0.0.16).
- **Big radar (owner, 2026-11-29, v0.0.14):** Settings > Video > Big
  radar fade (0-90%, default 0 = solid) makes the Alt map see-through. The
  big radar shows each of the 20 x 20 map squares' name ("N10") in its
  middle in the thin *Julius Sans One* font, barely visible (green at
  18%), the ship's own square faintly lit neon green (45%) (owner, v0.0.16;
  the crosses where squares met were removed in v0.0.15: too busy). Names are left
  out when a square is under 30 pixels (small windows / large HUD size).
  Arrowing onto Options on the menu bar now opens the Settings window, as
  the other menus open.
- **Map brightness (owner, 2026-11-28):** Settings > Video > Map
  brightness (40-100%, default 80%) dims tiles and map objects slightly so
  the light effects stand out; 100% is the original. The light on the walls
  is added on top at full strength.
- **Keyboard (owner's spec, 2026-11-28):** Esc switches the bar into
  "selectable" mode and expands Ships; all flying and in-game action carry
  on. While selectable: 1-8 change ship; A expands Arenas; Z Zones; H To
  Hangar, which asks "Return to hangar?" with Yes/No and the roster's red
  tick (`spectate.bm2` frame 0) moved by PgUp/PgDn, Enter confirms
  (default No). Esc returns to Ships, or closes when Ships is open. Buttons
  and list lines also work by mouse. Outside selectable mode the keyboard
  types into chat. Arenas/Zones/Hangar show placeholders until their
  milestones.
- **Chat:** Continuum style, following nullspace-rs: input line just above
  the menu bar with blinking cursor; messages above ("Name> text", names
  right-aligned in 10 characters); 8 lines normally, up to 3/4 of the
  screen while the menus are open; word wrap; colours public blue, team
  yellow, frequency/private/zone green, channel red; prefixes `'` `//`
  `"` `;` `:name:` `/`, `?`/`*` commands. Local only until Milestone 3.
- **Radar (2026-11-28, from nullspace-rs/zero):** small radar bottom right
  above the menu bar, `((w/6)/4)*4` px square, a 1:1 window into a
  whole-map picture `w*8/MapZoomFactor` px across, centred on the ship and
  clamped at the edges; hold **Alt** for the entire map (`w/2-64` px).
  Above it, right-aligned: clock and map square ("3:36pm  G7", A-T across,
  1-20 down). Colours from the references (walls grey, doors light grey,
  safe zone green, enemy goal blue, own goal teal). Chat stops at the
  radar. **MapZoomFactor stays SVS's 10 in every zone**
  (owner, 2026-12-24), with the player's Radar zoom on top; a zone's own value is
  ignored on purpose.
- **Fonts**: menu labels in *Squarish Sans CT* (OFL Bank Gothic revival,
  owner approved after a side-by-side comparison); text in the CP437 8x16
  PC font. See `assets/fonts/README.md`.

## The Nightwasp (9th ship)

Owner decision (2026-11-28): bring back the Nightwasp, a ship removed from
early SubSpace, as ship 9 (Esc then 9). Its picture is the Spider slot of
the owner's 1997 SubSpace 1.25 `ships.bm2` (`assets/graphics/nightwasp.png`;
a `graphics/nightwasp.png` overrides it). No original Nightwasp settings
survive, so it uses the Spider's SVS values until the owner sets its own
(`[Nightwasp]` section; settings files of the classic 8 ships are
unaffected). Omega Fire's `shipinfo.dat` once renamed its Weasel
"Night Wasp - Solo rec ship" (a zone's naming, not original data).

## Stats: no central billing server

Replaces the SSC billing server. Stats (credits, kills, deaths, usage time,
MVP honors, per-zone everything) are kept by **both** the zone server and the
player's own machine, reconciled by handshake.

Design: **signatures, not just encryption** (a key shipped inside the client
can always be extracted, so encryption alone cannot stop tampering).

- Every player and every zone has an Ed25519 keypair. The player key is the
  player's identity (replaces billing username/password; names are bound to
  keys per zone, trust-on-first-use).
- At round end / periodically, the zone signs a stat *receipt*. Both sides
  store it. The local file may additionally be encrypted for privacy.
- On login, zone and player compare ledgers. A player cannot forge zone
  signatures; a zone cannot silently erase history the player can prove.
- Known limitation: anyone can run a zone that signs fake stats, so stats are
  as trustworthy as the issuing zone. Client shows per-zone stats and supports
  a "trusted zones" list.

## Technology

All Rust, one Cargo workspace.

| Crate | Purpose |
| --- | --- |
| `sim` | Deterministic physics/gameplay simulation. **No dependencies**, no rendering. Movement, rotation, tile collisions, bullets, bombs, mines, repels, bricks, prizes. Heavily unit-tested. |
| `net` | Protocol, packets, reliability, encryption. |
| `server` | Zones, arenas, game modes, bots, stats ledger. Embeddable + standalone binary. |
| `client` | Game client built on **macroquad** (decided 2026-11-28: small, quick to build, one self-contained program on Windows/macOS/Linux, no install step; Bevy was the heavier alternative). Editors, wizards, lobby browser and ship-pack manager will use egui inside it. |
| `directory` | Small optional lobby directory / relay service. |

Why Rust (not Godot): Claude works in text/code and cannot operate the Godot
editor; a dependency-free deterministic `sim` crate can be tested headlessly;
the server cross-compiles to a single small Linux binary for VPS hosting.

## Releases

Version numbers now go up with each test build (owner, 2026-11-28):
v0.0.2 is the first after the v0.0.1 test series, then v0.0.3 and so on.
The owner may revisit the numbering scheme later. Before each release,
set `version` in the workspace `Cargo.toml` to the number the owner will
publish.

**Delivering builds to the owner (2026-11-28, session 4):** the owner's
Windows PC is linked through the desktop app, with a command line there.
CI artifacts can't be fetched from it (GitHub's artifact storage is
blocked and needs a sign-in), but **release downloads work**: the owner
publishes a release, then Claude downloads
`subspace-eternal-vX-windows-x86_64.zip` (named `subspace-reborn-...` before 2026-12-09) from the release into the owner's
`Documents\subspace-eternal` folder and unzips it there.

**Test builds without a release (2026-11-28):** every push to `main`
builds the Windows and Linux zips in CI (`ci.yml`, kept 30 days);
the owner can download them from the run's page (Actions -> latest CI run ->
Artifacts). The owner asked for Claude to send zips directly, but Claude's
workspace cannot reach GitHub's file storage (artifact and release
downloads are blocked by its network policy) nor the Rust Windows toolchain
download, so it cannot fetch or build Windows/macOS zips itself. If the
chat is linked to the owner's computer through the desktop app (with a
command line there), Claude could download the zips onto it instead.

GitHub Actions also builds the Windows download when a release is
published on GitHub (the owner creates it on the website; Claude's
workspace may not push tags) and attaches it to that release. **Windows
only for now (owner, 2026-12-01):** Mac and Linux release downloads and
the macOS checks are paused until the owner asks; to bring them back, add
their lines to the lists in `release.yml` and `ci.yml`. **Since 2026-12-25 (owner)** each test build
has a Mac download again (`ci.yml`, job `mac`): one file for Apple's own processors and Intel, not
signed by Apple, so a player has to allow it once (`docs/MAC-START.txt`). Releases: still Windows only.
**Since 2026-12-29 (owner):** only the Windows download and the directory for Linux servers, until he asks for more
(a commit with "[all]" in its message builds the Mac, Linux and no-graphics-card ones, too).

## Flag game (built 2026-11-29, v0.0.17)

Carried flags, SVS style, following the `[Flag]` settings of the arena
(`sim::settings::ArenaFlags`). Rules and meanings come from ASSS
`doc/flagstuff.txt` and `flagcore.c`, Gigamon's `FlagGamePoints.cs`, and the
C nullspace client (`Game.cpp`, `ShipController.cpp`); read for facts only.
Until the server milestone, the local `World` plays the server's part
(`sim::flaggame`).

- **SVS values:** 16 flags (`MaxFlags`), carried (`CarryFlags` 1 = no
  limit), win when one team holds all (`FlagMode` 0), no drop timer
  (`FlagDropDelay` 0), `FlagReward` 1000, `FriendlyTransfer` on.
- **New players wait** `EnterGameFlaggingDelay` (SVS: 12000 = 2 minutes)
  before they see or touch flags. Test command: `?flags now` skips the wait;
  `?flags` shows the state.
- **Flags appear** 5 s after a game starts (`NEXT_GAME_TICKS`), on random
  empty tiles inside the area where greens grow (30 tries, then a fallback).
- **Picking up:** fly over a flag (box test, ship radius + 1 px). The
  flag-carrier changes follow the settings: `FlaggerThrustAdjustment`,
  `FlaggerSpeedAdjustment`, `FlaggerGunUpgrade`/`FlaggerBombUpgrade` (+1
  level, max 3), `FlaggerFireCostPercent`, `FlaggerDamagePercent`,
  `FlaggerBombFireDelay`.
- **Losing flags:** killed → the killer gets them (or they drop if the
  killer can't carry them); entering a safe zone, changing ship, or the drop
  timer → they drop around the ship inside `FlagTerritoryRadius`.
- **Winning:** mode 0 when one team carries every flag; mode 1 when one
  team owns every flag on the map for 2 s. Points =
  players in game² × `FlagReward` / 1000 (mode 1 scaled by team size /
  `MaxPerTeam`). Victory music plays if `Misc:VictoryMusic` is on. A new
  game starts after the win; `FlagResetDelay` resets an unwon game.
- **Look:** `flag.bm2`, blue row for others' or nobody's flags, yellow row
  for your team's; your team's flags on the radar; "FLAGS n" on the HUD.
- **Flaggers on the radar** (owner, 2026-12-24; nullspace and zero `Radar.cpp`):
  with `Flag:FlaggerOnRadar` on, an enemy with flags is red (`colors.bm2` row 31).
  Teammates keep their yellow. Whatever the setting, a ship with flags has a 3 x 3
  dot instead of 2 x 2, your own too. An enemy's decoy looks like his ship.
  Turret riders have no dot of their own; an unstealthed rider gives a stealthed
  carrier away.
- **Your team's decoys on the radar** (owner, 2026-12-24; nullspace
  `Radar::RenderDecoy`), your own too, are brown (row 36); an enemy's looks like
  his ship.
- **Your team's flags on the radar** (owner, 2026-12-24; nullspace `Game.cpp`)
  flash between red and orange (row 26, one round of the sheet in 1.28 s).
- **Target bounty on the radar** (owner, 2026-12-24; nullspace `Radar.cpp`): an
  enemy whose bounty is at least your `?target` (20 when the game starts) is a
  lighter blue (row 33). Red for flags goes first; teammates never change.

## Kill points (owner, 2026-12-24)

Killing somebody scores points in every zone, alone and in LAN games, as ASSS's
`points_kill.c` counts them (`sim::settings::KillPoints`):

- The points are the bounty of the ship killed, or `Kill:FixedKillReward` when
  that isn't -1. Teammates give nothing unless `Misc:TeamKillPoints` is on;
  your own death never does.
- With at least `Kill:FlagMinimumBounty` bounty, also `PointsPerKilledFlag` for
  each flag the dead player carried, `PointsPerCarriedFlag` for each the killer
  carries, and `PointsPerTeamFlag` for each his team has. They are counted
  before the flags change hands: ASSS's code asks for the points first, though
  its help text says otherwise. All three are 0 when missing.
- ASSS's sum leaves out `KillPointsPerFlag`, `KillPointsMinimumBounty`,
  `BountyRewardPercent`, `NoRewardKillDelay` and `Flag:FlaggerKillMultiplier`, so
  those still do nothing.
- **Bounty:** the killer's bounty grows by `Kill:BountyIncreaseForKill` (6 in SVS
  and Trench Wars) when the ship killed had any bounty. As both of
  plushmonkey's clients have it, a teammate counts too.
- **Wins and losses:** every kill is a win for the killer and a loss for the one
  killed, teammates too (ASSS `basicstats.c`). `?scorereset` clears them.
- **R and Ave** in the full score table (nullspace `StatBox.cpp`), from kill points
  only: R = (points + (wins - losses) x 10) x 10 / (wins + 100), at least 0; Ave =
  points / wins.
- In a LAN game the host counts points, wins and losses; each computer raises its
  own ship's bounty. Sniper 1996 keeps its own points and bounty rule (+5).

## Radar: blinking square around your dot (owner, 2026-12-01; v0.0.24)

On both the small radar and the big (Alt) radar, your own yellow dot sits
in an 8 x 8 pixel square outline in the game's neon green. It blinks in
steps: 100%, 50%, 25%, 0% opacity, each held a quarter of a second (one
second per loop), then repeats. (`radar.rs`, `BLINK_STEP_MS` to change the
speed.)

## The hangar v2 (owner, 2026-12-01; built in v0.0.23)

**Hangar 18, pixel art (owner, 2026-12-13; branch
`extended-graphics-new-attempt`).** The built-in hangar is now the
owner's pixel-art Hangar 18 (`Hangar-FullPack`, the `no_signs` version):
640x360 art, 3 picture pixels to an art pixel ("pixel perfect at 300%"),
animated (60 frames in a 5-second loop: lights, the terminal, the barrier's
flowing energy; each frame for its own time). It is drawn in **whole screen
pixels per art pixel** (2 at 1280x720, 3 at 1920x1080, 4 at 2560x1440; at
1366x768 or 1600x900 it stays at 2 with space around it). The walls were
traced from the picture (inside the amber trim, under the blue barrier,
the side door alcoves open, the bottom door housing shut) and the lockers,
the data terminal console and the two crates are solid (`block` lines).
The picture's bottom always sits on the window's bottom edge, and the
ships are always drawn at their in-game size (as in a zone) whatever the
hangar's scale (owner, 2026-12-15).
Ships park in two lanes beside the landing square, the Nightwasp on it;
the station labels sit where the art pack mounts its signs. The nebula on
the right is now the Pixel Space **dark_nebula** (32 frames), same place
and speed (in the private art repository, `hangar/nebula/`).

Replaces the still picture below (plan:
`docs/superpowers/plans/2026-12-01-hangar-v2.md`).

- **Picture:** the owner's top-down "Hangar 18" (`reference\Images\Hangar
  18.png`), drawn over the game's parallax starfield, black under that.
  1 picture pixel = 1 game pixel. The stars float slowly on their own (a
  slight drift, not following the ship; owner, v0.0.24).
- **All nine ships parked around the deck** (left and right lanes facing
  in, Nightwasp at the bottom). Pick one by clicking it, or Esc → Ships →
  number key, as in a zone. No travelling: the picked ship lights up in
  the fading neon-green outline and **flies around the hangar** with the
  game's physics (no weapons or items); the ship flown before goes back to
  its spot.
- **Walls:** the deck outline in `layout.txt` becomes a tile map; the
  walls and the **blue barrier** stop the ship. A hard hit plays Continuum's wall
  bounce sound, by the zone's rule (owner, v0.0.26).
- **Flying and the menu bar** (owner, v0.0.24): with the bar closed the
  ship has full in-zone controls (arrows turn and thrust, the zone's own
  engine sounds). Esc or a click on the bar opens it: the engines cut and
  the ship drifts to a stop, still highlighted; the same while Settings
  is open. Closing the bar (Esc) hands the ship back.
- **Menu bar works as in a zone:** Ships, Zones, Local VS., Options; Esc
  opens Ships, Left/Right move along, 1-9 pick, Q asks "Quit game?".
  Reaching Options shows Settings, but only Up goes into it; Left/Right
  carry on along the bar, and Local VS. is just a stop along the way:
  Left/Right carry on past its note (owner, v0.0.25), and its button
  stays lit while the note shows (v0.0.26). No arrow-key cycling
  of stations (owner). The hangar bar is solid; a lit button fills with
  the zone's neon green, and a neon-teal glow surrounds a lit or hovered
  button (owner, v0.0.26).
- **Space around the hangar** (owner, v0.0.25): a backdrop (his
  blue/purple picture) under the stars, solid but darkened to 50%
  brightness (owner: not see-through), a turning
  Neptune in the upper left and the filament nebula on the right, middle,
  both faint (45% opacity), over the stars and behind the hangar;
  Neptune turns at 7.5 frames a second, the nebula at 6.4 (owner, v0.0.26). Set in `layout.txt` (`backdrop`, `anim` lines). The
  animations come from a bought asset pack whose licence forbids public
  repositories, so they (and the backdrop, until its source is known) live
  in the owner's private repository `subspace-eternal-artwork-assets`; the
  release builder fetches it with the `ART_TOKEN` secret (read-only key)
  and bakes the pictures into the game (`crates/client/build.rs`). Rule
  for all bought art with such licences: private repository, baked in.
- **Ship look:** a shadow under each ship; the picked ship's neon-green
  outline fades to 25% and stays (owner, v0.0.24).
- **Zones → test zone cuts straight to the loading screen** (passing stars).
- **Stations, one per corner** (owner): **Engineering** (top left; holds
  the old Workshop and Map Making tools too: ship settings editor, bot
  editor, map/tileset editors, pictures and objects, sectors, ship-set and
  sound-pack builders), **Data Terminal** (top right; was "Archives & Records", renamed by the owner for v0.0.26), **Storage
  Depot** (bottom left), **Deployment** (bottom right). Labels always
  shown; the one under the mouse glows neon green (only when the mouse is
  on the label, within a few pixels); a click opens its menu.

## The hangar (owner's vision, 2026-11-29; built in v0.0.18; replaced by v2)

- **A still picture**, seen from the back of the hangar looking out through
  big open doors onto a runway (owner picked sketch "A"). DOS-era pixel
  art, a re-imagining of the *Raptor* hangar with a Star Wars-game hangar
  feel, in SubSpace styling. Pixel-art crew and robots, ladders, lightly
  animated work on the parked ships.
- **Every ship has its own spot** on the runway. Coming back from play,
  the ship you were flying lands in its empty spot.
- **Ships are never changed**: seen from above they are exactly their
  original pictures (2x, nose toward the mouth, a floor shadow). (The
  original roll files, `wbroll.bm2` ... in Continuum's graphics, show ships
  banking in flight and did not look parked; not used.)
- **Arrowing onto Options** (owner, 2026-11-29): Settings opens, but
  Left/Right keep moving along the bar until the window is used (Up/Down,
  Enter, a click).
- **Video > Fullscreen windowed** (owner, 2026-11-29): a normal window, as
  big as the screen above the taskbar, that can still be moved (Windows;
  Fullscreen wins while on). Saved as `FullscreenWindowed`.
- **Join screen trail:** the game's own exhaust (two puffs side by side,
  one every 8 updates, pushed back and slowing) behind the ship.
- **Built (v0.0.18):** design `docs/superpowers/specs/2026-11-29-hangar-design.md`,
  plan `docs/superpowers/plans/2026-11-29-hangar.md`. Art made by
  `tools/hangar-art/make_hangar.py` (a lit height map, ordered-dithered to
  a DOS-style palette) into `assets/hangar/`; a
  `hangar` folder next to the program overrides any picture or
  `layout.txt`. The program opens in the hangar; Zones → "Local test zone
  (SVS)" → the ship rolls out → join screen (Continuum style: ship with
  engine trail among streaking stars, "Connecting to server",
  "Downloading level: N%", "Entering arena") → the game; Esc → To Hangar
  brings the ship home.
- **Faint menu bar** in the hangar: Zones, Local VS. (LAN game), Options.
- **Stations in the picture** (Raptor-style): hovering with the mouse, or
  cycling with the arrow keys together with the menu bar, shows each
  station's name:
  - **Workshop**: ship settings editor; bot editor (sets of bots and
    behaviours, built-in or imported, saved as bot files).
  - **Map Making**: map and tileset editor, easy placement of pictures and
    `.lvz`-style objects, a new map file format with sectors of various
    types, readable by this game.
  - **Engineering**: ship-set importer/builder, sound-pack importer/builder.
  - **Archive & Records**: pilot records from every zone visited, stats,
    a screenshot viewer; later maybe ffmpeg "save recent gameplay" (last
    15 s, 30 s, ...).
  - **Storage Depot**: link maps, bots and ship settings per arena into a
    zone "package" stored as a **crate** file, for deploying in the server
    program to a zone listed by a directory server.
  - **Deployment**: either a live deployment (spin up a server locally from
    a chosen crate and fly straight into that zone, using the current game
    session) or export a crate as a **beacon** file for a standalone server
    pointing at a standalone directory server.

## F1 help (owner, 2026-11-29)

As in Continuum, F1 cycles through help pages in the box at the top left,
then hides them. Only while in a zone. **Changed 2026-11-29 (owner): the
pages are Continuum's own default help** (8 pages: keyboard x2, Chat,
Commands x4, Macros), transcribed from the owner's screenshots, with pink
headings, yellow keys/commands and white text.

## F2 stat box (owner, 2026-11-29)

Continuum's roster: F2 cycles Names, Points, Point Sort, Team Sort, Full,
Frequency, hidden. PgUp/PgDn move the red tick one player up/down the list
as shown (headings skipped); the tick stays on that player while others
come and go (fixed 2026-12-01). Player count at the top
left, view name at the right (green); your team yellow, others white,
team headings red. Names cut to 12 letters, 20 rows shown. In the local
test zone it lists only you. Hidden while an F1 page shows.

## Ship settings editor with a live arena (owner, 2026-12-08)

Shown in Engineering as **"Ship/arena settings editor"** (owner,
2026-12-09): a saved set holds arena settings as well as ships, and once
linked with a map and game mode in a `.arena` file, our future server
reads all of it.

Design: `docs/superpowers/specs/2026-12-08-ship-settings-live-arena-design.md`
(plan: `docs/superpowers/plans/2026-12-08-ship-settings-live-arena.md`).

- Hangar → Engineering → **Ship settings editor** lists the settings sets in
  `conf\<name>\<name>.conf` next to the game (one folder per set) and
  **New set...** (start from the built-in SVS or Trench Wars settings, or a
  copy of a set). Choosing one goes through the normal loading screen to a
  private preview arena (`assets/maps/editor-preview.lvl`): a 100 x 70
  tile box drawn with the owner's chosen "jav league" tileset (pipe corners
  121/122/140/141, edges 117/81), four pillars and a bar (owner, 2026-12-08:
  larger, to feel top speed). The `.lvl` is the owner's own file (edit it in
  a map editor); the spawn is over the bar's middle, tile (512, 515), and
  the targets stand on row 484. Tests check it stays closed with clear
  shots from the spawn to every target. Its menu bar has Ships,
  Arenas, Zones and To Hangar (no Options).
- The arena is the real game screen. The settings panel takes the F2
  roster's place: every section and key of the file, friendly names with
  the real key underneath, sliders, number boxes, units, search, Revert /
  Save / Save as / Exit, unsaved changes marked (saved value on hover).
  Edits apply at once. Saving changes only the edited values; comments,
  order and unknown keys stay.
- Clicking a ship section makes you that ship (spawn flash). Every ship
  section of the file stands as a target along the top wall facing you,
  named by its ship, 10 tiles apart, with an energy bar and floating
  damage numbers. Killed targets come back at their wall spot (all modes).
  Return fire and Bots (owner, 2026-12-08): one random target at a time
  fires back or flies out to dogfight while the others stand still; when it
  is killed it returns to its spot and a different random one goes next.
  Targets: **Still** (default) / Return fire / Bots.
- Friendly names, headings, units and ranges: `client/src/ship_editor/info_table.rs`
  (from the owner's screenshot and `docs/SETTINGS.md`; owner to review).
- **Roadmap order (owner):** this editor → arena builder
  (`arenas\<name>\<name>.arena`: map + game mode + settings) → zone crates
  holding several arenas → then how arenas are played (local zones with
  several arenas in the Zones list for single-player). The built-in test
  zones take no part: zones never read `conf\`.
- Developer option `SSR_SHIP_EDITOR=<set>` starts in the editor
  (screenshots).
- Renamed **Ship settings editor** (owner, 2026-12-09): only ships,
  weapons and abilities (bricks included) are listed and edited here.

- **Live edits (owner, 2026-12-08):** an edit changes only what it names.
  A starting value or limit (Initial*, *Max, *Status, energy, recharge,
  speed...) is applied to ships of that kind in play; prizes they hold stay.
  Editing a setting that only matters once a prize unlocks it gives that
  prize directly (no random rolls): MultiFire* -> MultiFire; ShrapnelMax/Rate
  -> shrapnel to its max; Cloak/Stealth/XRadar/AntiWarpEnergy -> that ability
  unless its Status is 0; MaxGuns/MaxBombs and item maxes -> filled to the
  max; Upgrade* -> one step above the start (repeat sends add nothing);
  [Bomb] ProximityDistance -> proximity for your ship. Bouncing bullets have
  no setting to hang this on. Dying or changing ship starts the ship as the
  file says. Esc + ship number (and the Ships menu) opens that ship's section.
- **Search (owner, 2026-12-08):** typing in search fills the right column
  with every matching value of every section (key, friendly name or section
  name), under headings like "Abilities - Brick", editable in place.
  Choosing a section in the list clears the search.
- **Missing settings (owner, 2026-12-08):** default to SubSpace/Continuum
  unless we customise that one thing on purpose. Client settings missing
  from a file are 0 (ASSS clientset.c); server-side ones take ASSS's
  defaults. Audited 2026-12-08 against every ASSS `cfghelp` default the
  game reads: fixed `Brick:BrickSpan` (10), `Brick:BrickTime` (6000),
  `Flag:FlagReward` (5000); `Periodic:RewardPoints` (100) and
  `Team:DesiredTeams` (2) were already right; a missing `Team:MaxPerTeam`
  means no limit (ASSS 1000).
- **Brick modes (owner, 2026-12-08):** `Brick:BrickMode` as ASSS
  (`bricks.c`, ported): BRICK_VIE (default when missing or unknown),
  BRICK_AHEAD, BRICK_LATERAL, BRICK_CAGE; `Brick:CountBricksAsWalls`
  (default 1). ASSS's `AntibrickwarpDistance` (default 0, off) is not
  ported yet. The VIE "no wall in reach" coin flip uses a tick-seeded
  VieRng (ASSS uses the server's prng).
- **Settings a file lacks (owner, 2026-12-08):** the editor lists every
  known setting the file doesn't contain, dimmed, with the value the game
  uses and the line "(not activated in this config yet)". Editing one
  writes it into the file. Known non-ship sections the file lacks are
  listed too (ship sections are the file's choice). Word settings
  (BrickMode) step through their choices with - / +.
- **Spawn prizes, for reference:** `InitialBounty` random prizes weighted by
  `[PrizeWeight]`, as in nullspace/zero; a roll landing on an item at its max
  is used up. With the owner's Trench Wars file every ship gets MultiFire on
  about 88% of spawns; nothing in the references guarantees it.

## Game mode editor (owner, 2026-12-09)

Design: `docs/superpowers/specs/2026-12-09-game-mode-editor-design.md`
(plans in `docs/superpowers/plans/2026-12-09-game-mode-editor*.md`).

- Engineering → **Game mode editor**, directly under the settings editor.
  **Strictly for designing game modes** (owner, 2026-12-09): Bot editor
  style; modes on the left (Free play, Standard VIE flag game, Warzone, VIE
  turf, Trench Wars turf, then the player's own, "+ New mode"); on the
  right the mode's name ("built in" / "yours"), [ Delete mode ] for own
  modes, its type and its description.
- New modes copy an existing one; own modes can be renamed (file renamed;
  every crate naming it is updated, owner), re-described and deleted (a
  warning lists crates that use it). Every file in `library/modes` is the
  player's own; deleting one that replaces a built-in brings that back (it
  can't be renamed: make a new mode instead). A name can't match another
  mode's file name or shown name.
- New mode kinds `carry`, `warzone`, `turf flags` add no rules at run time:
  the arena's settings play those games.
- Developer option `SSR_MODE_EDITOR=1` opens it in the hangar.

## Arena builder (owner, 2026-12-09; built on branch `arena-builder`)

Design: `docs/superpowers/specs/2026-12-09-arena-builder-design.md`
(plan: `docs/superpowers/plans/2026-12-09-arena-builder.md`).

- Engineering → **Arena builder** (its own line, above Game mode editor).
  The window grows with the screen (nearly all of it, owner 2026-12-09:
  the lists get long); settings files show as folders then files (every
  `.conf` of each `conf\` folder, owner), like map folders and maps; the
  mouse wheel scrolls the column under it.
  First window (`client/src/arena_builder/picker.rs`): Game modes |
  Settings files (Compatible / Incompatible with the reason and "[Create
  new compatible copy?]": type a name, Enter; only the failing values
  change, and it says which) | Map folders ("Built-in", then the
  subfolders of `maps\` next to the game) | Maps. "[ Edit the arena
  settings of this map with this mode and settings file? ]" lights up when
  all are chosen; Yes goes in through the loading screen. "[ Open/edit
  existing .arena pack ]" lists `arenas\`.
- In the map (`Game::arena`): the arena **as it would play live** (owner):
  every setting in force, the mode running with its pictures, no bots.
  A mode's warp spot inside a wall on this map is dropped with a warning.
  Changing `FlagMode`, `MaxFlags` or `CarryFlags` restarts the flag game,
  the mode and the scores.
- The panel is the **shared settings panel** (`client/src/settings_panel/`,
  owner chose one panel for both editors). The arena builder owns every
  section except ships, weapons and abilities, and lists only its own
  (owner, 2026-12-09: the other editor's lines would confuse); "Game mode - Flag" and
  "Game mode - Periodic" come first, held inside the mode's limits; the
  strip shows "Game mode: <name>". The mode and the settings file are
  chosen before going in (owner); edits are optional.
- Buttons: **Build arena pack** (asks the arena's name) / **Save pack**
  (an opened pack), **Save as new settings file** (a new name for the
  settings file kept inside the pack; since 2026-12-15 also saved beside
  the file it was forked from in `conf\` (forks of built-in settings get a
  folder of their own there), so the settings folder lists it; a file of
  that name there asks before overwriting; the original is never
  replaced, owner),
  Revert, Exit (unsaved changes: Save / Save as / Discard / Cancel). A pack
  can't be saved while its settings don't fit its mode.
- **Overwrite existing file?** (owner, 2026-12-16; changes the 2026-12-09
  "originals are never replaced" rule for this button only): to the right
  of Save as (on the row below when the panel is too narrow). It asks
  "Overwrite existing file? [ Yes ] [ No ]" (Y/N keys too), then writes the
  edits over the settings file the arena uses now (`from settings`: the
  forked-from file, or the new file after Save as). Not shown for the
  game's built-in settings. Refused while the settings don't fit the mode.
  Afterwards nothing is left unsaved (no `*`, Exit doesn't ask); with a
  pack open, its own copy changes only with Save pack, so that still shows
  as unsaved and the status says so.
  Leaving with unsaved edits (no pack open, settings file of his own):
  the question's Save is **"Save (Overwrite existing file)"**, which writes
  over that file and leaves; Save as / Discard / Cancel are unchanged
  (owner, 2026-12-16). Too long for two columns, so the four buttons then
  stand one to a row.
- **The flag wait counts at once** (owner, 2026-12-16): editing
  `EnterGameFlaggingDelay` (and Revert) sets your remaining wait to the new
  value, so 0 shows the flags straight away. Live zones keep Continuum's
  rule (the wait is set when you enter).
- **Packs** (`client/src/arena_builder/pack.rs`, `zip.rs`):
  `arenas\<name>\<name>.arena`, a standard zip holding `arena.txt`
  (`name`, `settings`, `map`, `mode`, `graphics`, `from settings/map/mode`),
  the settings file, the `.lvl`, the `.mode`, and `graphics/<pack>/` (the
  mode's pictures). Written to a temporary file first. Packs zipped by
  Windows (deflated) open too. A pack keeps its own copies: changing the
  originals never touches it.
- **Ship settings editor** (renamed): lists only ships, weapons and
  abilities (bricks included); the arena sections aren't shown (owner,
  2026-12-09). Search only finds what the editor edits.
- Maps: the game reads any tile records, as Continuum does; a map shows
  red only when the reader refuses it.
- Developer options: `SSR_ARENA_PICKER=1` opens the first window;
  `SSR_ARENA_BUILDER=<mode key>,<folder>/<settings>,<folder>/<map>` starts inside.
- Later (owner): bots in packs; zone crates of several arenas; playing
  arenas from the Zones list; checks that need map and mode together (a
  turf mode on a map with no flag tiles).

## Session log in every build (owner, 2026-12-08)

Every build, release or test, writes a verbose session log so problems can
be investigated afterwards. Don't remove it or put it behind an option; when
adding a system that could stall, fail or misbehave, log its important
events and errors there (`freeze_log::event`).

- Where: `logs/session-<date>_<time>.log` next to the game; the newest 20
  are kept, so restarting after a freeze never loses the run that froze.
- What: header (version, build, system, all settings, developer options);
  events (games started and left, chat, ? commands, kills, settings changes,
  errors); a heartbeat every 10 s (frame rate, slowest frame, memory, tick,
  players, weapons, doors, bricks, bot route search work); every stall of
  100 ms or more with the stage the game was in; a PANIC report with
  backtrace when anything fails.
- Each line is flushed at once, so a forced close loses nothing written.
- When the owner reports a problem, ask for the `logs` folder's newest file
  (or the one from the session it happened in).

## Developer read-out (owner, 2026-11-29)

The speed/tile/keys text at the top left is not shown to players; only with
the developer option `SSR_DEBUG_HUD=1`.

## Milestones

**Changed by the owner (2026-11-29): the next milestone is BOTS, before the
server.** Goal: the game is a full single-player test bench (ship settings,
maps, game modes) with built-in bots to play with and against. No legacy
bot injection (MERVBot DLLs, ZeroBot, scripts outside the game): all bot
logic lives inside the game, chosen and configured from menus.

What the owner asked for (his words, summarised):

- Synthesise **all available bot code and logic** (zero/ZeroBot per-zone
  behaviours: trenchwars basing/turret/team/solo, devastation, hyperspace,
  svs, extremegames, nexus, hockey; MERVBot and its plugins: basewars, flag,
  rampage; ASSS `funky/autoturret.c`; nullspace), re-frame and re-write it
  as part of this game. Licences as always: MIT code may be adapted;
  GPL/no-licence code is read for facts and rewritten in our own words.
- Bots are **deployed by the user** from options menus with behaviour
  choices: which frequency, how many, which role, which ship.
- **Map awareness:** maps with marked sectors/regions for bots to seek (base,
  centre safe zone, flag rooms, entrances).
- **Situational behaviour:** different behaviour around the central safe
  zone; behaviour triggered on warping into a base.
- **Turf flag rounds inside a base** (Trench Wars / zero bots), with bots
  playing every role.
- **Warzone flagging (new, never built in any legacy server):** bots that
  fight the player to capture and carry flags to a base and try to get all
  of them; flag timers while carrying, and so on. zero's behaviours are
  inspiration only; this mode is designed fresh.
- **Game modes** that need opponents become testable by one player.

**Order decided by the owner (2026-11-29):** next comes **Flags**
(carried flags, SVS style), then the **Hangar** ("Hangar 18": the home
screen, its menu bar and a map we draw together from scratch as DOS-era
pixel art, inspired by the hangar room of *Raptor: Call of the Shadows* but
in grey tones; our own art, not copied). **Milestone 3 (server) waits until
the owner says so** (2026-12-23: LAN play is next). On the hangar bar, **Local VS.** means a LAN game (its
button can exist before networking; it works once networking does).

### Bots, stage 1 (built 2026-12-01, v0.0.22)

Designed with the owner on 2026-11-29: spec
`docs/superpowers/specs/2026-11-29-bots-stage1-design.md`, plan
`docs/superpowers/plans/2026-11-29-bots-stage1.md`.

- **Stage 1 = open-space dogfighting.** Next stage: base, safe-zone and
  flag behaviours (Trench Wars turf, the owner's warzone flagging), built
  together with the first map-editor tools (sectors painted on a map).
- **Crate `bots`** (depends only on `sim`, deterministic):
  small behaviour trees (zero-style, MIT ideas), A* paths with ship
  clearance, flood-filled reachable areas, lead aiming, perception.
  Since the zero port (2026-12-02, see "Zero bot port" below) the bots
  may use floating point, as zero does: it only decides which keys a bot
  presses. Physics stays in `sim`, integer and untouched.
- **Bots press the same keys as a player** (`sim::Input`); physics is
  untouched. The only world changes outside `Input` are arena management:
  `add_player`, `change_ship`, `remove_player` (new: a "left" slot keeps its
  id; the lowest left slot is reused).
- **Behaviours:** Pub fighter (zero's SVS Warbird), Duelist (zero's Trench
  Wars solo), Turret (MERVBot/ASSS turret facts). Every behaviour works in
  every ship.
- **Skill** (starting values, to be tuned by the owner's playtests):

  | | Easy | Normal | Hard |
  |---|---|---|---|
  | Reaction delay | 60 ticks | 30 | 10 |
  | Aim error (rotation units, re-rolled every 0.5 s) | +/-3000 | +/-1000 | 0-1000 |
  | Dodge chance | 30% | 60% | 90% |
  | Repel/burst/portal/warp | no | yes | yes |

- **Perception (bots and the radar alike, as zero/Continuum):** cloak
  hides a ship from eyes (screen, 1024x768 view), stealth hides it from
  radar (1600 px); X-radar shows both. Your own team always shows. Same
  frequency = friend.
- **Bot sets** (Workshop > Bot editor): named lists (name, ship, freq or
  auto, skill, behaviour), plain text files in `bots/` next to the program;
  built-in: SVS pub (8), 1v1 duelist, Target practice. Not tied to zones.
- **Zone Admin** (Settings, last section, admins only, in a zone): arena,
  bot set Load / Add to current / Save as set, bot list (change ship,
  freq, skill, behaviour; Del recalls), dispersal (Teams: even out / one
  freq / own freq / as set, for `auto` bots only, fixed freqs always kept;
  Keep arena at N pilots; Bring in all at once or one every N s; Enter at
  normal spawn), Deploy all / Recall all / Add bot / Remove. Ctrl+S saves
  the lineup to `zones/local-svs.txt` (loaded next launch).
- **`?bot` commands** (admins): list, sets, load, addset, add, remove,
  recall all, deploy all, ship/freq/skill/do <name or all>, keep, teams,
  save. `?bot` alone lists them.
- **Permissions:** the zone's launcher is always admin; the zone file can
  name more admins and open single commands to named players or everyone
  (`Command=list:everyone`). No UI for that until the server milestone.
- Other players' ships are now drawn (name tags: your team yellow, enemies
  blue) and shown on the radar.
- Budget: 32 bots ~1 ms per tick (release), limit 2 ms. At most 2 path
  searches per tick for all bots.
- Developer options: `SSR_BOTS=<set name>` (start with that set deployed),
  `SSR_BOT_EDITOR=1` (open the Workshop's bot editor),
  `SSR_SETTINGS=Zone Admin`.

1. Workspace skeleton, this doc, `sim` crate (ship movement, rotation, wall
   bounce at 100 Hz) with tests, release workflow.
2. Minimal client: load a `.lvl` map, fly one ship locally, original graphics.
3. Server + netcode; "Host Lobby" listen server; join by IP/code.
4. Weapons and full gameplay parity.
5. Stats ledger (signed receipts, reconciliation).
6. Live ship-settings editor, zone wizard, game-mode wizards, ship packs.
7. Built-in game modes, bot scripting, standalone server + admin UI, directory service.
8. Legacy `.cfg` / `.lvl` import polish.

## Reference material

Links supplied by the owner (2026-11-28):

- ASSS: https://bitbucket.org/jowie/asss/src/master/
- nullspace-rs (Rust client, integer physics): https://github.com/plushmonkey/nullspace-rs
- zero (C++ client/bot): https://github.com/plushmonkey/zero
- nullspace (C/C++ client by the same author, MIT, has the sound system):
  https://github.com/plushmonkey/nullspace (found 2026-11-28)
- Recent remakes, for cross-checks only: zubspace (Rust/macroquad, MIT)
  https://github.com/pkieltyka/zubspace and oss-client (Rust, GPL: facts
  only, never copied) https://github.com/DangerMouseUK/oss-client
- subspace-continuum: https://bitbucket.org/roxxkatt/subspace-continuum/src/master/

Bitbucket refuses automated access from Claude's workspace, so the two
Bitbucket repos could not be read. ASSS settings were read instead from the
GitHub ASSS port https://github.com/gigamon-dev/subspaceserver (C#, includes
the ASSS `conf/svs` files).

**Physics reference decision:** Continuum is client-authoritative (the server
does not simulate ships), so the closest available reference for ship
physics is `nullspace-rs`, which uses the original integer units. `sim`
follows it exactly: tick order (move, then rotate, thrust, cap speed),
integer velocity in pixels per 10 s, truncation rules, and wall bounce.
Where `zero` (older, floating point) disagrees, `nullspace-rs` wins.
Reference code is read for formulas only; nothing is copied.

Also reviewed (2026-11-28, session 2):

- **subspace-continuum** (owner attached zips of the Bitbucket repo): three
  unfinished C projects in ASSS style. Not stored in this repo.
  - *SSCC* (client): no ship movement (sends a fixed position). Its
    `physics.c` is an unused, incomplete weapon tracker (references an
    undefined `sintab`). Useful later: packet layouts (`packets.h`) for
    Milestone 3; weapon wall rule for Milestone 4 (per tick: move y then x;
    on a solid tile snap to the tile edge and reverse that axis, no bounce
    factor) — cross-check against nullspace-rs `weapon_simulation.rs`
    before trusting it; two sample maps (`distension.lvl`, `smallmap.lvl`)
    as test input for the Milestone 2 map loader. Its `graphics/` are test
    images, not the original art.
  - *SSCB* (biller): accounts, scores, squads, bans, chats. Ideas for the
    Milestone 5 stats ledger and name/identity handling.
  - *SSCD* (directory server): zone listing protocol, for Milestone 7.
- **dotproduct** (https://github.com/sharvil/dotproduct, TypeScript, 2017):
  a browser SubSpace-like game with its own server. Floating point, smooth
  (not 40-step) rotation, snaps the ship to the wall edge on a bounce, and
  thrusts before moving. It agrees on the big picture (x then y, both axes
  scaled on bounce, speed cap on total speed) but is not used as a physics
  reference. Possibly useful for UI/web ideas.

- **ASSS** (owner attached a zip of jowie/asss, 2026-11-28; GPL, so read
  for facts only, never copied). Confirms that the server does not simulate
  ship movement: it relays client positions, with speed sent as a whole
  number (`i16`, pixels per 10 s), consistent with `sim`. Setting units
  confirmed from `clientset.def` (400 rotation = 1 turn/s; `Radius` default
  14; `BounceFactor` 16 = no speed loss). Its `dist/conf/svs` gives all eight
  ships one identical movement template (a placeholder, not the real SVS).
- **Real SVS settings** (owner's `svs.cfg` and `svs.lvl`, 2026-11-28, kept in
  `testdata/svs/`): match the C# port's per-ship values (e.g. Warbird
  210/300 rotation, 16/19 thrust; Javelin speed 2200/3750; Shark max
  rotation 280, max thrust 19; `BounceFactor=22`), so the conflict is
  settled. `sim` defaults use this file and a test checks them against it.
- **Original 1990s CD-ROM `SERVER.CFG` files** (five, owner, 2026-11-28; in
  `testdata/original-cd/`): ship movement and `BounceFactor=22` identical to
  `svs.cfg` in all five, so standard ship handling never changed. They
  define only 7 ships (no `[Shark]`) and lack `Radius` and ~30 other keys
  added later (e.g. `SeeBombLevel`, `DisableFastShooting`, `[Spawn]`).
  Importer rule (Milestone 8): a missing key means 0, as in the original
  (so missing `Radius` = 14 px). Zones differ only in gameplay settings
  (flags, prizes, `[Cost]` buying, team size, `TimedGame`). Open question
  for the owner: how did 1990s zones handle the Shark?
- **Eight modern zone settings** (owner, 2026-11-28; in `testdata/modern/`):
  Deva, Powerball, Death Star Battle, ASWZ, T3G, 17th Parallel, modern SVS,
  Chaos SVS. Findings that shape later work:
  - *Ranges real zones use:* speed 800-6000, thrust 11-38, rotation
    110-436, `BounceFactor` 22-38, `Radius` 0, 7 or 14. `sim` passes a test
    that flies every ship of all 14 reference files (starting and fully
    upgraded values) on the SVS map: 214 flights, ~3000 wall bounces, never
    inside a wall, never over its speed limit, always deterministic.
  - *Initial above Maximum happens* (e.g. a Javelin with InitialSpeed 3700,
    MaximumSpeed 3550). The editor must allow it, not "fix" it; but the
    game caps each Initial value at its Maximum when the ship spawns
    (confirmed in both reference clients, built in Milestone 4 phase 1),
    and prizes only raise values up to Maximum.
  - *16-bit values:* settings are 16-bit numbers. Files contain negatives
    (Gravity -100, GravityTopSpeed -10000, TurretSpeedPenalty -500) and
    wrapped values (`BombThrust=64536`, i.e. -1000 as a signed 16-bit
    number). Owner confirms negatives are meaningful, e.g. a negative
    `BulletSpeed` fires bullets out of the back of the ship. The exact
    signed/unsigned list is now recorded under "Signed and unsigned
    settings" in the Milestone 4 plan.
  - *SVS changed over time:* the modern SVS file tunes ships differently
    from `svs.cfg` (e.g. Warbird rotation 290, speed 3000/3250). `sim`
    defaults stay on `svs.cfg`; a zone's own file always wins.
  - No setting names beyond those in `svs.cfg`; full list with ranges in
    `docs/SETTINGS.md` (regenerate with `scripts/settings_inventory.py`).
  Useful later: `core/balls.c` (server-side powerball movement, Milestone 4),
  `packets/` (Milestone 3), `funky/autoturret.c` (bots, Milestone 7).

**Every session:** clone nullspace-rs, zero and nullspace (C) from GitHub
(public) and use them for every system. The owner's zips (ASSS, subspace-continuum,
Stellar Frontier, graphics/sound archives, Continuum folder) are not kept
in Claude's workspace between chats; ask the owner to re-attach the ones a
task needs (e.g. ASSS for prize and damage rules in phases 2-5) rather than
working without them.

### Reference folder inventory (re-scanned 2026-11-29, additions 2026-12-01)

Everything below is in the owner's `Documents\subspace-eternal\reference\`.
In a session linked to that PC, read it from there (unzip into a scratch
folder); no need to ask the owner to upload. Licence rule as always: GPL
code is read for facts only.

| Zip | What it is | Licence | Use |
|---|---|---|---|
| `grelminar-ASSS.zip`, `jowie-asss.zip` | ASSS server (C) | GPL | Server rules, packets, timings (M3-M7) |
| `SubspaceServer-Gigamon.zip` | ASSS port in C#, with docs | GPL | Same; its `doc/` is readable |
| `nullspace-master.zip`, `zero-master.zip` | plushmonkey clients (same as the GitHub clones) | MIT | Client side of networking, physics |
| `sharvil-subspace-tools.zip` (**new**) | dirserver (directory server), isometry (biller: bans, chats, squads, scores, messages), proxy, oracle, sscattack, *starlight* (a full chat client: protocol, arena list, player list) | GPL v3 | Facts: directory protocol (M7), biller features (M5), client protocol handling (M3) |
| `Continuum.zip` | Owner's Continuum folder: 20+ zone settings (`.conf`), **322 real `.lvl` maps** (many zones), `zone.dat`, keyboard/macro files, a real `subgame.log`, **MERVBot build 46 with full C++ source** | MERVBot: "open-sourced", no licence text, so facts only | Maps = test input for the loader; MERVBot = how a bot speaks the protocol (M3, M7) |
| `other_graphics_related_things.zip` | Skins, opening sounds, ship-maker, zone installer, and **`Server/Official/13413`: the official SubGame 1.34.13 server (2003) with `server.ini`, `template.sss`, `WhatsNew.txt` (440-line change log), and the original 1998 `SUBSPACE.EXE`** | Proprietary binaries; text files are facts | The real server's settings and behaviour (M3-M7) |
| `SSCB/SSCC/SSCD.zip` | subspace-continuum (see above) | — | M5, M3, M7 |
| `dotproduct-master.zip` | Browser SubSpace-like game | — | UI ideas |
| `Graphics.zip`, `Images.zip` | Ship packs, art, sounds | — | Ship-pack selector (M6) |

Added 2026-12-01 (scanned that day):

| File | What it is | Licence | Use |
|---|---|---|---|
| `mervbot-trench.zip` | MERVBot plugin running a **Trench Wars turf flag game** (C++, ~1,300 lines): round timers, flag-touch claims, stats, chevrons | none stated: facts only | Next bot stage (turf flagging). Facts: a touch by another team claims the flag after `FLAG_TOUCH_DELAY` = 3 s (cancelled if the holding team touches it back); the round ends when the holding team keeps the flag for `DEFAULT_FLAG_TIME` = 90 s; then 7 s end-of-round graphics, 10 s announcement, 30 s `ROUND_DELAY` with a 10 s countdown, players warped to safe 2 s before the start. Announcements at ≤30, ≤10 and ≤1 s left. |
| `Catid_bots_dir_server_etc.zip` | Catid's archive: MERVBot 37/38/39 (+ readmes, Commands/Operators/Spawns), plugin sources (blackjack, duel, dodge, league, teameven, tutorial, …), `dirserver02/04` and `mervserv` (directory/server sources with `protocol.txt`), `ssproxy`, SubBill biller (`subbill2/7/10`), ssbot, sschat | mostly none stated: facts only | Bot plugins' rules (duel, team-even), directory/biller protocol (M5, M7), the `tutorial` plugin as a minimal bot example |
| `jowie-asss-main.zip` | Newer copy of jowie's ASSS fork (with `dist/conf/svs`, docs, docker, lvltool) | GPL | As ASSS; the `svs` conf and `lvltool` for map facts |
| `crc8.cpp`, `ctmenc.cpp`, `keygen.c` (Sharvil 2004) | Continuum's packet CRC table, Continuum encryption, and its key generator | none stated: facts only | Only if Continuum clients must connect to our server (M3) |
| `Images/Hangar 18.png` (1920x1080, see-through background) + `Hangar 18.psd` | **The owner's new hangar art:** a top-down hangar deck, blue energy barrier along the top (open to space), doors on the right side and bottom | owner's own | The hangar screen (owner's request 2026-12-01) |
| `Images/Pixel Art Sci-Fi Hangar 18.png`, `Bay Doors.psd`, `Program Startup top/bottom panel.png` | Earlier hangar art, bay doors, a start-up screen in two panels | owner's own | Start-up screen ideas |
| `Images/hugefont.png`, `shrtfont.png` | Continuum fonts | Continuum's | Fonts |
| `Raptor_Hangar_Font_&_Character_Sheet/` | "Raptor Hangar" font (`.ttf` and mono) with sheets in gold, neon green, orange, red, silver | the project's own (owner, 2026-12-10: ship in-game) | `assets/fonts/raptor_hangar_gold_large_sheet.png` (the gold sheet, drawn at 2/3 size): Base Duel announcements |

Facts already taken from the official server's text files (for M3):

- The server **collects position packets for `FlushTime` = 10 ms** (advised
  10-20) and sends them out together; `KeepAliveDelay=500`.
- It **stops sending positions to idle spectators** after
  `BandwithIdleTime` = 900 s.
- **Per-team spawn points** `[Spawn] Team0..Team3-X/Y/Radius` (Continuum 0.38).
- `AntiWarpSettleDelay`: a short artificial antiwarp after a warp, portal
  or attach (centiseconds).
- **Weapon checks:** the server ignores a bullet or bomb whose level is above
  the ship's maximum plus the flag upgrade, and can kick for it.
- `ExtraPositionData` (energy and similar shown to spectators) costs about
  50% more bandwidth, so the server limits who receives it.
- ?lag shows ping and packet loss; the server also tracks clock sync between
  server and client.

Still wanted from the owner:

- Recordings or logs from a real Continuum client (to confirm rounding)
- Subspace Reticulum code (MERVBot source received 2026-11-29)
- More backups of `.cfg` ship settings (SVS received), `.lvl` maps, graphics
- Target platforms besides Windows

## Environment notes

- The first chat (2026-11-28) could not download crates (network setting was
  off). The user has since enabled "Use the internet while making files";
  new chats should be able to reach crates.io.

## Attach (built 2026-12-02, `sim::attach`)

Sources: plushmonkey's zero and C nullspace (`PlayerManager::AttachSelf`,
`ShipController`) agree on every rule below.

- F7 with a player selected: if attached, detach; if carrying turrets, drop
  them all; otherwise attach when: full energy, bounty ≥ own ship's
  `AttachBounty`, not yourself, same team, target in play in a ship with
  `TurretLimit` > 0 and fewer turrets than that, not antiwarped.
- Attaching leaves `energy × 0.333` and starts the antiwarp settle time.
- A turret takes its carrier's position and velocity, turns and fires, its
  own thrust does nothing.
- A carrier with any turrets loses `TurretThrustPenalty` thrust and
  `TurretSpeedPenalty` top speed **once** (not per turret; both clients).
- Death, leaving or changing ship detaches and drops turrets.
- Which ships take turrets is only `TurretLimit` (SVS 5 on every ship;
  Trench Wars: Terrier 7, others 0). A refused F7 is silent (owner).

## Doors (built 2026-12-02, `sim::doors`)

From zero (`Map::UpdateDoors`, `Map::SeedDoors`): every `[Door] DoorDelay`
ticks a new 8-bit seed; door type n (tile 162+n) is closed when bit n is
set. `DoorMode` -2: the door generator's next number; -1: seven numbers
weighted (bits 0 and 4 move together); 0-255: fixed. At most 100 changes
to catch up. A ship on a door that closes is warped to a start position.
The door generator is reseeded with the local seed source's green seed
(xorshift), standing in for the server's door seed. Doors work in SVS too
(owner, 2026-12-02: `DoorDelay=400`, `DoorMode=-1`). The radar keeps
showing doors (unchanged). Bots: areas are built with doors open, each
tile records which door types a ship there touches, and routes skip
closed ones (no rebuild when doors change; routes re-plan every 0.5 s).

## Turf flags and periodic rewards (built 2026-12-02, `sim::flaggame`)

- `FlagMode=2` (turf, ASSS `fg_turf`): one static flag per flag tile (170)
  of the map, placed once; never carried; a touch (ship box + 1 px, as the
  carried flags) by another team makes it that team's: `Event::FlagClaimed`.
  The Trench Wars map has three, at (510,269), (512,269), (514,269).
- `[Periodic]` (ASSS `scoring/periodic.c`, `points_periodic.c`): every
  `RewardDelay` ticks, if at least `RewardMinimumPlayers` are playing, each
  team gets `RewardPoints` per flag it owns (negative: that × players in
  the arena), given to each playing member outside safe zones (unless
  `IncludeSafeZones`). Trench Wars: 200 per flag every 150 s. SVS has
  `RewardDelay=0` (off).
- Claiming a turf flag plays the flag sound (`flag.wa2`) for the player
  who claimed it, or for whoever is spectating that player, as C nullspace's
  `Game::OnFlagClaim` does (owner, 2026-12-09: replicate it).
- The flag drop timer shows while you carry flags (owner, 2026-12-09, with
  a Continuum screenshot): the spinning `dropflag.bm2` flag at the top
  right, centred on y 117, and the seconds left ("226.8") in dark red to
  its left (nullspace `RenderTimedIndicator`). When it runs out your flags
  drop. `CarryFlags` counts as in Continuum: 0 none, 1 any number, N means
  N-1 (owner tested `CarryFlags=1` for unlimited).

## Add Zone and zones of several arenas (owner, 2026-12-09; `client/src/add_zone/`)

Spec: `docs/superpowers/specs/2026-12-09-add-zone-design.md`.
- "Add Zone": clickable text right of "- Local Zones" in the Zones menu
  (local zones only; online zones come later with a directory-server
  section and "Download zones"). Opens the Add Zone window (hangar or
  game): zone name (left); "Main arena" with SVS, Trench Wars, "Load
  .arena pack", then "Select subarenas" with the same, then the subarenas
  (middle); the packs of `arenas\`, folder by folder (right). Each filled
  line has "Replace arena" and "Remove arena". "Export zone .crate file"
  asks for a file name; the zone shows chosen in Local Zones at once.
- The `.crate` is self-contained (a zip: `zone.txt` + `arenas/NAME.arena`
  copies; built-ins by name, `builtin:svs`). Old text crates are unchanged.
  Never overwrites a crate; names unique in a zone.
- In such a zone the Arenas menu lists its arenas (main first, counts:
  your arena counts you + bots, the others 0); choosing one or `?go NAME`
  enters it from a fresh start (Continuum); `?arena` lists them. Built-in
  arenas bring their bots; packs play as in the arena builder. Saving bot
  lineups isn't available in these zones yet.
- Arena names follow Continuum (owner, 2026-12-09): all lowercase, no
  spaces. A pack "Flag Rush" is arena "flagrush"; the built-ins are "svs"
  and "trench". Older zone files show their names the new way.
- `?go` alone returns to the main arena (owner, 2026-12-09); outside a
  zone of arenas it lists the Local Zones.
- Packs are read when their folder is opened (not when the window
  opens), and again when picked. The Arenas list opens on the arena you're
  in. File names Windows keeps for devices (CON, NUL, COM1...) are refused
  (zone and mode names).
- **Remove Zone** (owner, 2026-12-09): red text right of "Add Zone"
  while a zone the player made is chosen. It asks "Are you sure you want
  to remove this zone from your list? (.crate file remains in
  directory)"; Yes (Enter) takes it off the list (`crates/removed.txt`),
  the file stays. The built-in zones (SVS, Trench Wars) can never be
  removed: they are examples of SubSpace/Continuum's core game modes.
- The Add Zone window's left column (owner, 2026-12-09): "Existing Zone
  Crate files" (the zone files in `crates\`) on top; clicking one loads
  its name and arenas to change them (exporting under its own name then
  replaces that file; other names are still never overwritten);
  "Redeploy" puts it back on Local Zones unchanged. Below: "Add Zone",
  then "Zone name" and the name being typed. Exporting or redeploying a
  removed zone puts it back on the list.
- Welcome message (owner, 2026-12-09): the built-in zones greet with
  "Welcome to Subspace: Eternal! Press Esc for the menus; type to chat."
  each time they're entered; zones the player made say nothing until
  they set a welcome message (a setting still to come).
- `SSR_ADD_ZONE=1` / `=demo` opens the window (screenshots).

## Mouse wheel in every menu (owner, 2026-12-09)

"Every menu we have in the entire game should have mouse wheel scroll
enabled to move up and down lists of anything." Done for: the menu bar's
Zones list (24 lines show, the rest scroll) and Ships list, the hangar
stations' lists (Engineering...), the Settings window's left list and
right pane, Zone Admin's bot list, the ship settings picker, the settings
panel, the Bot editor, the Game mode editor, the arena builder's columns,
and the banner, ship set, graphics and sound pack pickers. Lists that
choose a line move the chosen line (as the arrow keys); long lists scroll
3 lines a notch. New lists get it from the start (CLAUDE.md).

## Base Duel and the Game mode builder (owner, 2026-12-10; branch `game-mode-builder-base-duel`)

Design: `docs/superpowers/specs/2026-12-10-base-duel-design.md` (Stage 2
plan: `docs/superpowers/plans/2026-12-10-base-duel-stage2-builder-rules.md`).

- Engineering → **Game mode builder**, just under Arena builder (Game mode
  editor and the rest moved down a line; owner, 2026-12-10). Same loading
  screen as the arena builder; you arrive in empty space with your ship and
  a window of three columns (owner, after the first test build): game
  modes (Base Duel) | settings folders and their `.conf` files | map
  folders and their maps. [ Scan map ] (all three chosen) shows the bar
  "Scanning map region tiles for base duel warp-in/tag points"; then the map
  loads **with the chosen settings file** (its spawns: `bdeg.conf` starts
  you in the middle safe zone) and the window shrinks to a left panel:
  map, settings, bases found, warnings, [ Save mode as... ] (owner's
  wording; asks a name, default "Base Duel - <map>", writes
  `library/modes/<name>.mode`), [ Change ] (back to the columns), [ Exit ]
  (asks first if the scan isn't saved). The settings file isn't saved in
  the mode: the arena builder pairs them in a pack.
- **Scan rule** (owner): only regions ending `_0` (freq 0) or `_1` (freq
  1); the number before is the base number, the text before that a prefix
  (`EG7_1`, `2NR35_1`); everything else (`SKIP_...`, `STYLE_BDEG`) is
  ignored. Lone halves, two bases with one number, empty regions and names
  without a number are warnings and left out; a pad inside a wall is a
  warning only. A pad of several tiles: any tile is a tag, the warp-in is
  the tile nearest its middle.
- **Mode file**: `kind = base duel`, `map`, `map size`, `map check`
  (CRC-32), and `base N = PREFIX x0 y0 x1 y1` per base. It fits only its
  own map: the arena builder takes any settings file for it (no flag
  checks) but offers only that map, and a pack whose map doesn't match is
  refused.
- **Rules** (owner): `.startbd` (anyone; one team alone may start) → 10 s
  countdown → random base (never the last) → freq 0 to `_0`, freq 1 to
  `_1`, ships reset. A round is won by a **tag** (touching the other
  team's tile in that base, checked every tick) or a **wipe** (every
  player of a team dead or inside the team's `[Spawn]` area of the settings
  file (owner, 2026-12-10: safe tiles round some maps' pads fooled the
  safe-tile rule; the spawn bounds sit in the middle safe zone); with no
  `[Spawn]` area set, a safe tile that is no base pad; empty teams never
  wipe). Result shown ~3 s (big text and
  chat), 5 s countdown, next base, warped from wherever they are. Match:
  first to **5**, ahead by **2**; then everyone back to a start position
  for the next `.startbd`. Score and base show at the top right. Bots on
  freq 0/1 count as players (they don't know Base Duel yet).
- Base Duel switches off (owner, 2026-12-10, after the test build): **the
  flag game**, whatever the settings file's `[Flag]` says (no flags, no
  turf flags, no periodic points; `World::flags_off`), and **warping**: the
  Warp key (Insert) says "Warping is off in this game mode." and does
  nothing, and the Warp prize no longer moves the ship (Claude's call: it
  would also take a player out of the base) (`World::warp_off`).
- Base Duel's screen (owner, 2026-12-10, branch `base-duel-game-mode-timer`):
  the 10- and 5-second countdowns in the Trench Wars counter digits, tinted
  yellow, where the countdown number was; the round's running time (MM:SS)
  under "Base N   a - b", in the same Continuum font and yellow (owner,
  2026-12-15); the winner announcements "Frequency N Wins the round!" /
  "Frequency N Wins the Match!" drawn letter by letter from the Raptor
  Hangar gold character sheet (owner, 2026-12-15: the sheet, not the
  `.ttf`), centred, at two thirds of the sheet's size so each 3-pixel block
  is 2 screen pixels (about a third of the screen wide), 24 pixels under
  the bottom of the countdown digits (owner, 2026-12-15). The stats button is now
  **"Stats for last match"**, its tabs Last match (opens first), This match,
  Last round; after a match is won the window opens on Last match by itself
  for 5 seconds, then closes (a click in it keeps it open).
- Greens around the middle (owner, 2026-12-10): as in Continuum they come
  from the settings file's `[Prize]` (a square around the map's centre,
  `MinimumVirtual + UpgradeVirtual x players` tiles wide; at most
  `PrizeFactor x players / 1000` of them; `PrizeDelay`, `PrizeHideCount`,
  `PrizeMin/MaxExist`; `[PrizeWeight]` for which). The arena builder and
  the Game mode builder now switch greens on too (`Game::start_greens`);
  before, only zones did.
- **Stats** (owner, 2026-12-10; `modes::stats`): every round and match
  records, per player and team, the legacy readout's columns ST (safe
  touches = tags) K D TK KS KS# KSE R KPM Time DG DT Att AtBy Rep Brst and
  its highlights (Highest rated ... Most field time). Kill streak = 5 kills
  without dying. R = (K - TK) / (D + 1) (worked out from the owner's
  screenshot, it gives every number in it); KPM = K / minutes in play.
  `*S` left the fight, `*D` left the arena. A **"Stats for last round"**
  button just left of the energy bar opens a window (stays until the
  button or Esc) with tabs Last round, This match, Last match: winners
  first, team rows, highlights, the key. Base Duel only for now; built so
  other modes can use it. `Event::Damaged` carries who fired (`by`).
- Developer options: `SSR_MODE_BUILDER=1` or
  `=[<conf folder>/<set>,]<maps folder>/<map>` (pick and scan), `SSR_STARTBD=1` (type `.startbd` once the map is in),
  `SSR_STATS_OPEN=1` or `=match` (open the stats window).

## Per-arena extended graphics pilot

**Save mode as... over an existing name** (owner, 2026-12-15): it says
'A mode called "<name>" already exists.' and asks "Overwrite the current
saved version? (this will update all arena packs that contain this game
mode) [Yes] [No]". Yes replaces the saved mode (never a built-in one) and
puts the new version in every arena pack whose mode has that name, and in
those packs' copies inside zone crates; No goes back to typing a name.

**Base Duel locks its settings file and map in the arena builder** (owner,
2026-12-15): a Base Duel mode saved by the Game mode builder records its
settings folder and file and its maps folder (`settings folder`,
`settings`, `map folder` lines). Choosing it in the arena builder picks
and highlights all four columns, and they can't be changed (a click says
they're locked in); the builder then only finishes the `.arena` pack.
Older Base Duel modes lock just their map; re-save them to lock the
settings file too.

**Nothing chosen on opening** (owner, 2026-12-15): the Game mode builder
and the Arena Extended graphics editor open with no game mode, settings
folder, settings file, maps folder or map picked, and remember nothing
from last time (the shared `mode-builder-selection.txt` is no longer
used). The settings files column is empty until a settings folder is
chosen, the maps column until a maps folder is chosen, and a map is only
scanned once a game mode is chosen (future custom modes will need their
own map links). Assigned extended graphics still come back when the same
mode and map are picked again.

**Editor menu bars: Ships and To Hangar only** (owner, 2026-12-15):
Arenas shows the arenas of the zone you are in, Zones is for switching
zones, and Options belongs to the hangar and zones, so none of them is in
an editor. The ship settings editor, the arena builder, the Game mode
builder and the Arena Extended graphics editor show only Ships and To
Hangar, centred; A, Z and O open nothing there.

**Window and chat in both windows** (owner, 2026-12-15): the window always
ends above the menu bar; the chat (and the line being typed) is drawn
under its see-through background; the chat is wiped whenever a test arena
is left (Back to the columns, a new test arena, or the hangar).

**Counters, game-wide** (owner, 2026-12-15): every mode's countdown is
drawn just under the energy bar, the size and place Trench Wars turf's
pack uses (two 24 x 34 digits, 28 apart, the block centred, 4 under the
energy anchor), in Base Duel's yellow. Assigned `.digits.png` counters go
there too, at their own size (shrunk only to fit). Every counter shows at
least two digits with a leading zero ("05"), for built-in modes, modes we
build later and custom digit sheets.

Engineering lists **Arena Extended graphics editor** above **Game mode
builder**. The Game mode builder lists **only Base Duel** (owner, as in
#15; restored 2026-12-15): only modes that scan their map belong there.
The graphics editor and the Arena builder offer every game mode.

**Extended graphics live in the arena pack** (owner, 2026-12-16; spec
`docs/superpowers/specs/2026-12-16-pack-extended-graphics-design.md`;
replaces "travel with the game mode" of 2026-12-15, which made a new
"<mode> - <map>" game mode for every graphics setup):

- The workflow: ship settings editor → arena builder (arena part of the
  settings, Overwrite or Save as) → build the pack → **Arena Extended
  graphics editor** on that pack.
- **The first window lists the arena packs** (grouped as the arenas
  folders are), each with "<game mode>, <settings file>, <map>" under its
  name; a pack that can't be read is red with its reason and can't be
  picked; the wheel scrolls; nothing is chosen on opening; with no packs
  it says "No arena packs yet: build one in the Arena builder."
- Picking a pack and **[ Edit Extended Graphics ]** flies that pack's
  arena (its settings, map and mode, its graphics showing) with the
  picture browser open; every Assign/Clear shows at once. Under the
  assignments: **[ Clear All Assignments ]**, then "Save assignments and
  return to main Arena Extended graphics editor window? [Yes] [No]". Yes
  saves into the pack (its `graphics.txt` and pictures under
  `extended/`) and its copies inside zone crates, and goes back to the
  list; No goes back to the pack list without saving (owner, 2026-12-16);
  leaving with unsaved assignments asks first. The chosen picture is
  previewed at its own size (shrunk only to fit the window; owner,
  2026-12-16: at least 3/4 size, the old 48 px thumbnail was too small).
  **No game mode file is ever written.** A set saved empty is one
  `graphic none = none` line and stays cleared.
- **Inside the pack:** `graphics.txt` holds `graphic <slot> = <folder>/<file>`
  lines, kept apart from the pack's mode and settings, so Save pack, Save
  as new settings file, renaming a pack and re-saving a game mode (which
  updates every pack holding it) never change a pack's graphics. Events
  the pack's mode doesn't have aren't drawn.
- **Old graphics aren't lost:** a pack without `graphics.txt` uses its
  mode copy's `graphic` lines for its map; building a pack from a mode with
  such lines copies them into the new pack. Game mode files keep any old
  lines (fresh arenas such as the Game mode builder's test still show
  them); the "<mode> - <map>" copies stay until the owner deletes them.
- **Base Duel** works the same way: build its pack, then do its graphics
  in the graphics editor. The Game mode builder's test needs no custom
  graphics (owner).
- **The window stays while testing**: after [Edit Extended Graphics], the
  graphics window stays on screen while flying, through `.startbd` and the
  match; Esc goes to the menu bar instead of closing it.
- **Packs and zones carry the pictures**: an `.arena` pack stores the PNGs
  its own map uses under `extended/<folder>/<file>`, so it draws them on any
  PC with no `extended graphics` folder; a zone crate carries its packs
  whole. The graphics are drawn wherever the arena is played or edited:
  the editor's test arena, the Game mode builder's test, the arena builder
  and zones. Picture packs (`.digits.png` and the rest) stay separate; an
  assigned graphic takes the place of the pack's picture for that event.
  With nothing assigned, events are announced in the chat as before.
- **A Base Duel fork follows its new settings file**: when the arena
  builder saves arena changes to a new settings file
  ("Save arena specific changes to new settings file?"), an own Base Duel
  mode is switched to that file, so the final pack built from the fork
  keeps the door/spawn edits and the graphics.
- **"Open existing arena pack" lists only that pack's own game mode**: the
  window is for renaming, removing, or editing the pack's settings or map,
  not for picking another mode.
- Developer option: `SSR_GRAPHICS_EDITOR=1` opens the graphics editor's
  pack list; `SSR_GRAPHICS_EDITOR=<pack name>` also chooses that pack and
  presses [Edit Extended Graphics] (screenshots).

## Base Duel bots (owner, 2026-12-15; rebuilt 2026-12-16; branch `base-duel-bots-behavior-test`)

Design: `docs/superpowers/specs/2026-12-16-base-duel-bots-marvin-port-design.md`
(first version: `2026-12-15-base-duel-bots-design.md`), plan
`docs/superpowers/plans/2026-12-16-base-duel-bots-marvin-port.md`.

- **A bot set of its own** (owner: "an entirely new set of bots", zero bots
  untouched): `bots/src/baseduel/` with its own brain (`BaseDuelBrain`).
  Behaviours **Base Duel anchor** and **Base Duel rusher** (Bot editor,
  `?bot do`). The only zero change: `ExecuteContext` has a read-only
  `duel` field (`None` for zero bots).
- **A faithful copy of My-Marvin** (owner, 2026-12-16: "rebuild the entire
  marvin stack as a faithful copy"; the first version, Marvin's tree on our
  zero parts, played nothing like Base Duel). jonpad01's My-Marvin
  (owner's `baked-cake-marv-master.zip`,
  https://github.com/jonpad01/My-Marvin) has **no licence**: read for
  facts, every line written here. Copied step for step, with Marvin's
  numbers: ray casts (`rays.rs`), areas and their outer walls
  (`regions.rs`), path graph, tile weights and A* (`graph.rs`), the base
  route and "where am I on it" walk (`search.rs`), steering (`steer.rs`:
  arrive, face, wall feelers, flying in reverse, Forward/Reverse
  overrides), aiming (`shooter.rs`: intercept, bouncing shots, range), the
  influence map (`influence.rs`) and every Devastation node in Marvin's
  tree order (`team`, `attach`, `target`, `combat`, `movement`). The brain
  runs as Marvin's `Bot::Update`: tree, wall feelers when the next path
  point is within 20 tiles, steer, override cleared.
- **What that means in play**: the anchor holds 45 tiles + braking
  distance + up to 10 (low energy) back along the route from its target
  and backs off in reverse when nearer or when enemy fire lies ahead; in
  sight it bursts and dodges but does not shoot (Marvin's anchor only
  shoots sitting on a safe tile with nowhere to back off). Rushers path
  to the target, drive forward when they would reach range before
  turning round, and fire only when the intercept point lies in their
  line and in range. In the base any enemy in the base's area is a target
  (no screen limit). No target: patrol the middle, or go for the enemy
  tile (home when last in the base) and sit on it firing.
- **Removed** (owner agreed, 2026-12-16): the first version's extras
  (anchor firing while holding, "push when 1 v 1", rushers ignoring
  enemies they had passed, last rusher fighting, prizing up on greens).
- **Auto-prize** (owner, 2026-12-16): the bot runner gives a living Base
  Duel bot its ship's AttachBounty when below it, so a bot back in the
  middle attaches at once to a teammate still in the base (logged once per
  life). Attaching follows Marvin: while both teams are in the base, a
  bot in the middle attaches (100 ms between presses) to the teammate
  Marvin's leak rule picks and presses F7 again on arrival. **Full energy
  to attach** (owner, 2026-12-16: "marvin needs to cheat and set his
  bot's energy to full"): as Marvin's `Attach()` does, the runner fills a
  waiting bot's energy just before its F7, so it attaches at once; only
  then, so bots can still be killed.
- **Anchor safety beyond Marvin's live code** (owner, 2026-12-16: anchors
  died too easily, causing team wipes; he chose Marvin's own switched-off
  ideas, completed): the anchor holds the larger of 45 tiles and the
  enemy's gun reach ((closing speed + bullet speed) × bullet alive time;
  bullets only, as Marvin's line); up to a quarter further back when the
  enemy team is stronger (each duelist in the area counts energy × gun
  reach), closer when ours is; enemy ships mark the influence map ahead
  of them (10 tiles + 3/4 of their speed, three wide, by energy), so the
  anchor backs off from ships as well as shots.
- **Anchors never sit still** (owner, 2026-12-16: "anchors absolutely
  cannot sit still on a corner tile, or any tile"): where Marvin would
  park (its safe tile, a corner where it can't see behind it, or 0.25 s
  nearly still) the anchor goes back and forth along the route between
  its holding spot and 6 points further back (6 ahead at the end of the
  route), firing while on a safe tile; nearly stopped, it turns its
  nearer end (nose or tail) toward its way and thrusts, instead of
  Marvin's turn-then-thrust.
- **Rushers keep apart** (owner, 2026-12-16; not in Marvin): a teammate
  nearer than a bomb's blast (`BombExplodePixels`, at least 3 tiles)
  pushes a rusher away, so bots that detach together don't die to one
  bomb.
- **Lag attaching** (owner, 2026-12-16: "replicate that behavior ...
  with the command !lagattach on/off"). The game: a teammate who died
  less than 0.7 s ago can still be attached to; the attacher lands where
  the ship blew up and is free at once (ASSS `PAttach` never checks for
  death, only the client refuses; zero's `kLagAttachTime` is 0.7 s;
  `sim::attach::LAG_ATTACH_TICKS`). Applies to everyone. The bots:
  Marvin's `AllowLagAttaching` (on by default) lets a bot choose such a
  teammate; `!lagattach on|off` (no argument: current status) switches
  it, said publicly for every Base Duel bot (one answer), privately for
  that bot, answering with Marvin's texts.
- **Wall feelers fixed** (2026-12-16): Marvin's `AvoidWalls` can pull a
  nearly stopped ship into a wall (the ray walk reports a wall just past a
  short feeler, which turns its push negative); only walls within the
  feeler count. This was wedging anchors against base walls.
- **League enhancements, from the bdl finals replay** (owner,
  2026-12-16; replay `ss-replay.pages.dev/?r=bdl-bd202611151432`,
  measured from its recorded positions and shots). First built as
  replacements for our movement (anchor held 28 tiles in a straight line,
  rushers hovered 15-19); the owner saw anchors circle their own warp-in
  tile (on bdeg's winding bases a straight line runs through walls) and
  ruled: "enhance our last set of behaviors ... not completely replace
  them", movement for anchors and rushers back as before. What stays, on
  top of the previous movement:
  - *Anchor bombs* (`AnchorBombNode`): Marvin's anchor never fires at a
    target it sees; ours bombs it from up to 27 tiles, no more than every
    3 s (out of sight, Marvin's bouncing shot at the same 3 s), and fires
    its gun while bombs reload. League anchors: ~90% of kills by bomb,
    median 27 tiles, every 3.0 s.
  - *Backs off facing the enemy*: only while backing off (Marvin's
    reverse), moving along the enemy's line, the anchor keeps its nose on
    the enemy it sees (`face_enemy_keys`). Forward travel is untouched.
  - *Anchor mines where the league laid them* (`AnchorMineNode`): in an
    open room or junction (3 of 4 ways open 4 tiles), the enemy out of
    sight 14-40 tiles off, a pair 3 tiles apart within 3 s, then not for
    45 s. Replay: 216 mines in 150 bursts of 1-2, ~3.6 tiles apart, 99%
    with the enemy unseen, median 27 tiles off, in rooms/junctions, the
    anchor moving on; an enemy crossed the spot within ~10 s a third of
    the time.
  - *Rushers*: a bomb on every sixth shot (`RUSHER_BOMB_EVERY`); repel
    under 30% energy with the target within 13 tiles; at least 5 tiles
    apart (`MIN_SPACING`; owner, 2026-12-16: "a good change", keep it).
  - Re-entry: no change (league 0.64 s after reappearing; ours ~0.01 s).
  Measured with the ignored test `replay_stats` (`BD_LEAGUE=1` league
  settings, `BD_SEED`): league settings, an hour: ~3,500 kills (league
  3,300), anchors ~30 tiles out, ~750 bombs, ~150 mines. Anchors now die
  far less than before (0-4 an hour on SVS settings vs 7), and bot-only
  rounds are rarer (0-1 an hour vs 2-6 on the same seeds).
- **Attaching only to a living teammate** (owner, 2026-12-16 log: anchors
  sat in the middle while their last rushers died): Marvin's
  `SetAttachTarget` could pick a dead teammate still lying in the base (the
  anchor's rule: nearest our tile) or the bot itself (the fallback).
  Candidates must be alive, or just killed with lag attaching on, and never
  ourselves; with none, no press.
- **Last stand on the warp-in tile** (owner, 2026-12-16): pushed back onto
  its own warp-in (safe) tile, wanting to back off further, the anchor
  holds still there and fires, so teammates can attach there and break
  out; it leaves when Marvin's rule says go forward. The one exception to
  "never sit still".
- **Faster through the base** (owner, 2026-12-16: "very slow to traverse
  the base ... more nimble"; bdl finals replay: rushers travel ~15 tiles/s
  with no enemy near, ours did ~7): (1) path points the path goes on from
  are passed at speed (`arrive_through`: full speed straight on, 45% at a
  right angle), only the end is arrived at (Marvin brakes to a stop at
  every point); (2) thrust while finishing a turn once within ~35 degrees
  (`THRUST_CONE`; Marvin waits until lined up); (3) wall feelers off to
  the side push sideways, only the straight-ahead one brakes (Marvin's
  corridor side walls braked ships hard); (4) the afterburner (never used
  by Marvin) while thrusting with half energy or more and no enemy within
  40 tiles, and while the anchor backs off. Measured (`replay_stats`,
  league settings): free travel ~8-9 tiles/s (fastest tenth ~15) vs ~7
  (13) before; league 14.7 (21.7).
- **Builder defaults** (owner, 2026-12-16): 5 v 5, the owner and four
  bots on team 0, five on team 1; Terrier anchors, Spider rushers.
- **Warp home** (Marvin `DevaWarpNode`): a bot out of the middle with no
  enemy in the base presses Warp when Marvin's 30 s timer runs out.
- **The match tells the bots** (read-only `bots::duelview::DuelView`) the
  base being played and both warp-in tiles, only while a round is on
  (Marvin guessed the base from where players were). "The middle" is
  team 0's `[Spawn]` centre (Marvin: 512,512).
- **Skill**: Easy is Marvin's "Nerf" (+1 aim box, +5 hover); Normal and
  Hard play Marvin's normal bot.
- **Game mode builder: Bots section** (after a scan, above Save): Team 0
  (You +) / Team 1 sizes 0-8 with `<` `>`, Skill, a list (Name, Ship,
  Team, Role: click to change; wheel scrolls), [ Add bots ] [ Remove bots
  ]. Defaults: you + 2 v 3, anchor Lancaster, rushers Warbird, Normal. One
  anchor a team; a lone bot (the owner counts as a teammate) is a rusher.
  Edits update bots in play in place; Back and Exit send them away. Not
  saved with the mode. `SSR_MODE_BUILDER_BOTS=1` adds the default bots
  (screenshots).
- **Session log**: bots joining/leaving, the path graph and routes built
  (with times), auto-prize, attaches, a bot stuck 10 s off a safe tile, a
  bot touching the enemy tile.
- Measured: 16 bots 0.39 ms per tick (release); the path graph for a ship
  size is built once, about 0.4 s, when first needed. With the anchor
  safety, bot-only 3 v 3 on bdeg plays long rounds (about one an hour:
  anchors seldom die without a human pushing).

## Map regions (eLVL) (owner, 2026-12-10; branch `game-mode-builder-base-duel`)

Design: `docs/superpowers/specs/2026-12-10-base-duel-design.md` (Stage 1 of
Base Duel and the Game mode builder; plan
`docs/superpowers/plans/2026-12-10-base-duel-stage1-regions.md`).

- The game reads everything DCME stores in a `.lvl` (`sim::elvl`, as ASSS
  `mapdata.c` and DCME `eLVLdata.cls`): map attributes, regions (name,
  tiles, colour and every setting), `TILE` tiles (added to the map),
  wall-tile sets, text tiles, bookmarks, LVZ links, DCME's ID, and any
  unknown chunk (kept). A broken part is left out and logged; the map
  still loads. Maps without this data play exactly as before.
- Regions act as on an ASSS zone (owner said yes, 2026-12-10;
  `sim::region`): every `Misc:RegionCheckInterval` ticks (default 100, as
  ASSS) the game sees which regions each ship is in and tells game modes
  (`RegionEntered`/`RegionLeft`). No antiwarp: the ship's antiwarp stops
  nobody (it still pays for it). No weapons: shots cost energy and show to
  the shooter only, but hit nobody. No receive antiwarp: others' antiwarp
  doesn't stop the ship. No receive weapons: weapons fired while the ship
  is inside never hit it (decided when fired). Auto-warp: to a spot (a
  negative coordinate keeps the ship's), or to another arena of the zone
  (bots leave the arena). "Is a base" and "no flag drops" do nothing (as
  ASSS); region script code is kept, never run.
- Players never see regions (Continuum doesn't draw them). Developer
  option `SSR_SHOW_REGIONS=1` tints them in their editor colour with their
  names.
- The session log lists each map's eLVL data and regions on load, and
  every region entry, exit and auto-warp.
- Test map: `testdata/bdeg/bdeg.lvl`, the owner's Base Duel map (98
  regions: `EG1_0`..`EG48_1` one tile each, plus `SKIP_...` and
  `STYLE_BDEG`).

## Top-right display and the Game mode details button (owner, 2026-12-09)

- `disp.bm2` sits flush right under the energy number in every game
  (`client::display`). LED digits fill its slots: blue (`ledblue.bm2`,
  the owner's) = our frequency, 4 digits (0001); green (`ledgreen.bm2`)
  left pair = flags we carry, right pair = flags our frequency carries;
  red (`led.bm2`) = our bounty, 4 digits (0034). Leading zeros; a number
  too big shows all nines. Slots sit on the picture's dark "8"s (tested).
- The "Game mode details" button sits just right of the energy bar at the
  top, in every game.
- Blue and green LEDs made bolder (as bright as the red); the arena
  builder's first window is 75 % of the screen each way, centred (owner,
  2026-12-09: full screen covered too much).
- King of the Hill (crowns, `[King]`, ASSS `koth.c`): later, as a module a
  zone admin can run in a zone or as a standalone game mode with its own
  arena. Some day the server should run ASSS-style modules (all of ASSS's
  and our own) for any zone crate.
- The spinning shield (`ssshield.bm2`): left alone; the owner saw it in
  some zones and never in others, tied to nothing visible.

## Keys and ? commands (owner, 2026-12-02; built v0.0.27)

Owner: every Continuum key and every Continuum ? command should exist, so
they don't need adding one by one later.

- Keys: every action in Continuum's default key map is in the key list
  (Options → Keys) and does something. F7 attaches to the player selected
  in the roster (Ctrl+F7 drops your turrets; F7 again detaches); F8
  "Graphics" toggles the starfield and light effects (a guess at
  Continuum's meaning; tell Claude if it should do something else);
  spectating (Esc, then S) follows the selected player.
- ? commands (`client/src/commands.rs`, one list): 36 work offline
  (?help ?lines ?namelen ?ignore ?kill ?status ?flags ?spec ?target ?away
  ?log ?logbuffer ?sound ?music ?enter ?leave ?nopubchat ?obscene ?time
  ?best ?crown ?score ?team ?scorereset ?arena ?go ?savemap ?sheep ?buy
  ?userid ?owner ?ping ?lag ?packetloss ?loadmacro ?savemacro); 24 need the
  online server and say so (squads, ?password, ?find, ?zone, ?chat,
  ?message, ?login…); 5 are zone-admin (?get ?set ?setlevel ?getsettings
  ?recycle); 5 are this game's test commands (?bot ?explode ?shutdown
  ?prize ?players). `?kill` says where kill messages go, as in Continuum; the
  old test command that blew up your ship is `?explode`. Unknown words
  answer "Unknown command".
- F2 roster (owner, 2026-12-02, revised the same evening): Continuum's
  own views only; the default is **Team Sort** (players grouped by
  frequency) and F2 cycles Team Sort → Full → Frequency → Hidden → Names →
  Points → Point Sort → Team Sort. (A combined "Team Full" view was tried
  in v0.0.27 and removed.)

## Game modes, the library and zone crates (owner, 2026-12-02; v0.0.27)

Owner's vision: game modes are files (a future Game Mode Editor edits
them); a **zone crate** packages map + ship settings + game mode + bots
+ lineup; the hangar will get an Engineering "Crate Builder" (save new or
overwrite crates) and a Storage Depot listing crates with "Deploy crate";
deployed crates appear in an expandable **Local Zones** list. The game
carries every building block (maps, ship settings, modes, bots, ship
graphics sets) so zones can be put together the traditional way or not.

Built now (the editors and hangar stations come later):
- `crates/modes` (depends only on `sim`): `Mode` files (`assets/modes/*.mode`,
  text with a `[Details]` section shown by the "Game mode details"
  button), and the turf rules (below).
- The **library** (`client/src/library.rs`): built-in maps, ship settings,
  modes and crates compiled into the game; files in `library/maps`,
  `library/ships`, `library/modes` and `crates/*.crate` next to the game
  add to or override them. The old `zones/local-svs.txt` lineup is moved
  into `crates/svs.crate` once.
- **Crates** (`client/src/zonecrate.rs`): `name`, `map`, `ships`, `mode`,
  `bots` (a bot set) and a `[Lineup]` section (same format as the old zone
  file). Built in: "Local test zone (SVS)" and "Trench Wars test zone".
  A crate whose map, settings or mode is missing shows in red with the
  reason and can't be entered.
- **Local Zones**: the Zones menu lists the crates under a "- Local Zones"
  header (Enter or click folds it). `?arena`/`?go` list and enter them.
- **Game mode details**: a small text button at the top right in a zone;
  it opens a window like F1 with the mode's rules (Esc closes).

## Trench Wars test zone (owner, 2026-12-02; v0.0.27)

- Map `assets/maps/trench.lvl` and settings `assets/ships/trench.conf` are
  Trench Wars' own files from the owner's reference folder (owner: they go
  in the public repository, like the SVS map).
- Flags: `FlagMode=2` (turf), three static flags in the flag room.
- **Turf mode** (`modes/src/turf.rs`, facts from mervbot-trench, values
  editable in `trench-turf.mode`): touching flags starts a 3 s claim (the
  holders touching back cancel it); a team holding for 90 s (paused while
  a claim is pending) wins: message with the victory bell, an announcement
  10 s later, a big 10…1 countdown, everyone warped and reset 2 s before
  the next round, which starts 40 s after the win with "Round started!"
  and the goal sound; flags reset to nobody. The first round also starts
  40 s after the zone opens.
- **Lineup** (owner): per team 5 Spiders, 2 Sharks, 1 Terrier (bot set
  "TW base (16)"); players join in any ship without replacing a bot; Zone
  Admin can change it.

## Trench Wars bots (built 2026-12-02, `bots/src/basing.rs`, `sector.rs`)

After plushmonkey's zero `zones/trenchwars` (MIT), on this crate's trees:
- **Flag room** (`sector::flag_room`, zero `BuildFlagroom`): a flood from
  the flags' middle. The owner's map has no doors round the room, so the
  roof curve applies from the start and the flood stops 40 tiles to each
  side (2341 tiles: the domed room and its two down-corridors).
- **Base Spider** (also any ship but those below): fights enemies met in
  the base, rides a Terrier when more than 50 tiles from the flags (gets
  off after 1 s), flies to the room, and the Spider nearest the flags
  claims the ones not yet ours. Dodges when 40% of its energy is coming
  in, except from a weak (< 450) enemy within 20 tiles, which it rushes.
- **Base Shark**: repels anything coming within the repel distance, dodges
  at 10%; with no enemy above it near the base it lays mines on the flags
  (until its team has 3 there), then the lower and upper entrances; rushes
  enemies in the room and mines/bombs within 8 tiles unless its Terrier is
  within 16 tiles.
- **Base Terrier** (shortened from zero's): portal/dodge; waits below the
  entrance while the room has enemies and fewer than 2 of its team; in the
  room moves to the safest quarter (enemies minus team), shoots within 10
  tiles, bursts near walls.
- **Base Javelin** (not in the default lineup): stays within 10 tiles of
  its Terrier; bullets within 6 tiles; a bomb when its flight, bounces
  included, goes off close enough to do 1000 damage. The flight is
  `sim::weapon::project_bomb`, the game's own bomb code, so the prediction
  is exact.
- Narrow gaps: since the zero port's part 1 all bots fly with zero's own
  movement (see "Zero bot port"), which threads the 2-tile gaps itself.
- Not built from zero yet: the Terrier's X-radar toggling, entrance rush
  and stuck-warp; the Javelin's aim wiggle.
- Measured: 16 basing bots ~0.19 ms per tick (budget 2 ms); a full turf
  round in the tests is won in about 3.5 minutes of game time.

## Zero bot port (started 2026-12-02, `bots/src/zero/`)

Owner (2026-12-02): the bots must behave exactly as plushmonkey's zero bots
did on a Continuum server. Approved plan: stop approximating zero and
translate it file by file (`docs/HANDOFF-zero-bot-port.md`), from
https://github.com/plushmonkey/zero at commit `b3858f8` (MIT; notice in
`THIRD_PARTY_NOTICES.md`; each translated file names its zero source).

- **Floats allowed in `bots`** for the port (zero uses `float`); zero's
  maths is copied so it behaves the same, including its pi of 3.14159.
  `bots` still depends only on `sim`.
- **Part 1, flying (done):** every bot moves with zero's movement stack:
  `Map.cpp` fit/cast rules (`zero/map.rs`), `RegionRegistry`
  (`zero/regions.rs`), `NodeProcessor` + `Pathfinder` + `Path`
  (`zero/path.rs`: 4-way A*, tiles near walls dearer, (5 - d)^2 within 5
  tiles, 300 to enter a safe zone, doors and bricks checked as they are
  now), `Steering` + `Actuator` (`zero/steering.rs`) and `GoToNode` /
  `FollowPathNode` with zero's wall-bounce "stuck" recovery
  (`zero/movement.rs`). The actuator's forward/backward/left/right drive
  `sim::Input`; fire, items and afterburner still come from our trees.
  - Shared, not per bot: zero builds a 1024 x 1024 graph per bot; here
    one graph per ship radius serves every bot (built once, ~0.4 s on the
    Trench Wars map), with one shared search buffer. Same paths.
  - "Solid" means what stops a ship in `sim` (doors as they are, bricks
    of other teams); zero's events (doors toggled, bricks, warps, attach,
    ship change) are noticed by comparing with the last tick. A jump of
    over 4 tiles in a tick counts as zero's teleport event.
  - Results (lone bot to the flag room, Trench Wars map): wall bounces per
    trip 0-3 (were 5-11), time nearly still ~0.1 s (was up to 1.6 s),
    every ship faster (Terrier 16 s, was 23 s). 16 bots: ~0.3 ms per tick.
  - Until part 2 our trees' wishes are turned into zero steering calls:
    a path is `GoToNode`, a point is `SeekNode`, "away" seeks the mirror
    point, `arrive` is `ArriveNode(1.25)`, a facing is `FaceNode`.
- **Part 2, thinking (done 2026-12-02):** the four Trench Wars base
  behaviours (Base Spider/Shark/Terrier/Javelin) now run zero's own basing
  bot, `BasingBehavior` (which picks the tree by ship, as zero): its tree
  engine (`zero/behavior.rs`: sequences resume at a running child,
  zero's parallel and blackboard), every node the basing trees use
  (`zero/nodes.rs`, `zero/basing.rs`), `HeuristicEnergyTracker`
  (`zero/energy.rs`: enemy energy is guessed, as the server never sends
  it; Trench Wars "Maximum") and the zone set-up (`zero/trench.rs`:
  `BuildFlagroom`, `BuildBase`, base bottom, entrance routes). Included
  now: Terrier X-radar, entrance rush, stuck-warp; Javelin aim wiggle;
  zero's own bomb simulation; the waypoint fallback and warp-out.
  - Owner's ruling: SVS bots stay as they are for now (not zero's SVS).
  - Where zero read the server, the bots read the world: other players'
    positions (zero's "synchronized" = within radar range), weapons,
    flags (turf flags at their tiles), mine counts (`mine_check`).
  - `request_ship` is the bot's own ship (zero defaults to a Spider and
    asks the server; our lineup sets ships). zero's `?scorereset` timer
    and the TW server's ship locks are chat-only and left out.
  - Map: `trench.lvl` has 3 flags (510-514, 269), so the flag position is
    (512, 269) as zero's default; flag room 2593 tiles; base bottom row
    441. `CalculateBaseBottom` ties (C++ hash-map order) take the lowest
    row.
  - Results (16-bot lineup, `game_report`/`stall_report` tests): 1 spell
    of a bot over 1 s nearly still outside the flag room in 90 s (was
    dozens, up to 50 s, of Spiders pushing into walls: our old trees
    charged enemies behind walls; zero only takes on enemies it can fly
    straight at); in 3 min ~134 kills, 19 flag claims, Sharks mine and
    repel, Spiders ride Terriers; ~0.46 ms per tick; a turf round won.
  - Old trees in `basing.rs`/`sector.rs` stay only for their unit tests;
    remove them once nothing needs them.
- **Commands (done 2026-12-02; owner: "use the commands the zero bot
  code expects"):** zero's `CommandSystem` (`zero/commands.rs`), answered
  by every zero bot (the Trench Wars base bots). Exactly zero's: `!` or
  `.`, `;` between commands (only the first takes the `!`), aliases
  (`!behavior`/`!b`, `!behaviors`, `!setfreq`/`!sf`, `!setship`/`!ss`,
  `!info`/`!i`, `!say`, `!help`/`!h`, `!commands`/`!c`, `!lock`,
  `!quit`, `!reload`), which chats each answers on (most: public, team
  and private; `!behaviors`/`!help` private only; `!commands`/`!lock`
  private), replies word for word, and security levels (0: behaviors,
  info, help, commands; 1: behavior, setship, setfreq; 10: say, quit,
  reload, lock). Zone Admin (the launcher) is level 10 (a zero owner),
  everyone else 0 (zero's `*default*`). Left out: `!go` (one arena).
  `!quit` sends the bot out (as recalled); `!reload` says there is no
  config. A public `!behavior x` from an operator switches every zero bot
  (zero bots all hear public chat).
  - Behaviours (`!behavior`): zero's Trench Wars `basing`, `solo`,
    `team`, `turret` and `none` (`zero/trench_other.rs`), each with its
    `OnInitialize`. Team asks for a Warbird and its own frequency (zero's);
    solo no longer does (owner, 2026-12-03: see "Zero bot menus"); a bot's
    ship and frequency requests are carried
    out by the runner (`World::change_frequency`, new: like a ship change,
    the ship comes back at a start point) and written into the lineup so
    it doesn't fight them. zero's Bomber turret tree never fights (an
    empty first branch that always succeeds): kept.
  - Chat: typed public/team/private lines go to the bots
    (`chat::Sent`); `/` is the player selected in the roster.
- **Attached turret picture (done 2026-12-02):** a rider isn't drawn as a
  ship. Each rider shows as `turret.bm2` (40 x 40 with its ring, a frame
  per facing, 8 x 5; owner's choice for the whole game, replacing zero's
  16 x 16 `turret2.bm2`) centred on its carrier, turned to the rider's
  facing, and the riders' name tags stack 12 px apart under the carrier's
  tag, as zero's client draws attached players (`PlayerManager::Render`).


## Zero bot menus (owner, 2026-12-03; v0.0.32)

Spec: `docs/superpowers/specs/2026-12-03-zero-bot-menus-design.md`.

- **Zone Admin has three pages** (owner chose separate pages): **Bots**
  (every bot, sets, dispersal, as before), **Zero bot solo** and **Zero
  bot turret**. All three are views of the one lineup: a bot's behaviour
  ("Zero solo" / "Zero turret", new in `bots::behaviours`) decides its
  page; Ctrl+S saves them all with the zone, and sets save them by name.
- **Zero solo: the menu wins** (owner). A solo bot keeps the ship and
  frequency the menu gives it: zero's `SoloBehavior` Warbird request and
  its hop to a random private frequency when sharing one are left out
  (also for `!behavior solo`). Since zero's Warbird request is what
  knocked a riding bot off its carrier, solo detaches instead. The
  fighting is zero's exact solo (Warbird) tree in any ship. `!setship` /
  `!setfreq` still work.
- **Zero turret: bombers fight** (owner: Javelin, Leviathan and Shark
  turrets should fire bullets and bombs when appropriate while riding a
  Terrier). zero's `CreateTurretBomberBehavior` never fought (an empty
  first branch). Rewritten (`turret::bomber_fight_tree`): a bomb when
  zero's own bomb-path check (`BombRectCollideQuery`, as the basing
  Javelin) says it hits the nearest enemy; otherwise a bullet aimed with
  bullet lead (as zero's gunner) when its line meets the enemy; faces the
  bomb aim beyond 15 tiles, the bullet aim closer; nothing from a safe
  zone. Gunner and carrier trees stay zero's.
- Solo page (Claude's calls, owner may fine-tune): rows Ship, Freq,
  Skill per bot; Bring in; `[Deploy solo] [Recall solo] [Add bot]
  [Remove]`. A new solo bot: Warbird on the lowest frequency 2-9 no
  lineup bot uses. Deploy solo lets only solo bots in (other waiting bots
  are held).
- Turret page: Team freq (0-9, sets every turret bot); rows Ship, Skill;
  `[Deploy team] [Recall team] [Add bot] [Remove]`. The first Add bot
  makes a team: Terrier, Warbird, Spider, Javelin; later ones add a
  Warbird. Turret bots come in all at once whatever "Bring in" says
  (`lineup::plan`), so the riders find their Terrier.
- **Mouse everywhere in Zone Admin:** click a page, a row, a value or its
  `<` `>`, a bot's column (again to change it), a bot's State (recall /
  bring back), a button; the wheel scrolls the bot list. Clicks and
  drawing share one layout (`ZoneAdmin::lines`). Developer option
  `SSR_ADMIN_PAGE=bots|solo|turret` (screenshots).

## Game screen settings, respawn countdown (owner, 2026-12-03; v0.0.37)

- **Settings' HUD section is now "Game screen"** (owner), holding
  Continuum's Esc-menu settings first (owner crossed out Help ticker,
  Engine sounds, Arena List and the ship list): Stat box (the view F2
  cycles through; F2 updates it), Stat box lines (Continuum's PgUp/PgDn
  "Adjust stat box", 1-40, default 20), Name tags (F3; was "Names on
  ships"), Radar size (F4), Messages (F5; was "Chat lines"), Ignore
  macros (I: hides other players' macro messages; nothing to hide until
  online play), then HUD size, Radar zoom, Name column, Frame rate.
  Saved in `settings.cfg` [HUD] as `StatBox`, `StatBoxLines`,
  `IgnoreMacros`. Quit (Ships menu) and Help (F1) already existed.
  Banner (B) is its own project, later.
- **Arena settings edit the team spawns** (owner; ASSS `[Spawn]`
  `Team0-X` ... `Team3-Radius`): a row per team (X, Y, Radius in tiles;
  X/Y 0 is the map centre and a negative value counts from the far edge;
  0, 0, 0 = no spot), typed or Left/Right, Enter for the next column;
  "Restore the zone's spawns" goes back to the ship settings file's. Used
  from the next spawn on (`Game::set_spawns`); Ctrl+S saves them with the
  arena's lineup in its zone (`Spawn0=512,447,43` lines; the shared ship
  settings file is untouched). A zone has one arena so far: its public
  arena.
- **Bot names are typed in the Zone Admin** (owner): Name is the last
  column in Enter's order (a row starts on Ship) though drawn first; up to
  12 letters, not `,` or `=`, at least one stays.
- **The choice follows a bot that regroups** (owner's bug): the Zone
  Admin remembers the chosen row itself, so an in-play bot that moves to
  its new frequency's group a moment later stays chosen.
- **F7 tells why it didn't attach** with Continuum's messages ("Bounty not
  high enough to attach.", "Not enough energy to attach.", "Cannot attach
  to a spectator." ...; `AttachRefusal::message`). Antiwarp: "AntiWarp
  engaged by: Name", see "Short messages over the game". (Owner asked
  whether SVS lets you attach to any teammate: yes, `TurretLimit=5` on
  every ship, with `AttachBounty=12` and full energy.)
- **Red respawn countdown** (owner; nullspace `PlayerManager::Render`):
  after our explosion, the seconds until we come back ("%.1f") in the
  font's deep red in the middle of the screen (`Game::respawn_countdown`).

- **Short messages over the game** (owner, 2026-12-31: "YES" to replicating it; `client/src/notes.rs`): kills ("Name(bounty) killed by: Name", with flags "Name(bounty:flags)
  killed by: Name": Continuum's own two formats, `Continuum40-analysis/strings.txt` 0x4accd0 and 0x4acce8), in yellow if we killed or were killed, else green; why a key did nothing
  ("Not enough energy to attach.", mines, warp, ship, spectator, frequency), in yellow; what a green was ("Repel! MAX"), in green. No longer in the chat.
  Seven lines from 20 % of the screen's width and 60 % of its height, five seconds each, a free line first, else the oldest's (nullspace `NotificationSystem`).
  Not proven from Continuum's own code: the place, the time and that others' kills show.
- **"AntiWarp engaged by: Name"** (owner, 2026-12-31: yes; Continuum's string 0x4ae584, nullspace `PlayerManager::IsAntiwarped`), yellow, in the same place: when an enemy's
  antiwarp stops our warp, portal or attaching, once per key press (`Event::AntiwarpEngaged`). The first enemy found is named. The short settling after one's own warp or
  attaching stops us without a word. It replaces our own "Cannot attach while antiwarped."
- **Antiwarp, newer (owner, 2027-01-02, C40): a square** of `AntiWarpPixels` to each side, whatever the radar shows, as in Continuum's own program (`docs/CONTINUUM_FACTS.md`). The
  next entry holds for Killer Wasp only.
- **How far an antiwarp reaches** (owner, 2026-12-31: "replicate the subspace/continuum behavior"; C nullspace and zero `IsAntiwarped`, `Radar::InRadarView`; the settings' own note:
  "enemy must also be on radar"): the enemy is within `AntiWarpPixels` in a straight line, and inside the square of map the radar shows round us (213 tiles wide, stopped at the map's
  edges; `sim::map::on_radar`). Before, near enough on one axis was enough (nullspace-rs). A player's own Radar zoom doesn't count: else zooming in would switch off an enemy's
  antiwarp. A stealthed enemy stops us too, though he is no dot: the reference asks only where he is.
- `?kill`, `?enter` and `?leave` go round "in chat area, center, or neither" (Continuum's help). Kills begin in the middle, arrivals and departures in the chat.

## Spectator lines, basing ship link (owner, 2026-12-03; v0.0.36)

- **Spectating someone shows Continuum's lines about them** (owner;
  wording as nullspace `SpectateView::Render`): `Engy:` and
  `S2CLatency:` (0 ms for local bots), `Brst: Repl: Prtl:`, `Decy:
  Thor:`, `Wall: Rckt:`, "Super!" / "Shields" when they have them, a
  flagger's `Timer:` in seconds (`Game::watched_info`). From the
  screen's middle, starting below the top-centre pictures (y 72; Claude's
  call: nullspace starts at the top, where our timer is).
- **A zero basing bot's ship and behaviour follow each other** (owner):
  changing the ship picks zero's basing style for it, choosing Base
  Spider/Shark/Terrier/Javelin brings that ship unless the ship already
  flies that style (`BotSpec::set_ship`, `set_behaviour`; both the Zone
  Admin and the Workshop). zero's styles by ship (`BasingBehavior::
  CreateTree`): Warbird, Spider, Weasel, Lancaster, Nightwasp -> Spider;
  Javelin, Leviathan -> Javelin; Terrier; Shark.
- **A borrowed style reads plain "Basing"** (owner): a ship without its
  own basing style shows "Basing" in the Behaviour column (and `?bot
  list`); the help line says whose style ("basing (Spider's style)").
  Files keep the real name (`Behaviour::shown_name`).

## Taller Settings, buttons at the bottom, Tab to view (owner, 2026-12-03; v0.0.35)

- **Settings is six lines (84 px, about a quarter) taller** (442;
  `settings_screen::TALLER`), every section's list with it.
- **A page's buttons sit on the pane's last line** (owner's mock-up:
  "near the bottom of the window"): Zone Admin's bot pages (Deploy,
  Recall, Add bot, Remove) and Bot settings (Deploy all, Recall all). The
  bot list fills the lines between: 19 bots at once (turret 18), so TW
  base (16) shows whole.
- **Bot lists are grouped by frequency like the F2 roster** (owner): a
  red `0001-----...--- 8` heading over each frequency's bots (lowest
  first, bots on an auto frequency last under `auto`), lineup order
  within one; Up/Down follow the list as drawn. The headings show the
  number even for frequencies of 100 and up (the roster hides those as
  `----`; an admin needs them: Claude's call).
- **Spectating: PgUp / PgDn tick a player, Tab views them** (owner:
  Continuum's way). Ticking alone no longer moves the view; it stays on
  the player chosen with Tab (`Game::view_player`) until Tab again.
- **Spectators roam with the movement keys** (owner; nullspace
  `SpectateView::Update`): 30 tiles a second, 2.5 times with afterburner;
  any of them leaves the watched player and roams on from where they are
  (`Game::roam`). Spectating starts free, where we were.

## Zone Admin tree and spectators (owner, 2026-12-03; v0.0.34)

Spec: `docs/superpowers/specs/2026-12-03-zone-admin-tree-design.md`.
Replaces the v0.0.32 page buttons ("Zero bot menus" above).

- **Settings' left-hand list is a folding tree:** `Zone Admin` >
  `General settings`, `Arena settings`, `Bot settings` > `Bots`, `Zero
  bots basing`, `Zero bot solo`, `Zero bot turret`. Folders show the
  roster's arrow shape (`spectate.bm2` frame 0) in our neon green
  (115, 255, 99; owner: not red), pointing down when open, right when
  folded; both start open. Click the arrow to fold / open; Tab / Shift+Tab
  step through every line; Ctrl+Right / Ctrl+Left open / fold the chosen
  folder (Claude's call). Folding away the chosen line chooses the folder.
- **The Settings window is 32 pixels (4 characters) wider** (624) so
  "Zero bots basing" fits the list; everything right of it moved over
  (`settings_screen::WIDER`).
- **Pages** (the right-hand pane, "in the same fashion"): Zone Admin and
  General settings: the zone, and a note (later: arena welcome message,
  menu colours). Arena settings: a note (later: ship settings files from
  the Engineering Bay, spawn spots). Bot settings: players line, Teams,
  Keep arena at, Bring in, Enter at, Deploy all / Recall all. Each bot
  page: its sets, Load / Add to current / Save as set, (turret: Team
  freq), its bots, Deploy / Recall / Add bot / Remove.
- **A page's sets and bots are its own** (owner: Load replaces only that
  page's bots). A bot's behaviour decides its page (ours -> Bots, Base
  Spider/Shark/Terrier/Javelin -> Zero bots basing, Zero solo, Zero
  turret). A set shows on every page it has bots for; Load / Add take
  only that page's part; Save as set saves only that page's bots. The
  Behaviour column cycles within the page. Basing's Add bot: a Base
  Spider in a Spider (Claude's call).
- **Spectators** (ASSS `freqman.c`, `arenaman.c`; nullspace `StatBox`):
  spectating puts a player on `Team:SpectatorFrequency` (default 8025;
  trench.conf 9999); leaving it, on the first empty team of the first
  `Team:DesiredTeams` (default 2), else the emptiest not full
  (`Team:MaxPerTeam`), else the next team after those (`World::
  entry_frequency`). A bot comes back on its menu frequency instead (the
  menu wins). The roster marks spectators with a green "S" (frame 1 of
  `spectate.bm2`), a ticked spectator frame 2. The spectator group's
  header shows `----` like every frequency of 100 and up (owner: correct).

## Housekeeping (owner, 2026-12-03; v0.0.33)

- **Roster PgUp/PgDn repeat while held** (`controls::KeyRepeat`): one
  step on the press, then after 0.5 s about 30 a second (Windows'
  default key repeat; Continuum moves the roster on the key's own repeat,
  KB_NEXTPAGE / KB_PREVPAGE).
- **Frequencies 0-9999** (ASSS `game.c`, `freqman.c`; Continuum):
  - `=123` changes your frequency. Continuum's own checks: "You are
    already on that frequency.", "Not enough energy to change
    frequencies." (full energy needed while playing). ASSS: below
    `Team:MaxFrequency` (default 10000; svs.conf 9999 so 0-9998,
    trench.conf 9998) else "That frequency is not used in this arena.";
    a public team (below `Team:PrivFreqStart`, default 100) holds at most
    `Team:MaxPerTeam`, else "Frequency N is full." In the F1 help.
  - Zone Admin (bot Freq, turret Team freq) and the Workshop: Left/Right
    step through auto, 0-9999; typing digits sets the number (the first
    digit starts a new one), Backspace erases (`bots::set::Freq::step`,
    `type_digit`, `erase`). Bots' `!setfreq` and `?bot freq` already
    took 0-9999.
- **Spectating shows the watched player's view** (`Game::view_ship`):
  ships, the radar and sounds were placed around our own parked ship
  while the map followed the ticked player (owner saw the turret team off
  to the side of an empty view).
- **Nightwasp is ship 9 for bots too.** zero used ship 8 for
  "spectating"; here 8 (0-based) is the Nightwasp, so zero's spectator
  number is 9 (`zero::behavior::SPECTATOR`). `!setship 9` makes a bot a
  Nightwasp, `!setship S` spectates it, a number brings it back (the
  usage reads `!setship [shipNum 1-9|S|previous]`). The Nightwasp flies
  the Spider's tree in zero's basing and turret (gunner) behaviours and
  the solo (Warbird) tree in solo/team; bot menus and `?bot ship` offer
  it. Players: Esc then 9 = Nightwasp, Esc then S = spectate (as before).
- **Fix:** a zone's Nightwasp now takes that zone's `[Spider]` section
  (`World::apply_cfg` uses `ShipSettings::all_from_cfg`); it was using the
  SVS Spider's values in every zone (in Trench Wars: no bounty, so it
  couldn't attach).
- **Continuum client analysis:** `reference\Continuum40-analysis\` on the
  owner's PC (radare2 of the owner's de-obfuscated `Continuum40.exe`:
  strings, functions, disassembly, pseudo-C, `NOTES.md` of facts). Facts
  only (no licence). Ghidra's download is blocked in Claude's workspace;
  radare2 (apt) and angr (pip) work. Game strings aren't referenced by
  plain addresses: tracing them is left for a later session.

## Turf round warps (owner, 2026-12-02)

Before each Trench Wars round: first warp (`warp before start`, 2 s
before): freq 0 to the left safe zone, freq 1 to the right safe zone; the
second warp, as the round starts (the goal sound plays): freq 0 to the
flag room's top-left dome, freq 1 to its top-right dome. In the mode file:
`first warp <freq> = x y` and `start warp <freq> = x y` (tiles;
`World::warp_to_tile`, the ship lands in the tile's middle); frequencies
without a spot go to a start position as before. On `trench.lvl`: safe
zones (285, 482) and (738, 482), domes (486, 256) and (538, 256). With
both teams starting at the flags, rounds are hard fought (a test round
took about 16 minutes of game time).

## Game-mode pictures (owner, 2026-12-02; v0.0.31)

Game modes carry their own screen pictures, as Continuum zones did with
`.lvz` files and a server bot. Owner's choice (approach A): our own
readable **picture pack** format, plus a `.lvz` importer; save in our
format, never write `.lvz`. Map pictures will go to the map editor's
"Extended Graphics" later; the Game Mode Editor will link packs later.
Design: `docs/superpowers/specs/2026-12-02-game-mode-graphics-design.md`.

- A pack is `pack.txt` plus its pictures (`modes::pack`): one line per
  picture, `id picture x_from x y_from y frames_across frames_down
  frame_time layer show_time` (`.lvz` screen references: topleft, centre,
  bottomright, stats, specials, specialsbottom, energy, chat, radar,
  radartext, weapons, weaponsbottom). Pure black is see-through; pictures
  are drawn at their own size in HUD pixels.
- Library: built-in `trench` pack; `library/packs/NAME/` folders and
  `library/packs/NAME.lvz` files (read in on start; map pictures in a
  `.lvz` are left out with a note). A mode names its pack with
  `graphics = NAME`; a crate whose mode needs a missing pack is refused.
- The `energy` anchor is y 23 (Continuum: the timer's top at 27 = E+4 on
  the owner's screenshot); centre-based x uses the middle column rounded
  down. Stats box, specials, chat, radar and weapons anchors measure from
  the top-left until those parts of the screen are matched.
- Trench Wars rules (`Runner::screen_objects`, from the mervbot-trench
  plugin and `cntrtimer.lvz`): the MM:SS holding clock all round (10000+
  digit per column, colon 10060; frozen before the first claim and during
  claims); chevrons left of the timer: yellow (10300) for the holding
  team, blue (10200) for everyone else, red on both sides (10100, 10103)
  while a claim runs, blinking (on the first half of each second) in the
  last 30 s; the 10-second countdown before a round (10040+, 10050+;
  replaces the big yellow number); VICTORY (10500) to the winners, DEFEAT
  (10501) to the rest, 5 s. Spectators get the other team's view (blue
  chevrons, DEFEAT), as the bot gave them (owner: keep). The `.lvz`'s blinking 48-px arrows and
  STARTING SOON are in the pack but the bot never used them.
- Repelled mines: a Trench Wars Shark mine is an EMP bomb, so a repelled
  one bursts on the wall with the thin purple `empburst` ring (as zero's
  client), not the orange bomb explosion (test
  `repelled_emp_mine_bursts_on_the_wall`).

## Menus light up under the mouse (owner, 2026-12-16)

Everything clickable in every menu shows it is ready to be clicked: the
line or button under the mouse gets the dark green band
(`ui::HOVER`, `ui::hover_fill`), as the chosen line already does. Added
to the Game mode builder and Arena Extended graphics editor windows, the
Graphics pack, Sound pack and banner windows, the stats window's tabs and
Zone Admin's rows.

## Arenas list: 15 rows (owner, 2026-12-16)

In a zone of several arenas the Arenas list grows upward to 15 arenas
before it scrolls (`ui::ARENA_ROWS`), and its last row sits clear of the
-= Arenas =- button.

## Base Duel bots in Zone Admin and the Bot set editor (owner, 2026-12-16)

- Zone Admin > Bot settings has its own **Base Duel bots** page (after
  Zero bot turret): Base Duel anchors and rushers only (they no longer
  show on "Bots"); Load lists sets holding them; Add bot adds a Spider
  rusher.
- The Bot set editor has a built-in **Base Duel bots** set (5 v 5: per
  team a Terrier anchor and four Spider rushers, Alpha to Juliet), so
  names and the lineup can be changed from the hangar; a saved copy
  replaces the built-in one.
- The Game mode builder's Bots section names new bots from that set, in
  order.

## Warzone Flagging bots: finding the way inside bases (owner, 2026-12-22)

(How these bots came about, what was tried and what is left:
`docs/WARZONE-BOTS.md`.)

Owner: past the mouth region tiles the bots should use the best pathfinding
we have, Base Duel's, to follow the corridors to the flag room region tiles
(where carriers wait to drop their flags), and to attack enemy bases.
`bots/src/warzone_nav/` (a copy of Base Duel's Marvin graph, search and
steering, so Base Duel bots are unchanged), plus what Redstar needs:

- **Doors** (`gates.rs`, ours; Marvin's bases have none): routes are planned
  with every door that can open counted as open, at a cost for the wait it
  is likely to cause; a door a fixed `DoorMode` keeps shut is a wall. On
  arrival a bot waits two tiles short, facing the door, and goes only when
  it is open with time to get through (a closing door warps a ship out).
- **Shared routes:** a corridor one bot has worked out is reused by its
  teammates, for any goal along it, in either direction.
- **Tight places:** goals are where a ship fits (Redstar's flag room marks
  lie in slots two tiles high); in gaps two tiles wide the push off the
  walls is off while the ship lines up.
- **Moving targets:** the old route is flown until the new one is found.
- **Bases:** each team gets its own base while there are enough; attackers
  in the enemy flag room go for the flags, not the middle of the room.
- Marks: `BM_01`/`FR_01` are a base's mouth and flag room, `BM_02`/`FR_02`
  the next, and so on; both are needed for a base to count.

## Warzone Flagging bots: fighting and teamwork (owner, 2026-12-22)

Owner: attack and defence were "sorely lacking" (a carrier sat on the flags
and never fired); attacking a warzone base is like Base Duel, with complex
behaviour trees for anchoring, attaching, swinging and rushing; after a
successful attack pick up the flags and take the base over or, if
appropriate, carry them back to an established base.

- **Fighting** (`warzone_fight.rs`; how they aim and dodge: next section).
  Every role has a stance: how near an enemy must be to
  be fought, the distance kept, how far the pilot may leave his post.
  Carriers waiting to drop fight too, close to the flags.
- **Where everybody is** (`warzone_nav/survey.rs`): each base's corridor is
  surveyed once; distances are along the corridor, not through walls.
- **Attaching** (`warzone_tree.rs`): attackers, defenders and carriers far
  from the base attach to the teammate furthest along the corridor.
- **Swinging** (our reading, not confirmed by the owner): riders recharge on
  the anchor, then let go so his speed throws them at the enemy.
- **Rushing:** attackers gather at the mouth, regroup 60 tiles short of the
  flag room until they match the defenders (15 s at most), then go together.
- **After a capture** the team decides as one. Not every flag ours: take the
  base over with the upper hand or without a base of our own, else carry the
  flags home. Every flag ours: stay if they drop within 90 s, else all go
  home, so there is one base to hold and not two.
- **Holding every flag** nobody attacks; everyone guards, shared evenly over
  the bases we hold.
- **Defence in depth** (owner, 2026-12-22; `warzone_lines.rs`): only while a
  team, humans included, has every flag needed to win. Pilots without flags
  hold lines in the base's corridor: the smaller half near the entrance, the
  others half way.
- **Making a stand** (owner, 2026-12-23: "they constantly retreated all the
  way back to the flagroom ... they could have held and attempted a stand";
  replaces lines that broke as soon as one enemy got past): a stand every 70
  tiles or so of corridor, just inside a corner where there is one. Given up
  one at a time, when the enemy there is 1.6 times as strong (pilots weighed
  by energy) for 1.5 s, and at the earliest 5 s after the last step. Further
  at once only when nobody is left at the stand (then to where the next
  living are) or most of the enemy is past it (then 90 tiles ahead of them).
  Ground is taken back a stand at a time when winning, three at a time when
  the base is clear.
- **Who slips past** is hunted by one defender (two when there is nobody else
  to fight); a defender who finds himself behind the enemy attacks from there.
- **Rotation:** with three or more at the front, one below 25 % energy waits
  20 tiles behind them until he is at 70 %.
- **No attaching to run:** a defender in the base never attaches to somebody
  further in than his post, and lets go of a teammate who falls back.
- **Raids** (owner, 2026-12-23: "attempt to sneak a few scouts/attackers to our
  base since they should have known that most of our team is currently
  attacking"): with half of the living enemies or more (at least two) in or at
  our base, two or three pilots without flags go for theirs, while there are
  flags there to take. At least two stay, and one for every two attackers.
  First those already outside, then ships that can hide, then whoever has no
  enemy near and can warp out. They don't wait at the mouth for company.
- **Base watch** (owner, 2026-12-23: "a few non-flag carriers should be
  breaking off right away into the entrance and middle of base"; replaces the
  early entrance guards): as soon as any flag is on its way home (carrier in
  the base or within 140 tiles of its mouth) or waited on there, 60 % of the
  pilots without flags, at most four, hold the entrance and the middle. The
  best placed go; riders let go of the carrier at their own post; the others
  go on fetching and attacking as before. With every flag the whole team
  joins in.
- **The lines help each other:** with enemies at the entrance or within 45
  tiles of it, the middle comes up to 25 tiles behind it.
- **The captain** (`warzone_captain.rs`; owner, 2026-12-23: "still not very
  dynamic", with two old Warzone strategy guides as advice). Every attack is
  one of four plays: *rush* (an open door, no time, or some are inside
  already), *wave* (meet 55-85 tiles from the entrance, go in with four or
  after 30 s), *caller* (one sneaks in; at 40 % of the corridor, or once seen
  inside, the others attach to him) and *thief* (the others make a noise at
  the entrance, one cloaked ship goes for the flags without shooting). Plays
  that worked lately are likelier, the last one much less so. All go at once
  when their base has at most half as many guards as there are attackers
  ready, or the enemy is about to win. An attack has failed when
  nobody has been inside for 12 s, or nobody got in within 45 s.
- **Digging in:** attackers inside facing 1.7 times their strength, with
  others on the way, hold a corner 45 tiles back for 9 s and go on together.
- **Getting out:** one or two attackers alone inside against 2.5 times their
  strength or more, with nobody coming, go back to the entrance and wait for
  the others.
- **Greening up:** only where ships start with fewer than 20 greens: up to 25,
  for 20 s at most, before attacking again.
- **What the two guides gave us, and what not** (owner, 2026-12-23: only what
  makes the bots stronger; the authors were veterans, so an even result
  counts for them). In: attack callers, waves, the lone cloaked thief,
  raiding while they attack, warping out, light and heavy guard, flanking
  only while the centre holds, mines ahead of fall-back spots, antiwarp in
  every fought-over base, hitting whoever just attached, base status, calls,
  striking thin bases, getting out when alone. Out: greening after every
  death on arenas that start with 40 greens (tried: 43 % of the flags);
  saving repels, bricks and thors (about 1 green in 230 is a repel here, a
  thor one in 2300; they are used when found); changing ships; wall bombing
  through holes (needs marked spots per map); playing three teams against
  each other (there are two); point scoring at ten-minute marks.
- **Warping out:** attackers and fetchers deep in their own base warp to the
  start (full energy needed: cloak, stealth and antiwarp off first). Flying
  out of a long corridor took over a minute each time.
- **Light guard:** after 15 s without an enemy near, two watch the way in (one
  when three carriers wait there); at once up to four again when one comes.
- **Flanking:** while the centre holds (0.8 of the enemy's strength or more,
  not at the last 90 tiles), up to two respawned defenders come in by the
  entrance, behind the attackers, instead of attaching.
- **Mines:** guards with nothing to do lay mines 14-54 tiles up the corridor,
  ten tiles apart, never behind their post, one always kept back.
- **Greens** (`warzone_greens.rs`): picked up within 14 tiles on the way, and
  within 26 while waiting to attack. **Rockets** to get away with flags in the
  open or catch who does; a decoy for running carriers that can stealth.
- **No herding, no dithering:** one hunter to an enemy who is between the
  front and a returning guard, half the guards at most; the keeper of the
  room and whoever fetches a flag there keep the job; a base is given up only
  after looking lost for 3 s, and taken over only with as many there as the
  enemy.
- **"How is base?"** (also "base status", "who is at base", "status") on team
  chat gets one short answer with attackers, defenders, flags and the stand.
- **Calls on team chat** (`Live::call`): who holds what, enemies at the
  entrance and who should come up, a line lost or clear again, enemies deep
  in the base, a cloaked ship there, going in and with how many, a base taken
  or lost, the last 30 seconds before a win of either side. One call per
  2.5 s, and each kind only every so often.
- **Deployment** (owner, 2026-12-22): Warzone bots all come in on the same
  tick, both teams together, whatever "Bring in" says, so neither side gets
  to the flags first.
- **On a post** a pilot stops, keeps still and looks up the corridor.
- **Guards:** two and one more per enemy near; chosen defenders keep the job.
  Outer guards stand 35 corridor tiles before the room. A second base keeps
  two and one more per enemy. An enemy flag lying in a room we hold, or lost
  on the way, is fetched by the nearest pilot.
- **"Name, attach"** (owner, 2026-12-22) overrides any job; only a pilot with
  flags in hand refuses. He is out of the team's plan and stays on until
  "detach", until either of them dies, or until he has a flag. A full ship, or
  one that can't carry anybody, is said so.
- **Team chat:** orders are answered in plain words on team chat. Attaching
  is only announced when a human asked for it (it happens all the time).

## Warzone Flagging bots: how a pilot thinks (owner, 2026-12-23)

Owner: "a lot more decision making for shooting and bombing"; waiting pilots
should work out bombing angles on approaching attackers and sway instead of
sitting still; a guard let himself be bombed from afar without moving or
firing; and edge cases should be thought of. The team behaviour stays.

- **Forecast** (`warzone_sense.rs`, shared by all bots): every shot in the air
  flown ahead about a second with the game's own rules (`sim::weapon::fly`:
  bounces, blasts, fuses, mines), and every ship: along its corridor if it is
  in one, else coasting. Also who fights whom, and who was shelled by whom.
- **Dodging** (`warzone_dodge.rs`): what a pilot is about to do is flown ahead;
  if it would get him hit, some 25 other moves are flown and the least
  harmful is made. In every role. He notices a shot after 0.06 s (Normal),
  0.03 s (Hard), 0.25 s (Easy). Mines hold him for 6 s at most, then he goes
  with full energy.
- **Fire control** (`warzone_aim.rs`): 40 firing angles, bank shots included,
  against where each enemy will be when the shot arrives, seen or not. Worth:
  damage, kill, flag carrier, chance that he dodges; against the energy it
  costs, which counts for little when full and a lot when low. Never into his
  own blast.
- **Moving:** pilots on a post sway while enemies are about; fights are at a
  gap set by both energies and the numbers on each side; far off they stay
  side on between bombs. Shelled without an answer for 1.5 s: after him when
  strong enough, else out of his sight.
- **Together:** the same target for up to three, the weakest first.
- **Items** (`warzone_items.rs`): repel for what can't be dodged, brick across
  a guarded corridor, decoy when hard pressed, multifire close in, thor for a
  kill.
- **Edge cases:** no waiting for each other when the enemy is about to win; a
  flag nobody can reach is left alone for 90 s; after 3 minutes without a
  change one guard more goes out; attackers who see an enemy through a gap no
  ship fits fly on; no dodging into doors.
- **What a team sees** (`Sight`, 2026-12-23): bots shoot at and chase only
  enemies that a living teammate sees by the game's rules (screen, radar,
  X-radar), and look for the others where they were last seen.
- **Cloak, stealth, X-radar, antiwarp, portals** (`Kit`, owner, 2026-12-23):
  cloak and stealth on the way in and in wait on a post, on above 80 % energy
  and off below 45 %, and not for 20 s after being hit while hidden; carriers
  use stealth only. X-radar stays on where it is free. One able pilot per base
  with enemies in it (and one in the enemy's flag room) keeps antiwarp up.
  Portals are laid in our flag room before leaving and 60-140 corridor tiles
  short of theirs; taken to bring flags home, to help a raided base, or to get
  away when nearly dead.
- **Start area:** none of these but X-radar within 70 tiles of (512, 512). The
  owner calls it an antiwarp area; his map file has no region saying so, so
  the game itself does not enforce it (question open).

## LAN play (owner, 2026-12-23)

Design: `docs/superpowers/specs/2026-12-23-lan-play-design.md` (approved
2026-12-23; branch `LAN-functionality-test`). Decided so far:

- **Each computer decides for its own ship, as in Continuum** (choice A). The
  host relays and runs flags, greens, doors, bricks, modes, scores and bots.
  In the code: `sim::remote::Role` (`Alone`, `Member`, `Host`).
- **The host sends the greens themselves**, not seeds as SubSpace does: seeds
  give everybody the same greens only while all count the same players and
  ticks. **The host judges who touched a flag** from the ships it sees. Two
  players who take one green at the same moment both get it, as in Continuum.
- **The host runs the beacon's bots from his own Zone Admin** (owner,
  2026-12-24), and with `?bot`: everything but Arena settings, while all keep
  playing. Only the host: he who joins his own beacon from Local VS. His game holds
  a copy of the beacon's line-up and sends it back when he changed it
  (`lan::orders`); the beacon keeps what each bot is doing. Bots come and go without
  a chat line, as when playing alone. Saving them with the zone isn't possible in a
  beacon yet; Save as set is.
- Mines, bricks and deaths can't get lost on the way; other shots can, as in
  Continuum.
- **Joining gives an exact copy** of the folders and files the host built the
  zone from, usable in every editor. A player's own different file is never
  touched: **keep both**, the host's beside it with the host's name.
- **Modern encryption**, not Continuum's; the snrrrub papers serve as facts.
- **End goal:** player-run servers, a directory server, and login through an
  off-the-shelf OAuth server and library: the game passes a token valid for a
  few minutes when entering a server. This takes the place of the player's own
  key as identity ("Stats: no central billing server"). *Open again since 2026-12-25:*
  settled the same day, see "Internet play" below.
- Deployment station: "Deploy LAN beacon" and "Currently deployed LAN beacons
  [#]" with "[Shutdown LAN beacon]" and a Yes/No question; beacons are entered
  through Local VS.
- A beacon runs the crate **as it was made**, whether or not it is on Local
  Zones or was ever used. **Every arena keeps running** until the beacon is
  shut down, also when empty.
- **Too much lag moves a player to spectator**, as in the original.

### The player's own zones over LAN (2026-12-24)

Follows the approved design (`docs/superpowers/specs/2026-12-23-lan-play-design.md`).

- **Any crate can be deployed**: those in Storage Depot are listed first, then the
  built-in zones. Every arena of it runs all the time, each on a thread of its own.
- **Joining downloads the zone**: the crate, and for each arena its pack, settings,
  map, mode, picture pack and extended pictures, at the same places as on the host's
  computer. Files the player has already aren't sent. The crate waits in Storage
  Depot. The chat says how many files came and which went beside one of his own.
- **Keep both**: a folder (`conf\pub (Dave)`), or for crates and modes the file. An
  arena pack gets the name too, inside and out, because the game tells packs apart
  by name; so do modes. Whatever named the renamed thing names the new one.
  Arenas keep their names for `?go`. A host's file with the name of something built
  in (an own `svs.conf`, say) goes beside too, or it would change the player's own
  SVS zone.
- `lan-downloads\` remembers what each download wrote. Only a file that is still
  exactly as a download from *the same host* wrote it is ever replaced.
- **Everybody plays the host's own bytes**, never the placed copies.
- **Packs say where they came from below the game folder** (`conf/pub/pub.conf`).
  They used to hold the whole Windows path. Older ones are still read.
- **`?go`, the Arenas list and region arena warps** work in a beacon; the list
  counts who is where, bots included. A name is used once in a whole zone.
- **Base Duel**: the host's computer runs the match; clock, score, pictures and
  stats are told. When it warps somebody, he counts as there at once, and his older
  positions no longer count (`Position::warps`). Otherwise the round would end the
  moment it starts, with everybody seemingly still in the middle. Each computer
  reports damage taken for the stats.
- **Limits**: 64 MB a file, 256 MB and 2,000 files a zone. Only a zone's own folders
  and kinds of file are taken. `.bmp` is allowed in picture packs beside `.png`.
- **A beacon's settings are locked in** (owner, 2026-12-24): the host makes them in
  his crate, and only the bot sets are used live. No `?set`, Arena settings or
  saving bots in a beacon.
- Put off by the owner: moving laggy players to spectator (L19 in the leftovers).

Code: `lan::files` (collect, check), `lan::download`, `lan::place`, `lan::zone` in
`client`; `server::door` (files, the way in), `server::Beacon` (threads).

### Lasting scores in LAN games (2026-12-24)

Approved design: `docs/superpowers/specs/2026-12-24-lan-stats-design.md`. All four
steps are built. **Decided by the owner (2026-12-24):** no security chip, no online time
stamps, no key locked to a Windows account (Linux and Mac releases will come), no moving
seal key. Yes to games comparing notes, and to a copy of the record on every player's
computer: for LAN games only, never online. (Exception, owner, 2026-12-26: pilots'
games may confirm the match results of online zones. LAN records and keys stay at home.)

- **Points, wins and losses come back** when a player returns, for each arena, until
  the host resets them (as ASSS's "reset" interval). Kept every 10 s, when somebody
  leaves and when the beacon ends.
- **[Reset scores]** beside each deployed beacon, and in Storage Depot, "Reset zone
  scores" for zones that aren't running. It asks first; everybody inside is told.
- **Players are known by a secret key** made the first time (`player.key`), proved on
  each connection. The same key twice in a zone: the second plays without a record.
- **Zones and arenas are known by a hidden number** (`number =` in the crate and the
  pack), given when built, or when an older crate is first deployed. An arena built
  anew goes on by its name. Editing a zone changes nothing for returning players.
- **Kept in the Windows user's folder**, `%APPDATA%\Subspace Eternal`: key, player
  name, the server's certificate, and `scores\`. What was in `lan\` beside the game
  is copied there once. So a new version in a new folder goes on with all of it.
  `SSR_DATA_DIR` (developer option) names another place.
- LAN history stays in LAN games (owner): nothing of this goes online.

- **Records** (step 2): for each person and arena, this season and all time. Kills on
  bots count apart from kills on people (owner). Also deaths, best streak, damage,
  shots, hits and kills by weapon, time and kills by ship, flags, games won and lost,
  whom he beat most. Bots have no record. [Reset scores] begins a new season; all time
  goes on.
- **Matches**: a Base Duel match, a turf round, a flag game; in other zones a visit,
  from the first person in to the last one out. Bots stand in its table, marked (b).
  Without a person nothing is kept; nor are visits and unfinished flag games under a
  minute without a kill. A match still open when the host's game is killed is lost,
  the numbers up to the last save are not.
- **Windows**: in a beacon, the "Records" button or `?records`; in the hangar, Data
  Terminal, "Pilot records", for the zones hosted on this computer. Other players are
  told names, never keys.
- The number of hits and the damage come from the computer of the one who was hit.
- **`?stats [forever|game|reset]`** (owner, 2026-12-24: yes, as in ASSS, `stats.c`):
  the host's computer lists your stats in the chat; sent to a player as a private
  message (`/?stats`, `:name:?stats`), his. `reset` is the default. The names, their
  order and what counts are ASSS's (`statcodes.c`, `basicstats.c`): a suicide is also a
  kill and a team kill; times are in seconds. Two lines are ours: kills on bots and
  deaths by bots stand apart. Only numbers above nothing are listed.
  `game` begins anew when a flag game, turf round or Base Duel match ends, and isn't
  kept when the beacon ends. A player's own `?scorereset` begins `reset` anew, as in
  ASSS, but leaves his season in the Records window. Bots, who have no record, are
  counted for as long as they are in. Alone, `?stats` says where stats are kept.

- **Signed by everybody** (step 3, 2026-12-24):
  - Each arena has a **chain** (`scores\<zone>.<n>.chain`): entries that each carry the
    fingerprint of the one before. All totals are added up from it when the book is
    opened; the `.scores` file only says who is who. Entries that were altered are
    marked and don't count.
  - A **page** of what everybody did is written **every ten seconds** while people fight
    (owner, 2026-12-25; he first asked for every tick, and took ten seconds as the
    compromise), and at once when a match begins or ends, when somebody comes in or goes,
    and at the end; every minute when nothing much happens. Each kill has its own line in
    it, with its time.
  - **Who leaves** says so first: his last page is written, he signs it, it goes to the
    disk with the beacon's signature, and his copy has it, before the connection closes
    (0.4 s at most). Only when a computer or the network fails can the last ten seconds be
    missing.
  - **Every player's game compares each page**
    with what it saw itself (deaths, flags, rounds, results, scores, time) and with what
    only it knows (its own deaths and damage). If it agrees it signs; if not it says so
    in the chat. Shots and hits given are the host's word.
  - **Marks** of matches, in the column "Signed": all, some, "-" (nobody but the host),
    ALTERED. The host's own signature counts for nothing.
  - **Witnesses:** `seen\` holds, for each arena one was in, the newest fingerprint and
    what was found wrong; no names, no numbers. On joining, the host must show that the
    record goes on from there; three seconds later the game checks the whole record and
    every signature by itself. **[Check]** does it again and shows what came of it; in
    the hangar it checks all arenas of the zone.
  - A match cut off by a crash is kept as "broken off".
  - A signature is on the newest page and says since which page the player's game has
    agreed with all. They are written after a match, when somebody leaves, at the end and
    every minute.
  - "All" needs a signature under every page of the match, the one with the result
    included, from everybody there but the host. Matches from before there were
    signatures are "-", whatever their file says.
  - One pilot's page says how many of his kills somebody besides the host confirmed.
  - A player whose connection broke takes his own place again after 7 s of silence.
  - The first time, the old `.scores` file is kept as `.scores-before`.
  - Others learn a player's name, a label and a signing key made for that one chain:
    never his own key, nor anything to know him by elsewhere.
  - A game that is killed loses at most the last ten seconds.
Code: `net::player`, `server::book`, `server::records`, `server::room` (`keep`,
`follow_reset`, `write_records`), `client/src/lan/recorder.rs`,
`client/src/records_window.rs`, `arena_builder::manage::give_numbers`, `server::chain`, `client/src/lan/witness.rs`.

- **Recounted, compared and copied** (step 4, 2026-12-25):
  - A page lists **what happened to people one by one**: who killed whom and with what,
    flags, tiles. Every game adds the page up again from that, and compares it kill by
    kill with what it saw. A match in the Records window tells its story. A page that
    doesn't add up doesn't count. Pages of older records have no such list.
  - Deaths that come faster than ships come back (a changed game) are refused by the
    beacon, so nobody can spoil a record with them.
  - **Impossible numbers** are marked **ODD** (that is no sign that anybody altered them): more time than passed, more kills by weapon
    or ship than kills, a streak longer than all kills, dying faster than ships come back.
  - **Notes.** The beacon has a key of its own for each chain (`<zone>.<n>.key`, named in
    the chain) and signs how far its record goes, only for what is safely on the disk
    (a power cut must not make a liar of an honest host). Players' games keep the newest
    such note of each arena (`seen\notes.txt`, 500 at most) and pass them on to everybody
    in any beacon they are in. A beacon whose record goes less far, or differs, is found
    out also by one who never was there. Notes hold fingerprints only, no names. (Still,
    somebody who collected them could tell that two players were in the same beacon.)
  - **Copies.** Each player's game keeps the whole record of the arenas it was in
    (`copies\`, 500 MB at most, the oldest go first). [Check] names the matches the host's
    record lacks. If a copy has more matches than the host would lose, his game offers it
    to him: a line in his chat, and **[Put back records]** under "Currently deployed LAN
    beacons" (owner, 2026-12-25: a host who lost his files can restore them from a player
    he trusts). After his Yes it is sent, checked (chain, signatures, and the beacon's own
    signature under it) and used **the next time he deploys the zone**; what was there is
    kept beside it (`.before-<time>`). The record itself says that a copy was put back,
    and everybody who remembers the other one is told so once, instead of an accusation.
    It counts how often that was done (`era`): what somebody knew before then is excused,
    what he learned since is not. If the host's record has more in it by then, it stays.
  - Without the beacon's old key (lost with the folder) nobody can prove that a copy is
    real; he is told so and asked whether he trusts the player.
  - Copies of the same zone hosted by somebody else are never offered. If only the host's
    name is the same (he has a new computer), the player is asked: `?givecopy`.
  - **Everybody can look at his copies** (owner, 2026-12-25): Data Terminal, "Pilot
    records", lists them below the zones hosted here ("your copy from Dave"), with every
    pilot, match and arena up to when he left. In the beacon itself the Records window
    shows the living record of every pilot to everybody, by arena or all together, anew
    every second.
  - Limits: a match nobody else was in, everybody working together, or a changed game
    program feeding false events while playing.
  - **Details only while playing, results afterwards** (owner, 2026-12-25). An entry of
    **totals** says what the pages since the last one come to: written when somebody
    leaves, after each match, at the end, and when somebody comes (once a minute at most).
    Every player's game counts it again from the pages and signs it. When the beacon has
    closed (after a crash: when the zone is deployed again) the pages it stands for go from
    the host's file; when a player leaves, from his copy. What stays: everybody's totals,
    **every match's final table** (owner), who signed, and an 8-byte print of each entry
    left out, so that whoever remembers one still finds it. The kill-by-kill story of a
    match is shown until then only.
  - The chain holds without the pages: totals name the fingerprint of the entry before
    their first page. Pages in which something was altered are never left out.
  - Nothing is left out if the file would then say anything else: every match, mark and
    confirmed kill is compared first. So pages that somebody signed whose signature under
    the totals is missing (his computer was cut off) stay, and so does what was signed
    in builds before there were totals.
  - Only a signature right under the totals confirms them; one under a later page doesn't.
  - Totals nobody but the host signed count as confirmed by nobody, whatever was signed
    before. If a player's game was cut off, it still has its own details, and next time
    compares them with the host's totals and matches.
  - Size, measured (`an_ordinary_hour`: five people, ten kills a minute, a match every
    eight minutes): some 300 KB an hour while playing, 42 KB left of it: some 15 MB a year at
    an hour a day.
Code also: `client/src/lan/notes.rs`, `client/src/lan/copies.rs`, `server/src/chain/sum.rs`.
Protocol 11.

## Internet play (owner, 2026-12-25)

Design: `docs/superpowers/specs/2026-12-25-internet-play-design.md` (approved 2026-12-25;
branch `internet-multiplayer`). Decided:

- **The game must outlive everybody involved.** Anybody can put up a new directory or pilot
  database; zones point to the directory's address, and it names the database.
- **Three programs:** the game (Export beacon writes a public beacon file), **Zone Host** and
  **Directory Database Host**: real programs with the game's look, no hangar. Zone Host can make a
  headless version for a VPS and control it from the owner's PC.
- **Directory Database Host is one program with two switches:** the list of zones, and the pilot database.
- **Accounts:** name, password and optional email over a key the player needn't know about. Zones
  never see the password. Recovery codes by email are sent by Directory Database Host; 12 words are only an
  extra (the owner: they feel like blockchain).
- **The name book is copied by every zone,** so names survive the loss of the database.
- **Stats, last zone and last seen are public** (`?find`, `?usage`), and offered to websites.
- **Who may change bots live** is set per arena: owner and sysops (default), moderators, chosen
  pilots or everyone.
- The classic network commands come back wherever they make sense.

**Built (step 1, 2026-12-25): Zone Host.** Details that were decided while building:

- A beacon carries each arena's starting bots written out, not the name of a set. What the owner
  changes in Zone Host is kept beside the zone and wins over a newer beacon; what he didn't
  change follows the beacon.
- Until there are accounts, **an owner is made in Zone Host** ([Make owner] beside his name) and
  known by his online key. A public zone may have several.
- "Everyone" begins with all sets allowed and 20 bots at most; the owner takes out what he
  doesn't want. Moderators and chosen pilots come with accounts (step 2) and staff (step 6).
- Players take bots away one by one or all at once: a bot doesn't know which set it came from.
- A port in use: Zone Host takes the next free one and says so.

Code: `zones::{beacon,hosted,rights}`, `net::control`, `server::control`, `client::lan::{export,
bots_window}`, `zonehost::{app,screens}`.

**"Address players use"** (owner, 2026-12-25; to build in step 2): a field in Zone Host, empty by
default. Any IP address or name, with a port, may stand there: a relay (playit.gg or another), an
own domain, a VPS that passes traffic on. The directory connects to it, checks by the zone's
fingerprint that the same zone answers, and lists it instead of the address the zone's messages
come from. That one is then shown to nobody. If the check fails, the zone isn't listed and Zone
Host says why; the home address is never listed in its place.

**Built (step 2a, 2026-12-25): the list of zones.** Decided while building:

- Directory messages have a number of their own, so that lists go on working between versions;
  zones of another version are shown grey.
- A zone in the same home as the directory is listed as "where you found the directory", with its
  port. Home addresses are told only to games in that home. The directory can't test such a zone
  from outside, and Zone Host says so.
- A directory that runs behind a relay sees everybody come from its own computer: its zones must
  all give an "Address players use".
- Port 7700. A directory is remembered by its key; if another answers at the address the game asks
  before using it.
- Online Zones is in the hangar only. Pings are measured by the player's game, so the zones it lists
  see his address, as in the original.

Code: `net::directory`, `server::listing`, `directory::list`, `directoryhost::app`,
`client::lan::online`, `look::panel`.

### Playing over a distance (owner, 2026-12-25)

- **Far ships are told less often**, as in the original (ASSS `core/game.c`): every position to
  players within the sum of their screen's width and height, further off by chance (the further
  the rarer), beyond `Net:PositionExtraPixels` (8000) not at all. Who rides on a ship always
  hears of it. A ship not heard of for 2 seconds is gone until it is (nullspace
  `kPlayerTimeout`), instead of flying on without its pilot; teammates can still attach to it
  (`Player::unheard`). Owner: yes.
- **Shots go to those near**, as in the original: bullets within `Net:BulletPixels` (1500), other
  weapons within `Net:WeaponPixels` (2000); mines and thors to everybody. Who watches or rides on
  the shooter hears all. Unlike there, a screen too big for these numbers still gets every shot on
  it. Owner: yes. (`wire::reach`, `Room::hears_shot`)
- **A lost shot is sent again**, unlike the original, where it never comes. Owner: no to the
  original's way. Each shot travels by itself (`Link::send_alone`): a lost one comes about one
  round trip late and holds up nothing else. Mines stay reliable, as there.
- **A zone gets every arena ready when it starts** (`Runner::prepare`): the first bots used to
  stop their arena for up to half a second.
- **Zone Host shows each player's ping and loss**, and writes them down once a minute.

### A fast lane, and deaths that show their shot (owner, 2027-01-02)

Design and numbers: `docs/superpowers/specs/2027-01-02-network-and-original-warps-design.md`. Network version 28: all programs together.

- **Files and copies of the records have a stream of their own**, behind everything else (`Link::send_bulk`). Before, a death could wait five seconds behind them.
- **All bots' positions of a moment go in one message.** Positions that couldn't leave in time are dropped for newer ones.
- **A ship's energy and items go only to those who may see them** (`SeeEnergy`; who watches the game sees all, as before).
- **A death names the shot that did it.** The player's game ends its own copy of that shot on the ship. Only the picture: damage and deaths are decided as before.

**Killer Wasp and Sniper 1996 keep their own physics** (owner, 2027-01-02). What brings the game in line with the original asks `World::as_original`; only the network is for all.

### Pilot accounts (owner, 2026-12-25)

Design with the attacks and the rules:
`docs/superpowers/specs/2026-12-25-pilot-accounts-design.md`. The one rule: with the password
everything counts at once; without it everything takes 7 days, the pilot is warned, and his password
stops it. Twelve optional words stand above the password.

- Players without an account get `^` before the name and no staff powers, as in the original (ASSS
  `core/billing_ssc.c`, `core/capman.c`). Owner: yes. A zone may keep them out.
- Unlike the original, `?password` and `?login` open the window "Your pilot": a password is never
  typed in the chat line. Owner: yes.
- Libraries: `opaque-ke` 4 (the password is proved, never sent; an early release was audited for
  WhatsApp, version 4 not as far as we know), `argon2`, `bip39`, `lettre` (mail). All MIT or
  Apache-2.0.

Code: `accounts::{book,lock,login,desk,pilot}`, `server::pilots`, `client::lan::pilots`.

**Built (step 3, 2026-12-25): the server version.** Decided while building (plan:
`docs/superpowers/plans/2026-12-25-internet-step3-headless.md`):

- **One program without a window**, `subspace-eternal-server` (crate `headless`), runs a zone or a
  directory: whatever its folder holds. Linux: one static file (musl); Windows: an ordinary `.exe`.
  Zone Host and Directory Database Host bring both along in `server files`.
- **What is uploaded is taken in once.** Records, settings and keys on the server win over every later
  upload; a newer folder only brings program and beacon (a directory's also its settings).
- **A zone is in one place.** Making the folder ends it at home and marks it (`away.txt`). Bringing it
  home: the server lets go only when the owner has everything; if he doesn't come within ten minutes
  the zone runs on there. What was replaced lies in `old zones`, nothing is deleted.
- **A server needs nobody** (owner, 2026-12-25): it runs with the settings its folder was made with.
  Controlling it from Zone Host is an extra. When a folder is made again Zone Host asks whose settings
  count, those on the PC or on the server; records and owners made there stay either way.
- If the zone ran at home as well since it went away, Zone Host asks whose records count when it makes
  the next folder; the others are put aside on the server.
- The port of a zone on a server is changed at home, before the folder is made: firewalls know the
  old one. On a server a port in use is an error, never another port.
- `status.txt` beside the program says how it is, with a sign of life each minute.
- The owner's key never leaves his PC; the server knows only its public half. The zone's certificate is
  known from the folder, so no other server can pass for it.
- Name, description and number of players count from the zone's next start ([Start it again]).
- Survives a restart of the computer: systemd or cron on Linux, a scheduled task on Windows.
- Programs aren't replaced from afar; the versions' numbers are told when they don't fit.
- "Chosen pilots" are known by their account, not by their name, and never go into a beacon.

Code: `zones::{away,home,hosted}`, `headless`, `net::control`, `server::control` (`Grounds`),
`zonehost::app::far`.

### Nobody has power over the pilots (owner, 2026-12-27)

A directory's owner may start it and set technical things, "nothing else". Kicks and bans belong to each zone. (On the old
billing server operators shut people out of every zone, and all is lost if it goes offline.) A changed program can't be
prevented, so cheating has to be useless.

Built:
- **Pilot code** (`lock::make_code`, e.g. K7QF-29XM): 40 bits by chance, mixed into the password; asked for on a new
  computer only, shown on "Your pilot". With it a database's files are no use for guessing passwords.
- [Hide] is gone from Directory Database Host.
- **Directories as equals** (owner's idea, 2026-12-27; next section).


### Kick and ban (owner, 2026-12-27)

In Zone Host, page Players (also from far away, by the control link): [Kick...], a reason he is told, and how long: only now, 10 minutes to 30 days, or
for good; "Kept out" with [Let in again]; "Left lately" with [Keep out...] for who is gone already. For this zone only. Words as in ASSS's
`auth_ban.c`. A pilot is kept out on all his computers; so is his computer with any other pilot, and from his home (internet addresses only)
everybody without an account or with a pilot newer than the ban. Owners can't be kicked. (`server::bans`)

**While playing** (owner, 2026-12-27: as ASSS): an owner sends `?kick [-s SECONDS | -m MINUTES | SECONDS] [message]` to a player (`/?kick -m 5 spam`
to the ticked one, `:name:?kick`), `?listkick` lists, `?delkick NUMBER` (or `?liftkick`) lets in again; ASSS's words. Ours, not ASSS's: the list
has a number and the name where ASSS has the machine id, and it is the same list as in Zone Host. Who isn't an owner gets no answer, as there.

### Words in messages and macros (owner, 2026-12-27)

`%tickname %selfname %squad %freq %bounty %flags %energy %killer %killed %coord %area %red %redname %redbounty %redflags` are put in as a line is sent,
typed or by a macro, as in Continuum (`client/src/message_words.rs`). Commands with passwords stay as typed. `%area` has Continuum's 25 names; that the
map is cut into 5 x 5 equal parts, and that `%red` means the nearest *enemy* carrier our radar shows, is our reading.

### Squads (owner, 2026-12-26 and 27; step 4b)

Commands and words as in the original's billing servers; `?squad...` in F1. `#text` to one's squad, `:#name:text` to any squad (as in the
original); shown as `(#Aces)(Dave)>text`. In the Chats window as a line of its own, and in the F2 box's Squad column.

- **Nobody runs them but their owners.** Everything is a signed step in the story of the pilot who does it (`accounts::squads`), so squads are at
  every directory the pilots are at, and each works out alone who is in which.
- **The password is kept nowhere.** It opens a key, and joining is signed with that key. Like any password that others can check without asking
  somebody, a weak one can be guessed by a computer that has the pilots: whoever does is in the squad until he is kicked, no more.
- A kicked pilot can come back with today's password. Once the password is changed after that, he needs the new one, even if he was let in
  in between. The others needn't type it.
- A command goes to one directory. So that a zone at another one knows of it even if the two aren't linked, each game tells all of the
  player's own directories about its own pilots (`lan::pilots::bring`; 2026-12-28).
- A squad lasts as long as its owner is in it: he gives it away (`?squadgrant`) or dissolves it. Alone in it, `?squadleave` does. Its name is free
  then.
- Two groups of directories meet, each with an "Aces": the one known later is shown as `Aces~2`, as with pilots.
- What a squad writes is locked by the writer's game, each line with a key of its own, for the computers of all members that are online
  (`talk::Said`). So nobody else reads it, from the first line after somebody left or was kicked, and no directory ever does. Who is in the
  squad the game sees in the pilots' own stories, not from the directory (`Line::who_reads`).

### A directory for a Linux server, by itself (owner, 2026-12-28)

Each server has a folder of its own: what is copied over the folder of another kind (a directory over a PFRS) isn't used, and that is said (2027-01-01).
A download of one `.tar.gz` (CI artifact `subspace-eternal-linux-directory-server`): the server program, `start.sh`, `stop.sh`, `START HERE.txt`. No
Directory Database Host is needed: `sh start.sh` asks once for a name and for another directory's address (or none), makes the directory with a key
of its own there, and starts it (systemd, else cron). `status.txt` says how many zones, games and pilots there are, and how it is with the other
directories. Newer versions are unpacked over it. It doesn't send recovery emails.
At rest it needs about 0.15 % of one core and 11 MB: with nobody connected it looks ten times a second instead of fifty, and what a window
would show is only put together when somebody looks (Directory Database Host too).

### Records of all zones (owner, 2026-12-26 and 27; step 4c)

`?stats all` (also to a player), [All zones] on a pilot's page in the Records window, and in the hangar Data Terminal, "Pilot records", "Your
pilots, online". Code: `accounts::results`, `server::results`, `client::world_records`. Every directory has all of it; none decides anything.

- **Sums.** Each zone signs what a pilot did in each arena (this season, all time, points); the newest counts. It offers what changed when he
  goes, every five minutes while he is there, and all of it to a directory that is new. A zone can only tell of pilots whose own computer said
  "I was in this zone" (signed, once for each zone).
- **Matches.** When a Base Duel match, turf round or flag game ends, the zone signs the final table and shows it to every game that is there. Each
  pilot's game compares it by itself with what it saw (pages of the zone's record, as in LAN beacons) and tells its *directory* yes or no. So the zone
  can't hide a no. Without anybody's word a match isn't kept. "9 of 10": so many pilots' games confirmed it; "3 yes 2 NO" in red: some denied it.
- **Never added up over zones:** an owner may write what he likes about his own.
- Kept: the newest 1,000 matches of each zone (64 MB of all zones), 64 arenas of a pilot. Each pilot's game keeps his last 200 matches with its
  word on them, and brings back what a directory lacks; so matches count that were played while no directory could be reached.
- Limits: an owner with pilots of his own in a match can still confirm himself. A changed game can deny what is true: hence the numbers, not a verdict.
- LAN records and keys still never go online. Visits aren't told to directories.

### Directories as equals (owner, 2026-12-27)

Full text, with what can go wrong and what is done about it:
`docs/superpowers/specs/2026-12-27-equal-directories-design.md`. It replaces main one and backups, [Accept], and the one
official set of pilots (`2026-12-26-keepers-design.md` is history).

- All directories that know each other have the same pilots, both ways. None is the main one, nobody accepts anybody. One
  address typed at one of the two is enough. Private groups are allowed.
- **A pilot is a story** (`accounts::story`): his signed steps, each naming the one before. Whether a step counts depends on
  the story alone, so every program comes to the same end in any order: twelve words before password before computer.
  What is known for 7 days is never undone.
- `accounts::people` keeps pilots in one growing file; `accounts::swap` compares two of them (256 sums, then what differs).
- **Who keeps what** (owner, 2026-12-28; before, every game and zone was a whole copy):

  | | keeps |
  |---|---|
  | game | its own pilots only, and what passwords of their group are proven with (`lodges.bin`); nothing about others |
  | zone | who everybody is: name, public keys, squad, time played; no locked keys |
  | directory | all, with each pilot's key, locked with his password and pilot code |

  Passwords, pilot codes and the 12 words are nowhere but with the player. A directory gives a locked key only to other directories and to
  whoever proves the password.
- **Names:** each directory stays with the pilot it knew first; the other is `Dave~2` there and may take a new name
  (`Rename`). Passwords are proven under a pilot's *first* name, so a new name changes nothing about them.
- **A directory that was replaced has no say** (owner, 2026-12-28). Where names meet, those of the group of the directory asked go first, also in
  its zones. A game brings its own pilots to a directory that doesn't know their group, so an old pilot goes on there. (12 words, and new
  passwords without the old one, count there after a week, as anywhere they are heard of for the first time.) At a directory linked with
  no other, a left-over pilot who never came himself keeps nobody from his name. The price: after a directory is replaced, somebody else can
  take a name before its old owner comes back; he then keeps his pilot as `Dave~2`. Linking the new one with the old one, or making it
  from a copy, avoids that.
- **Work:** a new name costs 10 to 30 seconds of a computer (`lock::work`), which all check. For pilots of older builds their
  directory does it in the background.
- **Email recovery** needs the word of the two directories the pilot named, if he knew two.
- Chats, whereabouts and letters go between directories (`accounts::far`): signed, numbered, passed on once.
- A folder of the build before is taken over at the first start and kept as `pilots-before`. No way back.
- A server without a window: `directories.txt` beside its settings, one address a line; "remove ADDRESS" takes one away.

### One network of directories (owner, 2026-12-28; built 2026-12-29)

Full text: `docs/superpowers/specs/2026-12-28-directory-cluster-design.md`. In short:

- One leads (it gives out names), all others copy it and each other, in the order they came. Gone for 15 minutes: the next one
  stands in (gives out names; the line stays). Back within 7 days: it leads again. Gone for 7 days: the next one leads for good, and the old one
  comes back at the end. Nobody votes, and nobody can be asked for a favour (`accounts::network`, `desk::cluster`).
- Who leads signs a short sum of all pilots every minute. Two that contradict each other are proof, and that directory is dropped by every
  other one for itself (`desk::watch`). Leaving things out for 10 minutes counts as being gone.
- Zones and games learn all directories that can be reached from outside from the one they know; nobody types more than one address. One gone
  for 7 days is replaced in the zone's settings (`server::listing`).
- The real network begins empty, with a new genesis: no program brings anything along from test networks (owner, 2026-12-29; L52).
- Dated copies in the folder `copies` (`directory::copies`). No message can make a directory delete pilots.
- Every pilot gets a pilot code (`Account::get_code`).
- No owner of a directory reads any chat. Channels are locked with their name by the game, and directories only know a mark of it
  (`far::tag`); a name that is easy to guess can be guessed. An owner still sees who writes to whom and when, and he could keep it from
  a game that somebody was just kicked from a squad.
- Test networks only: throw away, who leads, the waiting times, and playing dead ([Power cut], [Gone for good], [Catastrophe...]). These can be
  pressed at any directory of the line; the order goes to the one that leads (`cluster::Order`).

### One pilot database, and tickets (owner, 2026-12-31; branch `oath-networking`)

Design: `docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`, approved by the owner. It takes the place of "Directories as equals" and "One network of
directories", step by step. Being decentralized had become too complicated, and players lost their codes: some trust in one place is needed, but whoever runs it gets as little
power as can be managed.

- **Seven steps:** 1 the database as a program of its own, and tickets (**built**, this branch); 2 recovery by email at once, no codes, no 12 words, no 7 days; 3 the locked safety copy; 4 the directory
  as a small program, the network of directories taken out; 5 chats that stay until 30 quiet days, `auto-backup`; 6 records without a limit, [Back up my statistics...]; 7 noticing banned players.
- **Pilot Database** (`crates/pilothost`, port 7701; on a Linux server `--new-database`) is the same `Desk` as before in the `directory` crate with `zones = no`. No directory can link to it. Its window and its log
  name nobody, and nothing in it changes a pilot.
- **Tickets** (`accounts::ticket`): a JWT signed with Ed25519, for one pilot, computer and zone, 5 minutes, used once. `jsonwebtoken` runs on `ring`; what the header says chooses nothing.
- **The door** (`server::gate`): the first database a zone meets is remembered; another one only if the owner clicks [Take the new one]. Times are the database's. Once in, the same connection goes to other
  arenas without a ticket. (While the database is away: see below, "No key on a computer".)
- **Several directories:** the zone says which database it means (its key), and the game asks all the player's directories at once, and the address where that database was last. One that is off, or has
  pilots of its own, keeps nobody out. A zone that asks for tickets never stops asking because of a directory without them.
- **Clocks:** the zone counts on from what the database said, not by its own clock, and asks again every minute.
- **A lost password (step 2, built 2027-01-01):** an email address is linked with a code; a code from it sets a new password at once (`Deed::Reset`, signed by the new password, the computer and the
  database). No pilot codes, no 12 words, no waiting anywhere. Who only has the password can neither change the address (a code goes to the old one, too, except on the computer first in the list) nor take a
  computer off that is longer in the list than his. In the database nothing that is there gives way to another end of a story, and a zone takes a story only if the ticket says it is that one.
- **The sender of the emails is part of the database** (the `lettre` library): the database's owner enters a mail account, Gmail for example. A mail server of our own at home would end up in everybody's spam.
- **No safety by linking a second database** (owner, 2027-01-01: fine): a backup for a catastrophe is a project of its own (step 3).
- **Nothing holds up an arena** (owner, 2027-01-01: "absolutely cannot have any slight hitches"): who comes in is looked at by a thread of its own (`door::receive`), bans and the door's file are written
  beside the game, the records are shown and saved from a copy, and what a game sends goes on to the others within about 1 ms instead of at the next tick, as in the original's servers. Measured with
  `cargo test --release -p server a_big_fight -- --ignored --nocapture` (`MANY=120`). Anything new in a room's tick: no disk, no signatures, nothing that grows with all pilots ever known.
- **Called Pilot Flight Reporting System, PFRS** (owner, 2027-01-01; program `subspace-eternal-pfrs`). "Pilot database" in older parts of this document and in comments means it.
- **No key on a computer** (owner, 2027-01-01: one that "can be copied to another computer ... seems like a recipe for disaster"; design: `docs/superpowers/specs/2027-01-01-login-and-names-design.md`). The
  password opens the master key, from that comes the pilot's *hand*, which signs for him, in memory only (`accounts::pilot::seat`). Beside it the PFRS gives a token (`accounts::desk::sessions`): a hand
  without one gets nothing there, and a story handed over by anybody changes nothing about a pilot who is known. So the PFRS's owner still can't sign for anybody.
- **Stay logged in**, a box, off by default: a secret that is replaced with every use. Shown twice, it is over, with everybody who came in by it.
- **Another password, or [Log out everywhere],** ends all other logins. Nobody is thrown out of a zone for it (owner).
- **While the PFRS is away** nobody can be confirmed: they come in as `^Name`, also where the owner lets nobody in without an account (owner: "nobody with a real name can still go in" otherwise). Who is in
  stays. The memory of 30 days is gone, and so is the list of computers.
- **Names:** the first start asks for one; the plate at the top of the hangar, left of its middle, shows it and how it stands. Like a profile menu: everything about the pilot is behind it, and no login window opens by itself at the start, also not for who was logged out everywhere (owner, 2027-01-01). Its window is small and in the middle of the screen. Where a zone asks for the password the small login window comes up alone, and the right password leads straight into that zone (owner, 2027-01-01). LAN games have a name of their own, and keys and scores of their own as before.
- **Players see no addresses but those they type** (owner, 2027-01-01: "all they should be inputting and know of, is the directory server IP address ... If they happen to have been given a zone's IP address
  directly ..., then of course they can input that, and be shown that"). The PFRS is shown by the name its owner gave it (default "PFRS"), a directory by its name; an error about an address nobody typed doesn't say
  that address. The pilot window looks for the PFRS by itself every 10 seconds and says on the page how it is: no pop-up, no button for it (owner).
- **The games keep nothing any more from which a lost PFRS could be made again:** its backup (step 3) matters more than before.
- **Directories with pilots of their own** give no tickets and work as before, until step 4.
- Decided on the way: email address optional, with his red warning; no address and a forgotten password means the pilot is lost. Names of unused pilots becoming free again: put off. Zone files stay scrambled;
  a live statistics website is a later project.

### Progress bars (owner, 2026-12-27)

What takes longer than a few seconds shows the bar of the Base Duel map scan: making a pilot or taking a new name, a
directory catching up, older pilots made ready, a zone's download, a beacon fetched or sent, a zone brought home.
The bar for a new name shows how probable it was to be done by now, as that work is luck: it always moves, and may end early.

### Light hosts (owner, 2026-12-27)

Directory Database Host and Zone Host are "to be as lightweight as possible": their stars stand still, and the window is drawn
once a second until somebody touches it (`look::panel::run`).

### Files nobody can read with an editor (owner, 2026-12-26)

`net::veil`: AES-256-GCM with a key in the program (against looking and changing by hand, not against a programmer), or
with a pilot's own key (chats). All files of game, zone and directory but: logs, which pilot was flown last, the zone's own
network certificate, and what players edit (maps, ship settings, arena packs, bots, graphics). Old plain files are read, and
written the new way next time; older builds can't read them then.

### Chats between zones (owner, 2026-12-26; step 4a)

Design: `docs/superpowers/specs/2026-12-26-records-and-commands-design.md`. Test:
`docs/CHATS-TEST-GUIDE.md`.

- **The Chats window** (owner's sketch): the button right of "Game mode details"; from the right
  edge, under the numbers and above the radar, slightly see-through. Items at the edge stay on top.
  The zone's own chat is as it was. `client::chats::{store, window}`.
- **Private messages** go from game to game over the pilot database, which can't read them: locked for
  each computer of the reader (`accounts::talk::seal`), signed inside by the writer's. They wait there
  until each computer has them. The writer's game keeps every message and asks what became of it
  (`Up::Fates`); what a database doesn't know is sent again, so they survive its loss.
  Kept on the players' computers until deleted (owner). Never in a log.
- `/` and `:name:` between pilots take this way. To bots and guests, in LAN games and for commands
  (`/?stats`) the zone's way, as before.
- **Where somebody is** counts only if his own game and the zone both say so.
- **`?usage`** adds up stays in zones. The zone signs each and keeps them all (`server::played`,
  `pilots/played.bin`): a new database gets them again. They count only for zones the pilot's own game
  named; time in two zones at once counts once.
- `?cheater TEXT` goes to the owners in all arenas and into the zone's log. `?getnews` tells the "News"
  line of Zone Host.
- Names that nobody uses never become free (owner).
- Not from Halloy or HexChat: only looked at, no code taken.

## Walls as solid as they look (owner, 2026-12-28; branch `tileset-angle-collision`)

**A deliberate departure from Continuum**, approved by the owner: there a wall tile
stops ships with its whole 16 x 16 square, so pilots catch on the black, see-through
half of slanted tiles. Here walls are as solid as they look, on every map, old or new.
Spec: `docs/superpowers/specs/2026-12-28-tileset-angle-collision-design.md`.

- **Shape** (`sim::bmp`, `sim::walls`): pixel by pixel from the map's own tileset, else
  the built-in one; never from a player's own graphics, so everybody in a game has the
  same walls. Pure black is open. Tiles 1-161 only: doors, bricks, asteroids, stations
  and the special tiles stay whole squares.
- **Completely black wall tiles are whole solid squares** (owner): they are meant as
  invisible walls.
- **Ships are round** against walls (circle of the ship's `Radius`, 14 if unset). On
  straight walls everything is as in Continuum to the last unit (tested side by side).
- **Bounce** on the slope itself, with `BounceFactor`'s loss. Slopes under about 8
  degrees and bumps of up to 2 px count as straight. A ship flying along a wall is
  nudged over such a bump instead of stopping.
- **Shots** pass the black part, hit the picture and bounce on its slope. They fly in
  steps of half a pixel by such walls, so they can't skip a thin line.
- **Black no ship fits into is solid**, for shots too: chain-link holes, insides of
  letters, sharp inner corners, gaps in a thin wall. Counted with the smallest ship of
  the arena's settings (at most 15 px, and 7 for 8: a ship exactly as wide as a corridor
  can't be told to fit or not).
- **Sealed stays sealed**: where open black would join two places Continuum keeps
  apart, or lead more than 40 px beyond where a ship could be, the walls responsible
  are met exactly as in Continuum (square ship, square tile).
- **Bots** still plan and look around whole squares; their ships and shots follow the
  new rules like everybody's.
- **Hostile maps** (they come from LAN hosts): the work is counted and given up at a
  limit twice what the biggest real map needs; such a map has Continuum's squares. So
  has one whose tileset picture is of a kind `sim::bmp` can't read.
- Bricks and flags dropped by a ship over the open part of a wall tile go on the
  nearest empty tile.
- Worked out when a world is made (`TileMap::fit_walls`, 0.1-0.5 s, the most crowded
  maps 1-3 s) and again if the smallest ship changes. The last four are kept, shared by
  host, player and bots, and for entering the same zone again. A map made in code, or
  `TileMap::with_square_walls`, has Continuum's rules unchanged.
- Session log: a `walls:` line per game. Developer option `SSR_SHOW_WALLS=1` tints what
  is solid, red where kept square. `cargo run --release -p sim --example wall_survey --
  *.lvl` checks maps for leaks; `--picture` draws one.
- Network version 12 on `main`, because all games in a beacon must share these rules; 20
  since it met `internet-multiplayer` (2026-12-28). Directories don't care about it.

## Killer Wasp (owner, 2026-12-29; branch `possible-game-mode-killer-wasp`)

Design: `docs/superpowers/specs/2026-12-29-killer-wasp-design.md` (approved 2026-12-29; step 1, playable alone, built 2026-12-30). A top-down take on Killer Queen Black:
kill the queen three times, fill 12 cargo bays, or bring the freighter over your finish line.

- His decisions: a blocker heats up for 4.6 seconds and explodes, but is saved and becomes the pusher if the pusher is killed; the shield takes 4 hits
  from the front and goes with a weapon; the queen's Ctrl is a short deadly dash; the sword is a laser blade on a mount on top of the hull;
  Nightwasp queen, Spider workers, armoured Lancaster warriors; neon orange against neon light blue; `.startkw`.
- His region names: `freighter track`, `freq0 finish line` (gives freq 0 the win), `freq0_cb_01` to `_12`, the same for freq 1.
- 5 against 5 (owner, 2026-12-29). `.startkw` opens a window where everybody clicks his role; when all have picked, heavy guitar and a sword clang,
  the window fades, everybody waits in his hive behind closed doors for the countdown, then the doors open.
- No tunnels: workers are in the open, everybody can go and fight anywhere (owner).
- In the code: `crates/sim/src/duty.rs` (a mode takes ships in hand: hold, change in place, protect, dash, mace, sword, shield; nothing of it runs in
  other modes), `crates/modes/src/wasp/` (map scan, cargo, stations, freighter, match), `crates/client/src/wasp/` (pictures, role window, bar on top,
  sounds). Map, settings and sounds are made by `scripts/make_wasp_map.py`, `scripts/make_wasp_opl_sounds.py` and `scripts/make_round_start_opl.py`.
- After his first test (2026-12-30): molasses instead of gravity pits, wide ways into the hive, bays with only a back wall, a pod in the enemy's bay
  counts for them, laser as a beam to the next wall. All in section 12 of the design.
- **Any map** (owner, 2026-12-30: "we want to allow all sorts of maps to be created"): every picture of the mode is put where the map's regions are, at their
  size and shape, never at fixed places or for one map only. Areas (finish lines, cargo fields) are made of pieces for middle, edge and corner, molasses
  of drifting puffs of gas (owner: cloudy, not slimy);
  a cargo bay fits its region; freighter and stations have one size, and the scan says where a map has no room for them.
- The nugget is treated like the original's powerball (owner, 2026-12-30): its size, place under the ship's nose, pace, dim flight and sparks. A station is one
  rectangle, `station 1 laser & mace`, 8 x 4 tiles lying or 4 x 8 standing (his idea). Section 15 of the design.
- One dash and a pause as in KQB, but none after a kill; the freighter's hull is never solid, so that a queen can dash through it at whoever is docked
  (owner, 2026-12-30; section 17).
- Bots (owner, 2026-12-30): a captain for each team gives out the jobs, a pilot in each ship does his, with a player's keys. Section 20 of the design.
- **The style of our own sounds** (owner, 2026-12-30: "ohhhhh that one is NICE!"): an AdLib chip as in Raptor or Doom, played by an emulator with our own tunes and
  instruments. All of Killer Wasp's sounds are made so. As loud as the green's pickup (`scripts/loudness.py`). Sounds he wants at hand for later: `docs/sound-ideas/`. Ask before replacing an original sound.
- The style notes come to `main` with this branch's own merge, not before (owner, 2026-12-30).
- LAN and internet, stats, records, arena packs and a zone ready to use: built 2026-12-31 (section 22 of the design). Bots make room for people.
- Developer option `SSR_SCRIPT=<file>`: types mode commands, places the ship, holds keys and saves pictures at given ticks (`dev_script.rs`).

## King of the Hill and crowns in any arena (owner, 2026-12-30; branch `legacy-mode-king-of-the-hill`)

Design: `docs/superpowers/specs/2026-12-30-king-of-the-hill-design.md`. Decided by the owner:

- The original King of the Hill, matched exactly, with the map and settings of the
  original disc's KING folder. One crown left: the round is over.
- Its own game mode, and a "Crowns" switch **in each arena** (arena builder, saved in
  the pack), not a second copy of every mode.
- Bots know about crowns, in a new set "King of the Hill", a copy of the SVS set. The
  SVS set and its bots stay as they are.
- **Statistics of every mode and add-on are always recorded and saved**, in LAN and internet
  games: the default for the whole game.

How it is built (2026-12-30):

- Rules: `modes::king`, run by `modes::Runner` beside whichever mode runs; `mode kind = king`
  is nothing but these. At least 3 flying, bots counted. The host runs them, the others show them.
- The switch: `crowns = on` in a pack's `arena.txt` and in a zone crate; the values are the
  arena's `[King]`. Also Zone Admin > Arena settings, while playing. `?crown` and `?resetkoth` (host only).
- Bots: set "King of the Hill" (`KingFighter`, `KingDuelist`): prefer crowned enemies, stay alive
  while crowned, press on when their time runs out. Without crowns they fight exactly as the SVS bots.
  Measured on the King map against Pub fighters: 50 of 75 rounds.
- Records: each round is a match ("King round", "Ann is king") in King of the Hill and in Free
  play with crowns. Beside a flag game, turf or Base Duel, winners are a line in its story. Numbers
  `king-*`, `crown*`, `reign`; also `greens`, `bricks`, `rockets`, `decoys`, `portals`. The players'
  games check rounds, winners and crowns lost and won; crown time, crown kills and the longest
  crown are the host's word, held to what is possible.
- Route searches of the King bots are rationed (2026-12-30, `nodes::path_to`): a chase over the wide King map cost up to
  17 ms and was asked again every tick. Slowest tick on it: 5 ms with 8 bots (was 21 to 38), 7 ms with 32 (was 119). The SVS
  set's bots are not rationed: `king_bots_timing` in `zones::game` measures both.
- In a zone of several arenas Zone Admin's switch is a line `crowns.NAME = on` in its `zone.txt`.
- [call] `?recycle` begins the round anew; `?resetkoth` with fewer than 3 flying leaves the round as it is.
- Network version 21; 22 since Killer Wasp was put on top of it (2026-12-30); 23 with Team versus over a network and the modes' many numbers (2026-12-31); 24 with several Team versus matches at once (2026-12-31).

## Team versus (owner, 2026-12-30; branch `kill-game-K4-Team-versus`)

Full design: `docs/superpowers/specs/2026-12-30-team-versus-design.md`.

- Owner's decisions: bots fill empty seats; a fresh set of items each life; ready-made groups, ratings, several matches
  at once and penalties for leaving belong to the first version; ratings move only by kills between people, never
  by bots nor by winning; Gigamon's public 4v4 rules, every number editable; league rules and captains left out.
- **A match is made of seats** (`modes::versus`). A seat holds the lives, the ship and what is left of its items; pilots
  and bots come and go. The mode only says which seats want a bot. `zones::versus_bots` moves the line-up's bots.
- Bots have their own set "Team versus" and behaviour "Versus fighter"; the SVS bots are unchanged.
- Any map works (owner, 2026-12-31): a scan finds start spots in opposite corners and sides, each with a radius that fits. Regions `tv0_1` and `tv1_1`, ... in the
  map come first. The Game mode builder pairs the mode with a map and a settings file as for Base Duel, with all its rules to click on.
- **Several matches at once from one queue** (owner, 2026-12-31): a zone holds copies of the arena; pilots are brought to theirs. Sections 11 to 13 of the design.
- **Greens of killed ships** follow `[DPrizeWeight]` where `Prize:UseDeathPrizeWeights` is 1 (as ASSS), and **energy
  beside ships** follows `Misc:SeeEnergy` and `SpecSeeEnergy`. Both are off where a settings file doesn't name them.
- Gigamon's server is GPLv2 without "or later", which our licence can't take in: read for facts only, nothing copied.
- **Attaching** (owner, 2026-12-30: pilots attach after a respawn to be back in the fight quickly, and a hunter asks for
  reinforcements). Bots (`bots::versus_attach`) attach to a teammate at least 45 tiles nearer to the enemy, but not into the
  middle of a fight, and always let go at once: a rider is dead weight, and a hit takes both down (owner); they come when a person says "attach" on team chat (also "rigel attach",
  "attach to rigel", "detach"), one after the other because `TurretLimit` is 1; and they ask for it themselves on a hunt.
- Changing ship and becoming a spectator need full energy in every arena, as in Continuum (owner, 2026-12-30), but not in the
  ship settings editor. Picking the ship you already fly does nothing, as in Continuum. Changing arena does **not** need full
  energy, unlike Continuum: the menu bar does it too, and that is to be seamless (owner, 2026-12-30).
- **Not in Killer Wasp** (owner, 2026-12-31): there picking and changing roles, and going to watch, need no energy, alone and online.
  Every other mode and arena keeps the rule (`Game::low_on_energy`). Roles go to the match and not through the Ships menu,
  so the rule about one's own ship never stands in their way.
- **Killer Wasp has no ship changes at all** (owner, 2026-12-31), in a match or between matches. Who comes into a match that is on watches; `.join` shows him
  the places, and he takes a bot's at once (section 23 of the mode's design). Nobody ever waits for a bot.
- Team versus bots search long ways greedily (`Mover::go_far`); zero's own search gives up on this map.
- **Over a network** since 2026-12-31, with substitutes, `?return` after leaving, groups, ratings (`modes::rating`) and all its numbers in the records: section 10 of its design.
- **Modes with many numbers of their own** (Killer Wasp, Team versus) name them once in the mode and once in `server::records::Number`; tests keep both lists the
  same. A pilot's list of numbers may be 9,000 letters long (2,500 before), so directories must be of this build.
- The session log has a line `versus: ...` whenever a seat, the score or the course of a match changes.
