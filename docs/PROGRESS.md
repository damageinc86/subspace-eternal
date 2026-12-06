# Progress log

## 2026-11-28 — Session 1 (planning)

Done:
- Agreed on architecture, language (Rust), stats design, networking approach
  and graphics policy. All recorded in `docs/DESIGN.md`.
- Repository created and connected.

Next:
- Milestone 1: Cargo workspace, `sim` crate with ship movement/rotation/wall
  bounce tests, GitHub Actions release workflow.
- Collect reference material from the owner (ASSS, Reticulum, bot sources,
  `.cfg`/`.lvl`/graphics backups).

## 2026-11-28 — Session 2 (Milestone 1)

Done:
- Cargo workspace with crates `sim`, `net`, `server`, `client`, `directory`.
  Only `sim` has real code; the others are placeholders that build and run.
- `sim` crate, integer-only and dependency-free, matching `nullspace-rs`:
  - units: position 1/1000 px, velocity px per 10 s (= 1/1000 px per tick),
    facing 40 000 per turn (400 rotation = 1 turn/s), 40 directions;
  - tick order: move x, move y (with bounce), rotate, thrust, cap speed;
  - thrust = trunc(heading x thrust) per axis via a 13-digit integer sine
    table (verified identical to exact math for all directions and u16 values);
  - forward and backward thrust both apply (holding both cancels);
  - speed cap on vector length, each axis truncated, computed exactly;
  - bounce: leading-edge tile check, move undone, `v*16/BounceFactor`
    (truncating), 0 means 16; outside the map is solid; `Radius` 0 = 14.
- SVS defaults from ASSS `conf/svs`: Warbird and Javelin movement values,
  `Misc:BounceFactor=22`.
- 25 unit tests (units, thrust, truncation, speed cap, rotation, bounce,
  SVS bounce, determinism, "never inside a wall" over long random flights).
- GitHub Actions: `ci.yml` (fmt, clippy, tests on Win/Mac/Linux) and
  `release.yml` (zips for Win/Mac/Linux attached to a Release on `v*` tags).
- Reference links recorded in `docs/DESIGN.md`; Bitbucket ones unreachable.
- Reviewed the owner's subspace-continuum zips (SSCC/SSCB/SSCD) and
  dotproduct: no change to ship physics; notes on what each is good for
  later are in `docs/DESIGN.md`.
- Reviewed ASSS (owner's zip): confirms client-side physics and setting
  units; no physics change. Its SVS ship values conflict with the C# port's
  (noted in `docs/DESIGN.md` and `settings.rs`).
- Reviewed Stellar Frontier source (owner's zips) as future gameplay
  inspiration; summary in `docs/DESIGN.md` "Future gameplay ideas".
  Owner decided: the game is completely free forever, so the whole project
  is now under the Stardock Shared Source Stellar Frontier License
  (`LICENSE`), and Stellar Frontier code/ideas may go directly into the game.
- Owner supplied a real `svs.cfg` and `svs.lvl` (now in `testdata/svs/`).
  The cfg settles the SVS defaults question (C# port values were right);
  `ShipSettings::svs(ShipKind)` now covers all 8 ships and a test checks it
  against the file (26 tests). The map was fully decoded: 30 903 tiles, no
  embedded tileset, includes doors, safe zones, goals, asteroids, a station
  and a wormhole.
- Owner supplied five original 1990s CD `SERVER.CFG` files (now in
  `testdata/original-cd/`): ship movement identical to `svs.cfg` in all;
  7 ships, no Radius. New test checks them (27 tests).
- `docs/SETTINGS.md`: inventory of all 342 setting names (33 sections)
  across the 14 reference files, with where each appears, ranges, examples
  and the milestone that needs it (`scripts/settings_inventory.py`).
- Owner supplied eight modern zone settings (`testdata/modern/`). Added a
  `.lvl` loader (`TileMap::from_lvl`, tiles only) and `tests/zones.rs`:
  every ship of all 14 files flown on the SVS map, starting and upgraded
  (214 flights, ~3000 bounces) - all pass (31 tests in total).
- Owner's menu mockups saved in `docs/mockups/` and described in
  `docs/DESIGN.md` ("Look and menus"); CP437 font in `assets/fonts/`.

Next:
- Owner: the rest of the archive (maps, settings, ship sets, tile sets).
- Milestone 2: `.lvl` loader, minimal client flying one ship, original graphics.
- Milestone 2 map loader: use `testdata/svs/svs.lvl` as its first test.

Open questions:
- Exact list of settings the original read as signed 16-bit (owner:
  negatives are real, e.g. negative BulletSpeed fires backwards). Needed
  for Milestone 4.
- Original CD settings have no `[Shark]`: was the Shark absent from early
  SubSpace, or set elsewhere? (ask owner)
- Exact original rounding is only confirmed against `nullspace-rs`, not a
  real Continuum client; compare against recorded position packets later.
- Afterburner, doors, prizes, energy, gravity: deferred to Milestone 4.

## 2026-11-28 — Session 2, continued (Milestone 2 started)

Done:
- Menu font: Squarish Sans CT (OFL) added after the owner approved a
  side-by-side comparison with Bitstream Bank Gothic.
- Map loader now matches nullspace-rs: large asteroid (2x2), space station
  (6x6) and wormhole (5x5; ring = tile 241 which ships pass, centre 220)
  fill their squares; solid tiles 243-251 (not 242/252); trailing bytes
  ignored. `TileMap.objects` keeps the multi-tile object records.
- `client` (macroquad): window, SVS map built in, ship flown with arrow
  keys at exactly 100 ticks/s at any frame rate (tested at 30-240 fps),
  1-8 change ship (SVS settings), camera follows, two-layer starfield,
  tiles, stand-in objects, full-map radar, HUD in Squarish Sans, bottom
  menu bar in the mockup style (only Ships active).
- Original graphics loading (tiles.bm2, ships.bm2, map-embedded tileset),
  tested with hand-made BMPs; falls back to stand-ins.
- Screenshot: `docs/screenshots/milestone2-first-flight.png` (taken on a
  virtual screen with `SSR_AUTOPILOT=1 SSR_SCREENSHOT=path,frames`).
- 38 tests in total.

- Owner sent their Continuum folder and graphics archives. Layouts
  confirmed (tiles 304x160, ships 360x1152 with 36 px frames). Core
  graphics now built in (`assets/graphics`): tiles, ships, asteroids,
  station, wormhole, goal, flag, animated with reference timings. Drawing
  follows nullspace-rs (skip list, border tile 20, fly-over on top).
  Screenshots: `docs/screenshots/milestone2-*.png`. Archive index in
  `docs/DESIGN.md`.
- 10 more zone settings in `testdata/modern` (18 modern, 24 total):
  374 flights incl. EG Super Ships at ~8000 speed, ~6000 bounces, pass.
- Dev option `SSR_START=x,y` (start tile) for screenshots.

Next (Milestone 2):
- CP437 font for chat/text, energy bar and other HUD from the original
  pictures; radar in original style; ship exhaust.
- Map choice (load other `.lvl` files, e.g. from the zone folders).
- Doors: SVS has many door tiles (162-169) drawn as closed walls for now;
  door opening/closing (DoorMode, DoorDelay) needs the original rules.

## 2026-11-28 — Session 2, end

Done since the last entry:
- v0.1.0 released by the owner (then deleted; versions restart at 0.0.1,
  `Cargo.toml` now 0.0.1). Owner flew it: "felt great" with SVS settings.
- Release workflow runs when the owner publishes a release on GitHub
  (Claude's workspace cannot push tags).
- Menu bar + pop-ups rebuilt to match the owner's mockups (see DESIGN
  "Look and menus"); Esc shortcuts as in Continuum; plain 1-8 removed.
- Weapon/HUD graphics and original sounds stored in `assets/` for M4.
- Screenshots: `docs/screenshots/menus-*.png`.

- Owner's keyboard spec for the menus built (Esc selectable mode, A/Z/H,
  hangar Yes/No with red tick and PgUp/PgDn) and Continuum-style chat
  (local only). Dev options SSR_MENU, SSR_WINDOW, SSR_CHAT, SSR_TYPING.
  46 tests.

Next: Milestone 4 (prizes and weapons), phase 1 (energy, recharge,
afterburner, death/respawn, energy bar). Plan in `docs/DESIGN.md`.
Reference repos to fetch: github.com/plushmonkey/nullspace-rs and
github.com/plushmonkey/zero (public). ASSS source must be re-uploaded by
the owner if needed (Bitbucket is blocked).

Findings for Milestone 4 phase 1 (from nullspace-rs `ship.rs`,
`ship_controller.rs`; not yet built):
- Energy is stored x1000: `max_energy = InitialEnergy * 1000`; recharge
  adds `InitialRecharge` per tick (so the setting is energy per 10 s);
  `AfterburnerEnergy` is subtracted per tick the same way.
- Afterburner runs only if its key is held (Shift in Continuum) AND
  forward or backward is held AND `energy > AfterburnerEnergy`; it uses
  `MaximumThrust` and `MaximumSpeed`.
- Per-tick order in the controller (after movement): effects, rotation,
  gravity, acceleration (thrust, speed cap, then afterburner cost), then
  recharge `energy = min(energy + recharge, max_energy)` unless EMP'd.
- Energy number: `engyfont.bm2` digits (10 frames), right-aligned at the
  top-right corner, value `energy / 1000`.
- Energy bar: `hlthbar.bm2` frame 0 centred at the top; `gradient.bm2`
  is 14 x 8 one-pixel colours. Bars are 35% of screen width: settings
  maximum (gradient 5, 2 px tall, y 10), ship maximum scaled by
  `max_energy/1000 / MaximumEnergy` (gradient 0, 2 px, y 10), current
  energy (6 px tall, y 16; gradient row 0 >= 50%, row 1 (index +14) below
  50%, row 2 (+28) below 25%; animated over 14 frames per 140 ticks).
- SVS energy values (svs.cfg): InitialEnergy 1000, MaximumEnergy 1700
  (Shark 1750), InitialRecharge 400 (Spider 500), MaximumRecharge 1150,
  AfterburnerEnergy 1200.
- Owner published v0.0.1 (menus + chat) on 2026-11-28 and is testing it.
  The owner will start Milestone 4 in a new chat.

## 2026-11-28 — Owner feedback on v0.0.1, fixed (released again as v0.0.1)

- Zones pop-up no longer shows the mockup's grey bezel strip; the game
  draws its own lit Zones button.
- Picking a ship with Esc then a number no longer types the number into
  chat (keys used by the menus that frame never reach chat).
- Nightwasp added as ship 9 (see DESIGN "The Nightwasp").
- Radar rebuilt to match nullspace-rs/zero (see DESIGN "Look and menus").
- Dev options added: SSR_SHIP=1..9, SSR_FULLMAP. 50 tests.
- Owner will keep replacing v0.0.1 for test builds for a while.

## 2026-11-28 — Session 3 (Milestone 4 phase 1: energy, death, respawn)

Done (details and rules in DESIGN "Phase 1 built"):
- `sim::cfg`: real `.cfg`/`.conf` reader (case-insensitive, missing = 0,
  16-bit wrapping). SVS defaults now come from `testdata/svs/svs.cfg`
  (read once); `ShipSettings::from_cfg`, `all_from_cfg` (Nightwasp falls
  back to `[Spider]`), `ArenaSettings::from_cfg`.
- Ship settings gained Upgrade values and all energy settings; arena
  settings gained `EnterDelay`, `EngineShutdownTime`, `WarpRadiusLimit`,
  `RadarMode` and `[Spawn]` areas. Field types follow the original packet
  (signed/unsigned list now in DESIGN; `BounceFactor` became signed).
- Ship: energy, recharge, afterburner, engine shutdown, safe-zone flag;
  Initial values capped at Maximum on spawn (both references do this).
- `sim::player`: death (EnterDelay + 72-tick explosion), drifting wreck,
  respawn at a start position, 54-tick flash, ship change respawns.
- `sim::spawn` + `sim::rng`: original start-position rules and random
  number generator.
- Client: Shift = afterburner; energy number and bar as in the reference;
  explosion and arrival flash pictures; HUD status line (energy, recharge,
  AFTERBURNER / SAFE ZONE / ENGINES OFF / DESTROYED); temporary chat test
  commands `?kill` and `?shutdown`.
- Zone flight test now also uses the afterburner and checks the energy
  rules for every ship of all 24 files. 73 tests in total.
- Screenshots: `docs/screenshots/m4-energy-bar.png`, `m4-explosion.png`,
  `m4-respawn-flash.png`.
- README brought up to date (controls, status).

Next:
- Owner: try it (fly with Shift until energy runs low, type `?kill`,
  `?shutdown`, sit in a safe zone).
- Milestone 4 phase 2: guns (see the plan in DESIGN). Bring bounty, the
  "can't fire in safe zone" rule and fire costs with it.
- Ship exhaust (`exhaust.bm2`), still open from Milestone 2.

Open questions:
- `BombThrust` (bomb recoil) is unsigned in the settings packet, but one
  zone file writes 64536 (= -1000). Check how the original applied it
  before phase 3 (SVS itself is the baseline; see DESIGN).
- With `EnterDelay` 0 the reference never respawns the ship (it keeps
  flying at 0 energy). No real zone uses 0; confirm with the owner if one
  ever does.
- Earlier questions (Shark in 1990s zones; rounding against a real
  Continuum client) still open.

### Session 3, continued: sound

- Owner decisions recorded in DESIGN: SVS is the testing baseline (custom
  zone files are robustness checks only); feature on/off will be explicit
  game-mode parameters, not legacy value tricks; always use the reference
  repos and ask for the owner's zips when needed.
- Sound working (`client/src/sound.rs`): all 33 original sounds built in,
  checked and converted safely, `sound` folder overrides, silent (no
  crash) without a sound device. Ship explosion plays `EXPLODE1`; the
  afterburner loops `THRUST` (owner confirmed both; arrival is silent).
- GitHub workflows install the Linux sound headers; release notes updated
  with the controls. 76 tests.
- Next: owner publishes a new v0.0.1 to try it; then phase 2 (guns, with
  GUN1-3 sounds). `ALARM`/`HUM` purpose still unknown.
- Owner moved to ascending versions: this build is v0.0.2 (`Cargo.toml`
  updated; DESIGN "Releases").

### Session 3, continued: sound fixes after the owner tried v0.0.2

- Owner heard no explosion on `?kill`: fixed (the ship died before the
  "was it alive" check, so the explosion never registered).
- Found plushmonkey's C nullspace (MIT), which has the full sound system;
  now the sound reference (DESIGN "Sound"). It has no engine sound, and the
  owner remembers flying as silent, so the afterburner `THRUST` loop was
  removed. Added `BOUNCE` on hard wall hits (3 tiles/s, as nullspace);
  `Ship.bounced` flag in sim.
- New chat test command `?sound` / `?sound NAME` to hear any sound.
- 78 tests. Next build: v0.0.3.
- (Resolved below: the complete Continuum set came from zubspace.)

### Session 3, continued: Continuum sound set and zubspace sound rules

- Owner clarified: they remember all the sounds playing, so follow the
  clients that have them (zubspace) for when sounds play.
- Owner chose the complete Continuum sound set (76 files from zubspace)
  as built-in; their `originals_snd` set moved to
  `assets/sound-packs/originals` as an optional pack.
- Engine sounds (`thrust`/`rev`, once per start, again when the
  afterburner comes on) and the low-energy `alarm` added, following
  zubspace; bounce and ship explosion as before. 80 tests.
- Next build: v0.0.3 (`Cargo.toml` already 0.0.3).

## 2026-11-28 — Session 3, continued: the full weapons system (v0.0.4)

Owner asked for bigger steps: engine sounds fixed and the whole weapons
system built at once (details in DESIGN "Phases 2-4 built").

Done:
- Engine sounds as the owner remembers them: `rev` loops while thrusting
  (either direction), `thrust` loops with the afterburner, stop on release.
- `sim`: all weapon/item/prize settings (original types; damage x1000),
  ship items/capabilities/toggles/timers, rockets, EMP, Super, Shields,
  `World` (arena: players, weapons, damage, warp/portal, bricks, events),
  `Weapons` (flight, walls, hits, prox, shrapnel, repel, gravity bombs),
  prizes (effects, start-up `InitialBounty` prizes), exact any-angle
  integer trig. 85 sim tests (fire delays, costs, recoil, own-bomb rule,
  kills, mines, safe zones, warp/portal, rockets, toggles, bricks,
  determinism, ...). The 374 zone flights still pass.
- Client: Continuum keys, weapons/trails/explosions/bricks/portal drawn
  with the original pictures, indicators down both edges, timers, notices,
  all weapon sounds (quieter with distance). `?prize` and `?prize all` test
  commands. 114 tests in total.
- Licences: nullspace-rs turned out to have **no licence** (read only);
  the rules follow plushmonkey's MIT C nullspace instead, credited in the
  new `THIRD_PARTY_NOTICES.md` (also in release zips). Owner told why OSS
  (GPL) code can't be used under this project's licence.
- Screenshots `docs/screenshots/m4-weapons-and-indicators.png`,
  `m4-bomb-in-flight.png`, `m4-bomb-explosion-shrapnel.png`.

Next:
- Owner: try v0.0.4 (`?prize all`, then every key).
- Phase 5: green prizes on the map (placement, pickup, `prize` sound).
- Ship gravity near wormholes; weapons on the radar; camera shake.
- Milestone 3 (server) brings real opponents for the damage rules.

Open questions:
- Owner's answer on OSS/GPL (default: stay on the current licence).
- `ALARM` is used as the low-energy beep (zubspace); `HUM` still unknown.

### Session 3, continued: graphics fixes after the owner tried v0.0.4 (v0.0.5)

- Owner: rocket, engine and burst graphics missing.
- Burst (and all bullets) were wrong because the built-in `bullets.bm2`
  was a PNG from a custom pack; replaced with the Continuum default. New
  test checks every built-in weapon/HUD sheet (real bitmap, grid fits,
  background in every frame). All other graphics match Continuum's.
- Engine exhaust and rocket flame trails added (nullspace-rs rules).
- Checked every sheet's rows: level and type (from prizes) choose both
  the picture and the sound. Screenshots `m4-exhaust.png`, `m4-rocket.png`,
  `m4-burst.png`. Developer options `SSR_AUTOPILOT=rocket` / `=burst`.

### Session 3, continued: prizes on the map (v0.0.6)

- Owner: no bullets or mines until `?prize all`. Checked: guns fire from
  the start (L1, small red bullets, screenshot without prizes); SVS gives
  most ships no bombs (`InitialBombs=0`), hence no mines, until greens.
  Asked the owner whether bullets really didn't fire (key? Mac Ctrl?).
- Greens built (`sim::greens`, world step 5): spawning, expiry, pickup,
  bounty, warp prize, `PrizeTaken` event; client draws them, radar dots,
  `prize` sound, green message. 90 sim tests, 121 in total.
- SVS = one green per player: alone there is one green at a time.
- Screenshot `docs/screenshots/m4-green-prize.png`.

Next: owner tries v0.0.6; then Milestone 3 (server) or ship gravity,
weapons on radar, death prizes.

### Session 3, continued: `?players N` (v0.0.7)

- Owner couldn't find a green in v0.0.6. Checked: greens do appear with
  clock seeds, but SVS allows one per player, so alone there is one tiny
  green (2 x 2 px on the radar) in a ~260-tile square. Kept the rule; added
  the test command `?players N` to see a busy arena's greens.

## 2026-11-28 — Session 3, end (hand-over)

State: v0.0.7 on `main` (weapons, items, prizes on the map, sounds,
exhaust/rocket, `?players N`). CI now builds Windows/macOS/Linux zips on
every push to `main` (Actions -> latest CI run -> Artifacts, 30 days).

Owner wants test builds delivered straight to their computer. This
(cloud) session could not: its network blocks GitHub file storage and the
Rust Windows toolchain, and it was not linked to the owner's computer. The
owner is starting a **new session in the Claude desktop app** with a
project folder added (+ -> Add folder). In that session: check the
device tools; if there is a command line on the owner's computer,
download the newest CI artifact zip for their system (Windows or Mac:
ask) into the folder and unzip it there, after each push. Ask the owner
which system they use.

Next work (owner's choice): Milestone 3 (server, online play), or the
smaller items: ship gravity near wormholes, weapons on the radar, death
prizes, camera shake.

Reminders for the next session: read `CLAUDE.md`, `docs/DESIGN.md`
(decisions, licences: nullspace-rs has no licence, read only; C nullspace
and zubspace are MIT), clone nullspace-rs, zero and nullspace (C) for
reference; ask the owner to re-attach ASSS if needed.

## 2026-11-28 — Session 4 (desktop app, owner's Windows PC linked)

Done:
- Delivered v0.0.7 to the owner's PC: the owner published release v0.0.7;
  Claude downloaded the Windows zip into `Documents\Subspace Reborn` and
  unzipped it (route recorded in DESIGN "Releases"). Owner found a green,
  got bombs from it and fired them.
- Low-energy alarm beep removed (owner finds it very annoying); DESIGN
  "Sound" updated.
- Greens: local `SeedSource` stands in for the server, giving a fresh
  random seed every minute and restarting the green timer, as a server's
  seed change does; prize 0 places nothing (as the reference). Settings
  stay the SVS `svs.cfg` / `svs.lvl`. 4 new sim tests (94 in the sim library),
  including ten minutes alone in SVS with greens in over 100 places.
- Version 0.0.8.

- Seed interval confirmed from the owner's ASSS zip (`core/security.c`:
  new seeds every 60 s, first after 25 s) and Gigamon's C# server.

Note: the client's test program can't link here without the Linux sound
library (not installable in this workspace); sim tests, fmt, clippy (sim)
and `cargo check` pass; CI runs the full set on Windows/Mac/Linux.

Next:
- Owner publishes v0.0.8; Claude puts the Windows zip in the folder.
- Owner's zips (ASSS, Gigamon SubspaceServer, SSCB/C/D, dotproduct) were
  re-sent this session; ask again in a new session if needed.
- Then Milestone 3 or the small items (wormhole gravity, weapons on the
  radar, death prizes, camera shake).

### Session 4, continued: steady afterburner sound (v0.0.9)

- Owner tried v0.0.8: greens and upgrades work, beep gone. The afterburner
  sound restarted rapidly when out of energy (the afterburner flickers on
  and off as energy trickles back). The `thrust` loop now follows the
  Shift key while thrusting, not the afterburner's state; physics
  unchanged. Version 0.0.9.

### Session 4, continued: small items, Settings, light effects (v0.0.10)

Owner chose the small items first and asked for an Options menu after
nine mockups (`docs/mockups/settings-*.png`). Details in DESIGN ("Small
items built", "Settings window", "Light effects").

Done:
- `sim`: wormhole gravity and travel for ships, death greens (with
  `UseTeamkillPrize`/`TeamkillPrize`), weapons' radar visibility
  (`SeeBombLevel`, `SeeMines`). 102 sim library tests + the zone flights
  (now allowing `GravityTopSpeed` near wormholes).
- Client: weapons and portal on the radar, camera shake, the Options
  button and Settings window (Video, HUD, Audio, Keys, Gamepad, Macros;
  owner dropped Accessibility), key/gamepad bindings driving all input,
  chat macros, zoom and HUD size, screenshot key, fps display, light
  effects. 45 client tests. Screenshots compared against the mockups.
- CI and release workflows install `libudev-dev` (gamepad library).
- Workspace tip: the client links here with stand-in `libasound`/`libudev`
  libraries (built in the session, not in the repo), so client tests and
  screenshots run under `xvfb-run`.
- Version 0.0.10.

Next:
- Owner tries v0.0.10: Esc then O, every section; light effects at a few
  strengths; a gamepad if they have one.
- Then Milestone 3 (server).

Open questions:
- Light effects default is 50%; owner may prefer another default.
- Keys with no game feature yet (Statbox, Attach, Detach turrets,
  Spectate, Graphics) are kept in the list for later milestones.
- Note: during this session another copy of the same work edited the
  files at the same moment once (duplicated changes, cleaned up). If files
  change unexpectedly in a session, stop and check before continuing.

### Session 4, continued: menu bar changes, map brightness (v0.0.11)

- Owner: v0.0.10 all worked. Asked for menu bar changes (no hints, Q = Quit
  Game, arrow/d-pad navigation between menus with PgUp/PgDn and Enter,
  darker see-through buttons, faint neon highlight, centred labels), a
  plain "Settings saved." and a slight darkening of the map so glows stand
  out (Map brightness, default 80%). Details in DESIGN "Look and menus".
- 148 tests; screenshots checked.

### Session 4, continued: Zones background (v0.0.12)

- Owner: the Zones list's lines didn't match the frame's. The flat lines
  drawn over the list are gone; the sample zones were removed from the
  picture instead (DESIGN "Look and menus").
- v0.0.13: the Zones background keeps the art's specks (the first clean-up
  had smoothed them away); new specks fill in where the sample text was.
- v0.0.14: big radar fade setting, sector grid and names on the big radar,
  arrowing onto Options opens Settings (DESIGN "Look and menus").
- v0.0.15: crosses removed from the big radar (owner: too busy); names stay.
- v0.0.16: big radar sector names much fainter, thin Julius Sans One font (OFL), own square faint neon green.
- v0.0.16 also: Windows fullscreen as a borderless window 1 px taller than the screen, so NVIDIA's recorder can capture it (owner to confirm).

## 2026-11-29 — Session 4, end (hand-over)

State: v0.0.16 published by the owner and delivered to their PC
(`Documents\Subspace Reborn\subspace-reborn-v0.0.16-windows-x86_64`, with
their `settings.cfg` copied from the previous version). Owner: "all
great"; waiting to hear whether NVIDIA recording works in fullscreen now.

Delivery routine that works (desktop app, Windows PC linked): push to
`main`, CI green, owner publishes a release `v0.0.N`, then on the PC's
command line download `subspace-reborn-v0.0.N-windows-x86_64.zip` (repo now
`damageinc86/subspace-eternum`) from the
release into the folder, unzip, and copy `settings.cfg` from the newest
older version folder. Bump `Cargo.toml` before each release.

Next (owner): **Milestone 3, the server** (online play). Remember from
DESIGN: the server hands out green and door seeds every 60 s (ASSS
`security.c`), picks death prizes (`game.c`), lays bricks; the local
stand-ins (`greens::SeedSource`, `World::kill` prize pick, brick rule)
should become server messages. Owner's reference zips (ASSS, Gigamon C#
server, SSCB/C/D, dotproduct) are now stored on the owner's PC in
`Documents\Subspace Reborn\reference\` (see `CLAUDE.md`).
- Owner confirmed: NVIDIA screen recording works in fullscreen with v0.0.16.

## 2026-11-29 — Session 5: the flag game (v0.0.17)

Owner's order: flags first, then the hangar; the server waits for the
owner's go-ahead (DESIGN "Milestones").

Done:
- `sim::flaggame`: carried flags (SVS rules, see DESIGN "Flag game"),
  with 13 tests. Settings `[Flag]` read into `ArenaFlags`; flagger
  adjustments to thrust, speed, guns, bombs, fire cost and damage.
- Client: flags drawn from `flag.bm2` (the animation stays in its own row),
  pick-up sound, victory music, chat messages, HUD "FLAGS n", own-team
  flags on the radar, `?flags` / `?flags now` test commands.
- Fixed an older bug: all text in the game's main font (HUD lines, ship
  names) vanished in some parts of the map. macroquad grows a font's letter
  store when it fills up, and growing it mid-frame broke that font. All
  letters are now prepared at startup (`ttf_font` in `main.rs`).

Next: the **Hangar** milestone (draw the grey, Raptor-inspired DOS-style
hangar with the owner; hangar menu bar with Ships / Arenas / Zones /
Create Zone / Local VS. (LAN, placeholder until networking)).
- Owner played v0.0.17: flag pick-up sound and the win message work.

## 2026-11-29 — Session 5, continued: the hangar (v0.0.18)

Owner approved the hangar design (`docs/superpowers/specs/2026-11-29-hangar-design.md`)
and plan (`docs/superpowers/plans/2026-11-29-hangar.md`), built inline.

Done:
- The program opens in **Hangar 18**, seen from above, on the owner's own
  background picture (after three drafts of ours). Ships parked around
  the SELECT SHIP box (their original pictures, facing the bay doors); a
  clicked ship rolls onto the box, crew and robots moving,
  six stations (names show on hover / arrow keys; Enter or click opens a
  menu of future tools, "Coming soon."), faint bar Zones / Local VS.
  ("Will be for LAN play.") / Options, Esc → "Quit game?".
- Click a ship to pick it: a fading outline, it turns, drives onto the box
  and turns to face the bay (owner's sequence); only a zone choice makes
  it leave, then the loading screen fades in. Zones → double-click or Enter on "Local test zone
  (SVS)": the ship flies up out of the bay doors, then the join screen,
  then the game. To Hangar brings it back down through the bay onto the
  box, where it turns to face the bay.
- Menu bar split into `BarState` (testable) and `MenuBar`.
- Final review (fresh reviewer) fixed: "Quit game?" could not be answered
  Yes (Left/Right left the panel); custom ship sets with other frame
  sizes; clicks on ships opened stations; hangar/join timing now on the
  100 Hz clock, not frames; bar clicks while a panel was open; macros ran
  in the hangar; layout sizes must be 1 or more (a broken own layout is
  reported and the built-in one used).
- Art tool: `tools/hangar-art/` (Python 3 + Pillow + numpy).

Developer options added: `SSR_SCREEN=game|join` (start there; any of
SSR_START, SSR_SHIP, SSR_CHAT, SSR_AUTOPILOT, SSR_MENU also starts in the
game), `SSR_HANGAR_FOCUS=n` (arrow onto station n), `SSR_HANGAR_LANDING=1`,
`SSR_HANGAR_PICK=n` (click ship n at start).

Next: owner's feedback on the hangar art; then the six stations one at a
time (owner picks the order). The server milestone waits for the owner.
- v0.0.18 published by the owner and delivered to the PC (settings.cfg copied from v0.0.17).

### Session 5, continued: owner's tweaks after trying v0.0.18 (v0.0.19)

- Owner's two-layer hangar picture (background + top of bay doors over the
  ships); no station outlines, the name shows on mouse-over; ships as big
  as in the game; join screen with the game's exhaust trail; Video >
  Fullscreen windowed.
- Menu bar size: owner confirmed it is fine.
- The picked ship's highlight now follows the ship's own contours (its
  picture's shape drawn in green one pixel bigger all round, under it).
- v0.0.19 published and delivered. The owner had cleared the older version folders, so there was no settings.cfg to copy: v0.0.19 starts with default settings.

### Session 5, continued: v0.0.20 (owner's tweaks after v0.0.19)

- The hangar picture scales smoothly with the window (keeps its shape;
  black bars only where the window's shape differs).
- Settings: values start further right in Video/HUD/Audio so "Fullscreen
  windowed" no longer overlaps its value.
- Arrowing along the menu bar onto Options (hangar and game) opens Settings
  "peeking": Left/Right keep moving along the bar; Up/Down, Enter, Tab,
  gamepad A/d-pad up-down or a click start using the window.
- Name tag under the ship: Continuum's font (tallfont, yellow) and "Name(bounty:flags)" while carrying flags (owner).
- F1 help (Continuum's tradition: F1 cycles help pages in the top-left
  box, then hides them): our own four pages (Flying, Items, Toggles and
  screens, Chat) showing the player's own keys; only in a zone. New
  rebindable action "Help (F1)". Developer option `SSR_HELP=n`.
- v0.0.20 published and delivered (settings.cfg copied from v0.0.19).

### Session 5, continued: v0.0.21 (owner's requests after v0.0.20)

- Developer read-out (speed, tile, keys) hidden; `SSR_DEBUG_HUD=1` shows it.
- F1 help now shows Continuum's own 8 default help pages (owner's
  screenshots).
- F2 stat box (Continuum roster): Names / Points / Point Sort / Team Sort /
  Full / Frequency / hidden; PgUp/PgDn move the tick. Lists just you in the
  local test zone. Wins/losses are 0 until the server milestone.
- v0.0.21 published and delivered (settings.cfg copied from v0.0.20);
  owner: "this looks great". Owner taking a break.
- Next: wait for the owner's next request (the server milestone waits until
  they say so). Open: real rosters arrive with the server milestone.

### Session 5 end: reference re-scan; owner switches next milestone to BOTS

- Reference folder re-scanned; inventory and first facts in DESIGN
  ("Reference folder inventory"). New: sharvil-subspace-tools, official
  SubGame 1.34.13 server + 1998 SUBSPACE.EXE, MERVBot build 46 source
  (+ basewars/flag/rampage plugin DLLs, no source for those), 322 `.lvl` maps.
- **Owner decision: next milestone = bots (in a new chat), before the
  server.** Full brief in DESIGN under "Milestones".

**Handoff for the new chat (start here):**

1. Read DESIGN (Milestones: the bot brief; Reference folder inventory).
2. Use superpowers:brainstorming with the owner before building: start from
   his brief, ask one question at a time (e.g. which mode to make work
   first; how he wants to mark bot sectors on a map; the menu for deploying
   bots).
3. Recon to do first: zero (`/home/claude/ref/zero/zero`: `behavior/`
   behaviour trees, `path/` pathfinding, `RegionRegistry`, `InfluenceMap`,
   `Steering.h`, `zones/*`), MERVBot source in `Continuum.zip`
   (`mervbot/src`), ASSS `funky/autoturret.c`, sharvil `starlight` for chat
   commands. Map the logic to our `sim` (bots must drive ships through the
   same inputs a player uses, so physics stays identical and deterministic).
4. Existing game: `sim` has ships, weapons, prizes/greens, flags
   (`flaggame.rs`), spawns; the client roster (F2) will list bots once they
   exist (it already lists every `world.players` entry).

## 2026-11-29 to 2026-12-01 — Session 6: bots, stage 1 (v0.0.22)

Designed with the owner (brainstorming): stage 1 = open-space
dogfighting; base/flag behaviours come next together with the map
editor's sector layer. Owner's calls: Workshop holds a library of bot sets
not tied to zones; in game, a "Zone Admin" section (last in Settings,
only for the zone's launcher/admins) loads sets into an arena and
disperses them; `?bot` chat commands for quick changes; admin rights
later assignable to others or opened per command. Spec and plan in
`docs/superpowers/`. Built task by task with tests (see DESIGN "Bots,
stage 1").

Done:
- `bots` crate: maths, reach/paths, perception, behaviour trees, skill,
  steering, Pub fighter / Duelist / Turret, bot sets, lineup and
  dispersal, permissions, `?bot` commands, runner; fight tests (same seed
  same fight; 2v2 on SVS: 9 kills in 3 minutes; 32 bots ~1 ms/tick).
- `sim`: players can leave the arena (`World::remove_player`, slot reuse).
- Client: bots in the local zone, other ships drawn with name tags and on
  radar, F2 names, Zone Admin section, Workshop bot editor, `bots/` and
  `zones/local-svs.txt` files.

Open / next:
- Owner playtest: are Easy/Normal/Hard right? (skill numbers in
  `crates/bots/src/skill.rs`, recorded in DESIGN.)
- Next stage: map sectors (Map Making station) + base, safe-zone and flag
  behaviours (Trench Wars turf, warzone flagging).
- Exhaust trails for other ships are not drawn yet.
- v0.0.22 published and delivered (settings.cfg copied from v0.0.21).

## 2026-12-01 — Session 6, continued: hangar v2 (v0.0.23)

Owner played v0.0.22: bots fine. Asked for:
- F2 roster: PgUp/PgDn skipped around → fixed (the tick followed the
  game's own player order, not the list as shown).
- Reference folder: new files scanned and listed in DESIGN (mervbot-trench
  Trench Wars turf rules, Catid's bot/server archive, newer jowie ASSS,
  Continuum encryption pieces, the new Hangar 18 art, Raptor Hangar font).
- Hangar v2 (DESIGN "The hangar v2"): his top-down Hangar 18 over the
  starfield, ships parked around it, pick and fly in the hangar, blue
  barrier, menu bar as in a zone, straight cut to the loading screen, four
  corner stations with always-shown labels glowing green on mouse-over.

Open / next:
- Owner to try flying in the hangar; ship size on the deck is the in-game
  size (1 picture pixel = 1 game pixel) — say if he wants them bigger.
- Is the Raptor Hangar font free to ship? (ask before using it).
- `tools/hangar-art/` made the old picture; no longer used.
- v0.0.23 published and delivered (settings.cfg and zones/ copied from v0.0.22).

## 2026-12-01 — Session 6, continued: hangar polish (v0.0.24)

Owner tried v0.0.23 and asked for (all done, DESIGN "The hangar v2"):
- Engine sound in the hangar now uses the zone's own loops (smooth).
- Starfield: a slight, slow float, not following the ship.
- Station hover only on the label (a few pixels around it).
- Menu bar solid, soft blue glow; shadows under ships; outline settles at 25%.
- Arrow keys (owner's "option 2"): full ship controls while the bar is
  closed; Esc/click opens the bar, the ship coasts to a stop and stays
  highlighted; Left/Right walk the bar; at Options only Up goes into
  Settings.
- Radar: a neon-green square around your dot on both radars, blinking
  100% → 50% → 25% → 0%, a quarter second per step.

- Licence now GNU AGPL 3.0 or later (owner: so ASSS/OSS code can be used
  for the server and zone-package goals); Stellar Frontier set aside, its
  menu line and licence text removed (no SF code was ever in the game).
  To do in the server milestone: zones tell players where the source is.
- Owner renamed the GitHub repository to `subspace-eternum`
  (https://github.com/damageinc86/subspace-eternum); the working copy's
  remote points there (GitHub forwards the old address). Whether the game
  itself takes the new name is still to settle.

- Releases are Windows-only for now (owner); Mac and Linux downloads
  paused, macOS checks dropped. The checks still run on Linux too.

Open / next:
- Owner: is the radar blink speed right? (one constant to change)
- Owner playtest of hangar flying; ship size on the deck.
- Raptor Hangar font licence (ask before using).
- Bots: skill tuning feedback; next stage map sectors + base/flag play.
- v0.0.24 published (Windows only) and delivered (settings.cfg and zones/
  copied from v0.0.23). Downloads now come from
  github.com/damageinc86/subspace-eternum/releases.
- Owner is renaming his folder `Documents\Subspace Reborn` to
  `Documents\subspace-eternum` (reference folder and releases inside).
  From now on, deliver releases there; he re-adds it in the desktop app.

## 2026-12-01 — Session 6, continued: hangar fixes (v0.0.25)

Owner, after v0.0.24:
- Hangar engine sound was choppy: every frame outside a zone switched the
  thrust loop off and the hangar switched it back on, restarting it. The
  blanket switch-off is gone (each screen sets its own loops).
- Arrowing onto Local VS. froze the bar: Left/Right now carry on past it.
- Hangar bar highlight: bright neon teal.
- Found while checking: the outline timer counted below zero when the
  hangar opened (a crash in test builds; Windows builds wrapped round
  silently). Fixed with a test.
- New screenshot option `SSR_HANGAR_BAR=1` (opens the hangar's Zones menu).
- Space around the hangar: backdrop + Neptune + filament nebula (DESIGN).
  Their files are NOT in the repo (asset licence): they go in the owner's
  private `damageinc86/subspace-eternum-artwork-assets` (`hangar/`), baked
  in by the builder when the `ART_TOKEN` secret is set. Owner setting up:
  done: the key and the `ART_TOKEN` secret work; the owner uploaded the
  art through the website (Claude's GitHub app could not see the private
  repo; uploads go via the owner: files prepared in his
  `Claude outputs\art-upload`).
  Claude's copy for screenshots: `/home/claude/licensed-hangar` (outside
  the repo); the owner's source: `possible artwork and elements\Pixel_Space_Complete_Bundle`.
- Open: where the backdrop picture came from (its licence); the key's
  expiry date (art stops appearing in new builds when it runs out).
- Art repo layout: the owner's upload sits in `art-upload/hangar/`;
  `build.rs` finds `hangar/` at the top or one folder down. CI log line
  "Licensed art files to bake in: 65" confirmed. v0.0.25 ready to publish.
- v0.0.25 published and delivered to `Documents\subspace-eternum` (settings.cfg
  and zones/ copied from v0.0.24). Release log: 65 art files baked in; the
  exe holds them (~0.5 MB larger), no loose art files shipped.

## 2026-12-01 — Session 6, continued: v0.0.26

Owner: engine sound and bar fine in v0.0.25. Asked for, all done:
- Wall bounce sound in the hangar (zone rule: hard hits only).
- Local VS. button lit while its note shows (`BarState::held`).
- Neptune 25% slower (7.5 frames/s), nebula 20% slower (6.4); layout
  speeds accept decimals.
- Hangar bar: lit fill is the zone's neon green; teal only as the glow.
- "Archives & Records" renamed "Data Terminal"; its line "Save recent
  gameplay (later)" is now "Save recent gameplay video archive".
- v0.0.26 published and delivered (settings.cfg and zones/ copied from
  v0.0.25; 65 art files baked in).

Owner, end of session (2026-12-01): v0.0.26 works, SVS test zone with bots
still plays fine. **Next session (owner's pick):** a test **Trench Wars
turf flag zone** with its flag game running, with bots whose behaviour is
built from zero's bots and the reference folder (mervbot-trench turf
rules are noted in DESIGN: a touch claims after 3 s, hold 90 s, 30 s
round delay, 10 s countdown; now that the project is AGPL, ASSS code can
be used too). Start with brainstorming: map (real Trench Wars `.lvl` in
`Continuum.zip`?), settings, turf rules, bot roles (attack/defend flags),
and which map-sector pieces this needs.
- Owner renamed (2026-12-01 night) the repository to `subspace-eternal`,
  the art repository to `subspace-eternal-artwork-assets`, and his folder
  to `Documents\subspace-eternal`. All references updated; working copy's
  remote points at github.com/damageinc86/subspace-eternal.

## 2026-12-02 — Session 7: Trench Wars test zone (v0.0.27)

Owner's milestone, one deliverable (spec and plan in `docs/superpowers/`):
1. F2 roster "Team Full" view (default): Team Sort + Squad/W/L/R/Ave.
2. Attach (F7 on the selected teammate, silent refusal), every Continuum
   key and every Continuum ? command (65; offline ones work, online/admin
   ones say why not). `?kill` now toggles kill messages; old test kill is
   `?explode`. F8 Graphics = starfield + lights (a guess).
3. Doors (SVS too), turf flags, `[Periodic]` rewards.
4. Game modes as files (`crates/modes`), the library and zone crates,
   "Local Zones" group in the Zones list, "Game mode details" button.
   Trench Wars test zone: real map + settings, turf mode (3 s claim, 90 s
   hold, 40 s to the next round, countdown).
5. Trench Wars bots after zero: Base Spider/Shark/Terrier/Javelin; flag
   room finder; exact bomb-bounce prediction (`sim::weapon::project_bomb`);
   bots line up on 2-tile gaps. 16 bots: ~0.19 ms per tick; a turf round
   is won in ~3.5 min of game time in the tests.

Decisions Claude made on the owner's behalf are the "Ruling:" lines of
`.superpowers/sdd/2026-12-02-trench-turf-zone/progress.md` (git-ignored;
summarised to the owner at delivery).

Next (owner's vision, recorded in DESIGN): Crate Builder in Engineering,
Storage Depot "Deploy crate", Game Mode Editor; Terrier X-radar/entrance
rush; smoother bot driving through narrow gaps.

After v0.0.27 (same evening): owner says the TW bots must behave exactly
like zero's (they stick on walls and idle). Approved: translate zero's
movement stack and behaviour trees file by file, in a new chat — see
`docs/HANDOFF-zero-bot-port.md`. Also done: F2 roster back to
Continuum's views, Team Sort first (unreleased).

## 2026-12-02 — Zero bot port, part 1: flying

Done (from `docs/HANDOFF-zero-bot-port.md`, plan step 1):
- `crates/bots/src/zero/`: zero's movement translated file by file (map
  fit/cast rules, region registry, node processor, A* pathfinder and path,
  steering, actuator, GoTo/FollowPath with stuck recovery). Details and
  decisions in DESIGN "Zero bot port".
- Every bot now flies with it: `nodes::path_to` is zero's `GoToNode`, and
  `steer::steer` turns wishes into zero steering and presses keys with
  zero's actuator. 38 new unit tests from hand-worked zero cases.
- Checks: all workspace tests pass (lone bot of every ship from both
  starts reaches the flag room; 16-bot lineup reaches it; full turf round
  won); 16 bots ~0.32 ms per tick (release); `flight_report` test
  (ignored, prints per-ship trip time, bounces, idle time) shows 0-3
  bounces per trip (were 5-11).
- Version 0.0.28.

Next:
- Part 2: zero's behaviour-tree framework, nodes and
  `HeuristicEnergyTracker`, then the Trench Wars trees in full.
- Leftovers to remove in part 2: our old A* (`path.rs`, still used by
  two tests and `MapCache::for_radius`) and `reach.rs` once behaviours
  stop using it.
- Ask the owner: SVS bots to zero's SVS behaviours too?
- Graph build is ~0.4 s once per ship radius (first bot of that size);
  could be spread or threaded if it shows as a hitch.

## 2026-12-02 — Zero bot port, part 2: thinking (v0.0.29)

Released v0.0.28 (part 1) earlier this session; owner found Spiders still
sitting at walls. Cause (stall report): our old trees charged enemies
behind walls. Owner asked for an exact copy of zero's basing bots.

Done:
- `crates/bots/src/zero/`: tree engine + blackboard, energy tracker,
  Trench Wars zone set-up, generic nodes, the Spider/Shark/Terrier/Javelin
  trees and `BasingBehavior`, all translated from zero (DESIGN "Zero bot
  port").
- The four Base behaviours run zero's basing bot (`brain::ZeroBrain`).
  SVS behaviours unchanged (owner).
- New ignored report tests in `crates/bots/tests/basing.rs`:
  `stall_report`, `game_report`, `flight_report`.
- All workspace tests pass; clippy clean. Version 0.0.29.

Next:
- zero's command system by private message (owner: use zero's own
  commands): `!behavior`, `!setfreq`, `!setship`... with zero's
  permission levels; port zero's TW solo/team/turret behaviours for it.
- Turret picture for attached ships (Continuum `turret.bm2`).
- Remove the old `basing.rs`/`sector.rs`/`path.rs` once unused.

## 2026-12-02 — zero's chat commands and other TW behaviours

Owner played 0.0.29: "felt like the correct zero bots". Asked for bot
commands by private message (zero's own commands) and the turret picture.

Done:
- zero's command system and Trench Wars solo/team/turret behaviours
  (DESIGN "Zero bot port" > Commands). `World::change_frequency`.
- Tests: `zero_commands_by_private_message`, `every_zero_behaviour_runs`,
  chat `typed_lines_are_kept_for_listeners`, command parsing.

Next:
- Turret picture for attached ships (Continuum `turret.bm2`).
- Later: let players (not only Zone Admin) use some commands (zero's
  `[CommandAccess]` levels), when the owner asks.

Also this session (v0.0.30):
- Attached turret picture (zero's client: `turret2.bm2` on the carrier).
- Turf warps: safe zones first, then the flag room's top domes (owner).

Next (owner, 2026-12-02): brainstorm game-mode graphics (round timer,
holding-team graphics under the energy bar; .lvz-like PNGs loaded in the
Game Mode Editor; map graphics later in the map editor's "Extended
Graphics").

## 2026-12-02 — game-mode pictures (v0.0.31)

Owner published 0.0.30 and supplied the Trench Wars timer pictures and
`cntrtimer.lvz`; asked for them under the energy bar, and noticed a
repelled mine "just vanished".

Done:
- Picture packs (`modes::pack`), `.lvz` importer (`client/src/lvz.rs`),
  packs in the library, `graphics = trench` in the turf mode, turf rules
  for which pictures each player sees, drawing in the HUD
  (`client/src/hud_graphics.rs`). DESIGN "Game-mode pictures".
- Checked on a real screenshot (xvfb): red chevrons on both sides during
  a claim, the clock frozen at 01:25, placed as on the owner's Continuum
  screenshot.
- Repelled mine: not a bug; Shark mines are EMP bombs and burst with the
  purple ring. New test pins it.
- Plan: `docs/superpowers/plans/2026-12-02-game-mode-graphics.md`.
- Owner: spectators keep the bot's "other team" view (blue chevrons,
  DEFEAT): done. Turret picture is now `turret.bm2` (40 x 40 with its ring)
  game-wide, owner's choice.

Next:
- Owner to try 0.0.31 and judge the look and timing.
- Later: Game Mode Editor (link packs), map pictures in the map editor's
  Extended Graphics, matching the remaining `.lvz` anchors.

Owner tested 0.0.31: timer, chevrons, countdown, VICTORY/DEFEAT and the
turret picture "all worked great".

Next session (owner, 2026-12-03):
- Private-message commands: already in since 0.0.30 (`!behavior` /`!b`,
  `!setfreq` /`!sf`, `!behaviors`, `!commands`, `!help`; Zone Admin
  only). Walk the owner through them in the game; adjust what he finds.
- Make zero's exact Trench Wars `solo`, `team` and `turret` behaviours
  (`bots/src/zero/trench_other.rs`, reachable now only by `!behavior`)
  choosable when deploying bots (lineup / bot editor), next to the
  zero basing ones. The lineup's older "Duelist" and "Turret" are our
  own approximations, not zero's.

Owner, later (2026-12-03): wants dedicated Zone Admin menu entries
"Zero bot solo" (each bot's ship and frequency, then deploy) and "Zero bot
turret" (a whole turret team: ship types, one frequency, deploy all at
once), and mouse clicks on every Zone Admin menu entry. Next session
starts fresh from `docs/HANDOFF-zero-bot-menus.md`.

## 2026-12-03 — Zero bot menus and mouse in Zone Admin (v0.0.32)

From `docs/HANDOFF-zero-bot-menus.md`. Owner's rulings: separate pages;
solo bots keep the menu's ship and frequency; zero's bomber turrets
(Javelin, Leviathan, Shark) fire bullets and bombs while riding;
"move forward, fine-tune later" (the rest are Claude's calls, listed in
DESIGN "Zero bot menus").

Done:
- `Behaviour::ZeroSolo` / `ZeroTurret`; `ZeroBrain::starting`.
- Solo: no Warbird request, no frequency hop, detaches if riding.
- Bomber turret rewritten (`turret::bomber_fight_tree`).
- Turret teams ignore the "Bring in" pace (`lineup::plan`).
- Zone Admin: pages Bots / Zero bot solo / Zero bot turret, mouse
  clicks and wheel everywhere (`zone_admin.rs`, `main.rs`
  `zone_admin_mouse`).
- Tests: `menu_solo_keeps_its_ship_and_freq`,
  `bomber_turrets_fire_bullets_and_bombs_while_attached` (60 s: ~690
  bullets, ~650 bombs from attached bombers), `turret_team_ignores_the_pace`,
  Zone Admin page/click/wheel tests. Checked on screenshots and with real
  clicks (xdotool under xvfb).
- Owner asked about a de-obfuscated Continuum .exe in `reference\`: yes,
  useful for pointed questions via Ghidra/radare2, facts only.

Next:
- Owner to try 0.0.32: the two new pages, the mouse, bomber turrets.
- Walk the owner through the private-message commands in the game.
- If the owner adds the Continuum .exe to `reference\`, use it for facts
  our other references can't settle.

Owner tested 0.0.32: private-message commands and mouse clicks in the
bot menu "all worked great".

## 2026-12-03 — Housekeeping: roster keys, frequencies, spectating, Nightwasp bots (v0.0.33)

Done (DESIGN "Housekeeping"):
- Roster PgUp/PgDn repeat while held.
- `=123` frequency change (0-9999 under ASSS's and Continuum's rules);
  Zone Admin and Workshop frequencies 0-9999, typed or stepped.
- Spectating: ships, radar and sounds follow the watched player.
- Nightwasp for bots (`!setship 9`), `!setship S` spectates; zero's
  spectator number moved to 9.
- Fix: a zone's Nightwasp uses that zone's Spider settings.
- Continuum40.exe analysed with radare2; results in the owner's
  `reference\Continuum40-analysis\`.

Next:
- Owner to try 0.0.33.
- Continuum analysis: trace how its code reaches its message strings, so
  each rule can be tied to its function.

## 2026-12-03 — Zone Admin tree, spectators (v0.0.34)

Done (DESIGN "Zone Admin tree and spectators"):
- Spectators: spectator frequency and back (ASSS), "S" marks in F2.
- Settings' left-hand list: Zone Admin / Bot settings folders with
  neon-green arrows; pages General, Arena (notes for now), Bot settings,
  Bots, Zero bots basing, Zero bot solo, Zero bot turret, each with its
  own sets (Load replaces only its bots). Window 32 px wider.

Next:
- Owner to try 0.0.34.
- General settings: arena welcome message (owner's next idea), menu
  colours. Arena settings: ship settings files from the Engineering Bay,
  spawn spots.

## 2026-12-03 — Taller Settings, buttons at the bottom, Tab to view (v0.0.35)

Done (DESIGN "Taller Settings, buttons at the bottom, Tab to view"),
including frequency headings in the Zone Admin bot lists.

Next:
- Owner to try 0.0.35.
- Free-roaming spectator camera done (arrow keys; owner confirmed).
- Owner's standing rule (now in CLAUDE.md): raise any Continuum feature
  our build lacks in his set wording, then wait.

## 2026-12-03 — Spectator lines, basing ship link (v0.0.36)

Done (DESIGN "Spectator lines, basing ship link").

Next:
- Owner to try 0.0.36.

## 2026-12-03 — Game screen settings, respawn countdown (v0.0.37)

Done (DESIGN "Game screen settings, respawn countdown"): also team spawn
editing, typed bot names, attach messages, the Zone Admin choice
following a regrouping bot.

Open:
- Owner saw his "Solo" zero solo bot explode right after respawning while
  he spectated it (v0.0.35). Not reproduced (5 minutes of game time,
  alone and with TW base + a turret team: never under 2 s alive). Owner:
  leave it for now.
- Arena settings: team spawn editing done; ship settings files from the
  Engineering Bay still to come there.
- Banner (B in Continuum's Esc menu): own project.

Next session: `docs/HANDOFF-banner.md` (banners, and a turret graphic issue
the owner will describe). 0.0.37 was tagged `0.0.37` (no `v`).

## 2026-12-05 — Map editor foundation (review branch)

- Added a standalone Macroquad example with legacy LVL record editing, the game's tileset and font, paint/erase/pick, pan/zoom and per-cell undo/redo.
- Added byte-preservation and editing tests; no local Rust toolchain, so build and visual verification remain pending.
- Next: independent review, safe save workflow, object footprint validation and Engineering integration. See `docs/HANDOFF-map-editor.md`.
- Owner requires feature branches and open pull requests for independent review; no automatic merging.

## 2026-12-05 — Map editor roadmap extension

- Owner approved advanced tools, native map architecture, autotiling, procedural generation, image conversion and gameplay-aware validation roadmap.
- Added line, outline rectangle, flood fill, multi-cell undo/redo and a seeded mirrored room/corridor generator with preview/confirm/cancel and basic floor connectivity check.
- Pending: CI and visual review; native schema, autotiling, image import, advanced validation, safe object editing and hangar integration. PR #1 remains draft and unmerged.

## 2026-12-05 — Map editor workspace follow-up

- Owner verified the foundation editor compiles and launches on Windows; basic tools and procedural insertion worked in local testing.
- Follow-up: blank 1024 startup, bounded 512/1024 documents, centered 512 legacy export, center-preserving resize that rejects cropping or imported legacy records, right-docked 19x10 palette, separate numeric legacy IDs, clickable tools, grid toggle and separate full-canvas generation preview with independent second document.
- Limitations: two document slots only; generator is an in-window workspace, not a separate OS window; no native format or extended graphical IDs yet; resize clears history and only uses center anchor. Export uses the existing command-line output path and refuses overwrites. Generation checks floor connectivity only; no ship clearance. New code requires CI and owner testing. No simulation changes.
- Follow-up PR targets feature/map-editor-foundation, not main; keep open for independent review.

## 2026-12-05 — Eternal formats

- Owner approved .elv, .etz, .epf, .eob, .egm, .ear, .ezn, .ebt; icons deferred. Added provisional ELV v1 envelope, native canvas size, payload CRC, open/save and separate LVL export. See docs/ETERNAL-FORMATS.md. Tests written, validation pending; native layers and extended IDs not implemented. PR #2 remains unmerged.

## 2026-12-05 — Map editor asset architecture correction

Owner clarified that ordinary tilesets stay BMP; ETZ is retained only for maps using additional tiles or custom tile properties through Extended Tileset. Legacy LVZ imports belong to an independent Extended Graphics browser and convert to native EGFX on native save. Record this ruling in DESIGN before further implementation. Existing ETZ atlas and ELV v5 association code need revision, not deletion. EGFX codec, full LVZ import, artwork placement/properties, and automatic BMP/ETZ selection remain pending. PR #2 remains draft and unmerged.

Owner ruling: the official Eternal Level filename extension is `.elvl` (replacing prototype `.elv`). Continue reading earlier `.elv` files; new native saves use `.elvl`. Binary magic is unchanged.

Owner ruling (2026-12-05): a map is an arena in Subspace Eternal. Remove `.ear` from the planned file ecosystem; `.elvl` is the arena document. Keep zone organization and gameplay configurations distinct. No separate arena file or duplicate map definition is required.

Owner ruling (2026-12-05): use `.ebot` for Eternal Bot files, replacing the reserved `.ebt` extension. Preserve existing bot configuration compatibility; native migration remains subject to implementation and review.

## 2026-12-05 — Extended asset authoring (PR #2)

- The last confirmed green Windows/Linux baseline is 4728aa4 (run 47586706526). Subsequent transformations, ELVL v6 associations, coordinated sidecar saves, ETZ v2, and tile-property UI await new CI and graphical review.
- EGFX imports legacy LVZ archives and PNGs, retains source LVZ and raw placement fields, and supports a paginated browser, independent placements, opacity, animation, center rotation, scaling, selection, and placement history. Legacy activation and rendering interpretation remain unresolved; runtime rendering/collision are pending.
- ELVL v6 stores a relative EGFX reference. Native Save As writes required sidecars without overwriting existing files; failed writes attempt rollback. Missing dependencies block saving. Ordinary BMPs remain BMP; ETZ v2 is selected when an extended tile ID or a used custom tile property requires it. Tile property inspector supports collision, order, opacity, and material; reset removes override. Per-document tileset state is isolated. Tile-property edits do not yet have undo/redo.
- Next: CI corrections, tileset creation/import and property undo, actual rendering and collision integration, full graphical review, Hangar integration, and documentation. Do not merge PR #2 automatically.

## 2026-12-05 — Native arena runtime integration

- Last confirmed green Windows/Linux baseline: 242b5f1, workflow 47589379288. Subsequent ETZ v3 animation, v4 material definitions, v5 collision masks, composite artwork, native collision compilation, swept ship/projectile collision, and EGFX collision remain under CI verification. Latest preceding failed workflow 47590789864 stopped at rustfmt.
- The runtime now shares editor codecs via native_arena.rs, validates relative BMP/ETZ/EGFX/EOB dependencies (including symlink escape and size checks), compiles native tile and EGFX collision, and discovers .elvl and older .elv maps in library/maps. Zone checks and game creation call the shared loader. Native files take precedence over legacy files with the same library stem; .elvl takes precedence over .elv. Native base tileset bytes are used for the existing renderer.
- Safety gate: only 1024-square legacy-compatible native arenas may enter gameplay until native rendering, 512-square spawning, entities/sectors and objects are supported. No claim of graphical or runtime verification yet. Next: native runtime render data and above/below-ship passes, small-map spawn/radar, CI fixes and end-to-end testing. Main untouched; PR #2 remains draft.

## Legacy collision upgrade — 2026-12-05

Owner requested native collision benefits for existing LVLs without changing map structure. Added silhouette candidate scan, batch undo/redo, preview with tile-by-tile inclusion and direct non-overwriting ELVL conversion. Existing collision overrides and special legacy semantics are preserved. Custom masks trigger ETZ; no-mask conversion retains the existing BMP rules. CI and graphical verification pending.

- Owner refinement: replaced the collision-specific review wizard with a single **Update .lvl to .elvl** main-toolbar action. Automatically upgrade the full ordinary wall palette, including unused angled tiles; save an ELVL and associated ETZ when custom masks exist, otherwise BMP. Preserve original files and enable all native editing capabilities without requiring further edits. CI verification pending.

- Native in-place Save now publishes new immutable sidecar revisions before replacing ELVL; existing assets remain untouched. Active native paths are recorded on open, conversion and Save As, and retained independently per tab. Added save rollback tests. Latest preceding CI run 47594223295 failed at formatting; applied matching corrections, remaining formatting and compilation verification pending.

- Added native spawn markers and named sectors to the simulation map, connected native loading and deterministic spawn selection, and added editor labels and bot sector reports. Regression cases cover blocked markers and overlapping regions. Previous object workspace baseline passed Linux fmt/clippy/tests (47594828591); newer object browser formatting corrections applied. Current changes pending CI; reserved entity/environment semantics remain gated.

## 2026-12-06 — Map Engineering typography checkpoint (PR #2)

Owner-confirmed remaining roadmap, in order:

1. Original Subspace bitmap fonts — in progress. Short (384 x 128, 8 x 8 cells) and Huge (768 x 384, 16 x 24 cells) loaders and bounded coordinate readout exist; functional UI coverage and visual checks remain.
2. Raptor Hangar header fonts — in progress. Six 1257 x 78 sheets supplied by owner. Variable-width uppercase heading renderer, green active workspace titles, silver panel headings and fallback font implemented. Main editor and secondary tileset/object/property/file workspace titles are connected. Other colors supported by loader; their semantic assignments remain open. Actual font assets still need placement in art/fonts before visual verification.
3. Visual refinement — pending.
4. Performance optimization — pending.
5. Interactive Windows testing — pending.
6. Hangar integration — pending.

- `tools/import_editor_fonts.py` accepts the original PNG/WebP names (including (1) suffix), checks dimensions, removes black/near-black backgrounds, and writes PNGs into the ignored art/fonts directory by default. Use Python with Pillow installed. Keep original artwork and licensing separate from the source branch; the image files have not yet been uploaded. The editor remains usable with fallback typography.
- Commit f0d6893 adds heading coverage to secondary workspaces after fixing the punctuation-coordinate compilation error in 1bb9ffa. CI and interactive rendering are not yet confirmed for this checkpoint.
- Continue PR #2 on feature/map-editor-workspace. Do not create a new branch, merge automatically, or mark either font task complete without asset and visual verification.

## 2026-12-06 — Embedded typography and workspace refinement (PR #2)

Current roadmap status (supersedes the earlier typography checkpoint):

1. Original Subspace bitmap fonts — implemented; mandatory embedded artwork tests pass. Original Short and Huge PNGs reside in the private artwork repository; visual verification remains open.
2. Raptor Hangar header fonts — implemented; all six original PNGs are embedded and pass mandatory image-decoding tests. Silver panel headings and green workspace titles retain the owner-approved scheme. Visual verification remains open.
3. Visual refinement — in progress. Responsive desktop menus, contextual toolbar and status bar, Unicode-safe filename truncation preserving unsaved indicators, and unified dockable panel header styling. Header chrome changes in caa5d2c await CI and graphical review.
4. Performance optimization — pending.
5. Interactive Windows testing — pending, including visual verification of both font families, narrow layouts, docking, resizing, and middle-button canvas pan.
6. Hangar integration — pending.

- Artwork transfer blocker resolved: the owner uploaded all eight original PNGs to the root of the private artwork repository. Build-time aliases support those originals or prepared PNGs in art/fonts; no artwork was committed to the public code repository. CI requires embedded assets when the private-art token is available. Help > Font status reports actual loaded sheet counts.
- Confirmed Windows/Linux CI: 436c300 passed mandatory font asset verification; 893aaa2 passed all checks including the document-tab and contextual toolbar regressions (run 47629338747).
- Keep the existing PR #2 draft and feature/map-editor-workspace branch. Main is not to be merged automatically.

## 2026-12-06 — Performance implementation checkpoint (PR #2)

- Implemented change-driven Navigator caching; exact document dirty comparisons keyed by content revision; collision mask row-span batching; sparse low-zoom rendering with dense fallback; tileset dirty-state caching; shared EGFX serialization; cached placement order and pre-decode offscreen culling.
- Last confirmed full Windows/Linux baseline at this checkpoint: 0af7439 (Navigator caching, run 47629990889). Linux passed asset caching and EGFX regression tests at 47dcd8f; Windows and newer code remain under verification. Formatting corrections applied to offscreen culling. Do not infer frame-rate improvements from operation counts.
- Opt-in CPU diagnostic (synthetic 1024-square arena, no licensed assets or GPU needed):
  `cargo test --release -p client --example map_editor benchmark_editor_cpu_paths -- --ignored --nocapture`
  Reports dense vs cached sparse occupancy iteration and serialization vs content revision checks, with exact result assertions. It is not a GPU benchmark or an end-to-end rendering comparison.
- Remaining: bounded texture cache management, final CI, interactive Windows review (including middle mouse pan, font rendering, docking, low zoom, native/legacy saves), then Hangar integration. Keep PR #2 draft and main untouched.
