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
command line download `subspace-eternal-v0.0.N-windows-x86_64.zip` (was `subspace-reborn-...` before 2026-12-09) (repo now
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

## 2026-12-08 — Freeze investigation 3: root cause and fix

Done:
- Read the owner's freeze log: the 60-second stalls came from basing bots running a route search that can never succeed (doors shut across it) on every tick, multiplied by 25 catch-up ticks per frame. Details in `docs/freeze-investigation-3.md`.
- Bot entrance/flag checks now reuse recent answers and share a per-tick search budget; catch-up stops after 50 ms of simulation work in a frame; the route cache no longer resets on every brick countdown.
- Owner had already played SVS and Trench test zones for ~25 minutes on this branch without stutter or freeze (before these additions).

Next:
- Owner plays this build in longer sessions (30+ min, SVS and Trench, normal bot lineups).
- Later, possibly: make the region check aware of shut doors, so the hopeless search never starts.

## 2026-12-08 — Freeze fix confirmed; session log in every build

Done:
- Owner confirmed the fix: SVS and Trench, 10+ minutes active and an hour idle with bots, no stutter or freeze; bots behave normally in corridors and around the flag room, the Terrier anchor survives inside.
- Removed the experimental threaded simulation and threaded bot modes (owner's decision).
- The freeze log became a verbose session log written by every build (`logs/` next to the game, newest 20 kept): settings, events, chat, kills, errors, 10-second heartbeats with frame rate and memory, stalls, and panic reports. Standing rule recorded in `docs/DESIGN.md` and `CLAUDE.md`.
- Pull request from `video-freeze-issue-investigation-3` into `main` opened for the owner to merge.

Next:
- Owner merges the pull request after looking it over.
- Open question: none.

## 2026-12-08 — Ship settings editor with a live arena (branch `ship-settings-live-arena`)

Done:
- Design and plan agreed with the owner (see "Ship settings editor with a
  live arena" in `docs/DESIGN.md`), built task by task with tests:
  text-preserving settings files, the reference table, `conf\` sets, damage
  amounts on hit events, the preview map, the preview game, target ships,
  the Engineering entry and set picker, the settings panel, and the game
  screen integration. Checked by screenshots in a virtual display.
- Fixed on the way: `?set` (and every editor edit) no longer resets a
  zone's own team spawns.

Next:
- Owner reviews the branch and plays it (CI builds a test zip for it).
- Owner reviews friendly names, headings and units in `info_table.rs`.

Open questions:
- None.

### 2026-12-08 (later) — editor: sliders no longer wipe prizes; Esc + ship number picks the section

- Bug (owner): dragging the multifire sliders flashed item icons and multifire
  never stayed. Cause: every slider step restarted the ship (Ship::reset plus
  tick-seeded random InitialBounty prizes), wiping prize pickups such as the
  MultiFire capability. Fix: `Game::apply_start_value(kind, key)` changes only
  the edited starting value or limit (item counts, energy, recharge, speed,
  thrust, rotation, stealth/cloak/xradar/antiwarp status); everything else is
  read live. Revert undoes the changed starting values the same way.
  `restart_ships` removed. Test: `edits_keep_what_you_picked_up`.
- Note for owner: as in Continuum, multifire itself only comes from the
  MultiFire prize (greens/bounty); the MultiFire* settings tune it.
- Esc + ship number (and the Ships menu) in the editor now opens that ship's
  section (`ShipEditor::select_ship`). Test:
  `esc_ship_number_opens_that_ships_settings`.
- Open: owner hasn't chosen how to integrate the branch (merge / PR / keep).
- Same day, after talking it through with the owner: editing a setting a
  prize unlocks now gives that prize (`Game::grant_for_setting`,
  `grant_for_arena_setting`; mapping in DESIGN.md "Live edits"). Test:
  `editing_a_prize_setting_gives_that_prize`. Looked into how the Trench Wars
  file "gives multifire at spawn": InitialBounty=3 + MultiFire weight 255,
  ~88% of spawns (matches nullspace/zero; mervbot-trench gives no prizes).
- Owner couldn't find Brick Span: it was there (Abilities - Brick) but
  search only filtered the section list. Search now lists every matching
  value from every section on the right, editable there (rows carry their
  section; `set_value_in`). Test: `search_lists_every_match_on_the_right`.
- Owner's "extreme games" set has no BrickSpan: we gave 1-tile bricks, ASSS
  gives 10. Owner rule (now in CLAUDE.md): missing settings and all
  behaviour default to SubSpace/Continuum unless deliberately customised.
  Audited all ASSS server-side defaults the game reads; fixed BrickSpan,
  BrickTime, FlagReward. Open: ASSS BrickMode defaults to "VIE" style; we
  only do "lateral" (asked owner). Open: show settings a file lacks in the
  editor (asked owner).
- Owner approved: bricks follow ASSS BrickMode (VIE by default; ahead,
  lateral, cage), CountBricksAsWalls. Tests in world.rs/settings.rs.
- Owner approved: the editor lists settings a file lacks, dimmed with
  "(not activated in this config yet)"; editing adds them. BrickMode is a
  word setting cycled with - / +. Test:
  `settings_the_file_lacks_are_listed_until_set`, `steps_cycle_brick_modes`.
- Not yet: ASSS AntibrickwarpDistance (off by default).
- 2026-12-09: Engineering label renamed "Ship/arena settings editor"
  (owner): sets hold arena settings too, for `.arena` files and the future
  server. Branch still awaiting the owner's merge/PR/keep choice.
- 2026-12-09: unsaved-changes window enlarged (420x104, buttons 2x2 with
  labels centred, 2 px outlines) and given "Save as (A)": names a new set,
  Enter saves and leaves, Esc returns to the question. Tests:
  `unsaved_prompt_buttons_fit_their_labels`,
  `unsaved_prompt_save_as_names_a_new_set_then_leaves`.

## 2026-12-09 — Version reset

- Owner asked to reset the version to "v0.0.01": set to `0.0.1` (Cargo
  versions can't have a leading zero). Builds are now
  `subspace-reborn-v0.0.1-...`; count up from here (0.0.2, 0.0.3...).
  Older folders on the owner's PC are named up to v0.0.37.

## 2026-12-09 — Game mode editor (branch `game-mode-editor`)

- Designed with the owner (spec and plan in `docs/superpowers/`), built:
  Engineering → Game mode editor (`client/src/mode_editor/`), mode kinds
  `carry` / `warzone` / `turf flags` and their requirements
  (`modes::compat`), built-in modes "Standard VIE flag game", "Warzone",
  "VIE turf"; compatibility lists with reasons, compatible copies, the flag
  panel, own modes (new / rename with crate updates / description /
  delete); `[Flag]`/`[Periodic]` grayed out in the settings editor.
- Branch added to the CI packaging lines for test builds.
- Review fixes (reviewer, then tests first): numbers read as the game
  reads them, safe renames, case-only renames, a Delete button, Local Zones
  refresh on close.
- Owner's new idea the same afternoon: the Game mode editor is strictly
  for designing modes; compatibility, compatible copies and flag values
  move to an **arena builder** (pick settings + map, go in, one panel,
  then make a `.arena` holding copies of settings, map and mode). Trimmed
  the editor to modes only (compatibility rules kept, tested, for the
  arena builder); `[Flag]`/`[Periodic]` editable again in the settings
  editor until then. Branch `arena-builder` started from this point
  (owner); `game-mode-editor` stays as it is.
- Next: design the arena builder with the owner (DESIGN "Arena builder").
- Deferred minors from the review: Windows reserved names (CON, NUL...)
  accepted as names; a failed crate write leaves a rename half done; a
  broken mode's problem is cut at 51 letters; editing a broken mode's
  description starts blank; 17+ modes scroll over the list heading;
  `set_name`/`set_details` turn CRLF into LF.
- Open: `[Territory]` is in old settings files but nothing in the
  references reads it; left in the settings editor for now.

## 2026-12-09 — Arena builder (branch `arena-builder`)

- Designed with the owner (spec and plan in `docs/superpowers/`), built:
  the shared settings panel (`settings_panel/`), the Ship settings editor
  rename and section split, `.arena` packs (zip), the `maps` folder, the
  arena's live game (`Game::arena`), the arena builder panel host and its
  first window, Engineering entry and wiring. Screenshots checked on a
  virtual screen.
- Next: the owner tries a test build; then bots for arenas, zone crates of
  several arenas, and playing arenas from the Zones list.


### 2026-12-09 (evening) — flag timer, wheel scrolling

- Mouse wheel scrolls every list in the settings picker, Bot editor, Game
  mode editor and arena builder (owner's rule: every list in every menu).
  Zones menu popup still to do.
- Flag drop timer drawn top right (DESIGN "Turf flags and periodic
  rewards"). Owner confirmed `CarryFlags=1` = carry any number.
- Asked the owner: crowns (King of the Hill, `[King]`, ASSS `koth.c`) are
  not in our build yet; the spinning shield (`ssshield.bm2`) - when does
  Continuum show it? Not found in the references.
- Top-right display (`disp.bm2` + blue/green/red LED digits) and the
  Game mode details button moved right of the energy bar (DESIGN "Top-right
  display"). KOTH and modules later; spinning shield left alone (owner).
- Mouse wheel sweep finished: Zones and Ships lists on the menu bar, the
  hangar station lists, the Settings window's left list (DESIGN "Mouse
  wheel in every menu"); the rule is in CLAUDE.md. Bolder blue/green LEDs;
  arena builder window 75 % of the screen.
- Next: whatever the owner picks; open ideas: King of the Hill as a
  module, ASSS-style modules on the server, bots for arenas.

## 2026-12-09 (night) — Add Zone (branch `add-zone`, from `arena-builder`)

- Designed with the owner (spec and plan in `docs/superpowers/`), built:
  packs read from bytes and pack folders; zip zone crates of several
  arenas; playing a zone's arenas; joining arenas, `?go`/`?arena`; the
  menu bar's "Add Zone" text and Arenas list; the Add Zone window.
  Checked on a virtual screen (window empty and half made; Arenas list;
  `?go duel` entered the pack arena).
- Next: the owner tries a test build. Later: bots for pack arenas, editing
  an exported zone, online zones.
- Follow-ups (owner): `?go` alone = main arena; arena names lowercase
  without spaces; all review minors fixed (device names, scroll clamp,
  Arenas list on the current arena, packs re-checked when picked and read
  only when their folder opens, dev start tileset). Open: should the arena
  builder also make pack names lowercase without spaces?
- Remove Zone (asks first; file stays) and the Add Zone window's
  "Existing Zone Crate files" (load to change, or Redeploy); "Add Zone"
  heading over "Zone name" (DESIGN "Add Zone ...").
- Remove Zone question window sized to its text; hangar planet and nebula 15% slower (6.375 and 5.44 frames a second; speeds now kept in thousandths).
- Welcome line "Welcome to Subspace: Eternal! ..." and build zips named subspace-eternal-vX-<platform> (owner, 2026-12-09); the program inside is still subspace-reborn.exe.

## 2026-12-10 — Base Duel, Stage 1: map regions (branch `game-mode-builder-base-duel`)

- Designed Base Duel and the Game mode builder with the owner (spec
  `docs/superpowers/specs/2026-12-10-base-duel-design.md`, three stages).
- Stage 1 built (plan `docs/superpowers/plans/2026-12-10-base-duel-stage1-regions.md`):
  eLVL reader, regions kept with the map, region checks and events,
  auto-warp, the ASSS region effects on antiwarp and weapons, the session
  log lines, `SSR_SHOW_REGIONS`. Checked on a virtual screen with the
  owner's `bdeg.lvl` (EG1_0 tinted and named).
- Next: Stage 2 plan (Game mode builder, Base Duel rules), then Stage 3
  (stats), then one review of the whole branch and a test build.

## 2026-12-10 — Base Duel, Stage 2: Game mode builder and rules

- Built (plan `docs/superpowers/plans/2026-12-10-base-duel-stage2-builder-rules.md`):
  the Base Duel mode file and map fingerprint, the `_0`/`_1` scan (48 bases
  on `bdeg.lvl`), the rules engine (`.startbd`, tags, wipes, 5 by 2), the
  arena builder's map filter and pack check, and Engineering → Game mode
  builder. Checked on a virtual screen: scan listed 48 bases; `.startbd`
  warped the ship onto base 38's pad with "Base 38   0 - 0" top right.
- Owner: Game mode editor stays in Engineering (builder inserted above it).
- Next: Stage 3 (stats recorder and the "Stats for last round" window),
  then the whole-branch review and a test build.

## 2026-12-10 — Base Duel, Stage 3: stats

- Built (plan `docs/superpowers/plans/2026-12-10-base-duel-stage3-stats.md`):
  damage events carry the shooter; the duel reports tags and match wins;
  the stats recorder (rounds and matches, every legacy column, highlights;
  R and KPM check against the owner's screenshot); the "Stats for last
  round" button and window with three tabs. Checked on a virtual screen.
- CI: GitHub's clippy is newer than this workspace's (which can't update);
  it flagged `chunks_exact`, fixed. Builds on the branch pass.
- Next: one fresh review of the whole branch, fixes, then the owner's test
  build.

## 2026-12-10 (evening) — Base Duel merged; HUD follow-ups (branch `base-duel-game-mode-timer`)

- `game-mode-builder-base-duel` merged into main (#11). After the owner's
  tests: three-column builder with settings files, no flags / no warping in
  Base Duel, greens in both builders, wipe = whole team in its `[Spawn]`
  area.
- New branch: counter-digit countdowns (yellow), round clock under the score,
  Raptor Hangar announcements, "Stats for last match" (Last match first,
  shown 5 s after a match).

## 2026-12-15 — Base Duel HUD corrections (branch `base-duel-game-mode-timer`)

- Done (owner): winner announcements are drawn from the Raptor Hangar gold
  character sheet (`assets/fonts/raptor_hangar_gold_large_sheet.png`,
  `client::raptor_sheet`, glyph table + tests) at twice the sheet's size,
  shrinking only if the window is too narrow; the `.ttf` was removed. The
  round clock is drawn in the Continuum font, yellow, under the score line.
  Countdowns keep the yellow Trench Wars counter digits.
- Next: owner tests the build; merge on request.
- Owner correction (same day): the announcement was too big. Now centred,
  at 2/3 of the sheet's size (crisp 2-pixel blocks, about a third of the
  screen wide), its top 24 px under the countdown digits' bottom
  (`raptor_sheet::announcement_top`, tests).

## 2026-12-15 — #17 merged; hand-off

- Base Duel screen follow-ups merged as #17 (cc4fbd0); the owner squashed
  and merged it himself on GitHub.
- `docs/HANDOFF.md` rewritten for the next chat: the owner wants to fix
  another agent's branch.

## 2026-12-12 — Per-arena extended graphics pilot

- Added a folder and PNG picker after the Base Duel scan. The map keeps its
  own selection under the local library and the flying test draws it below
  ships at the scanned warp-in points.
- The Windows test package includes the supplied Deva sheet as a transparent
  PNG. The artwork stays with the test package. Zone themes and exporting
  graphics with arena packs are follow-up work.

- After the first Windows test, the owner asked to start with a general
  **Edit Extended Graphics** button. The picker now shows the current
  game mode's assignments after the user selects an image. Base Duel
  offers Warp-In in this phase.

## 2026-12-15 — Redo of the other agent's lost work (branch `extended-graphics-new-attempt`)

The owner's ChatGPT session on `extended-graphics-per-arena` made five
commits that never reached GitHub. Rebuilt here from GitHub's
`extended-graphics-per-arena` (dba7406) with `main` (#17) merged in:

- **Game mode builder lists only Base Duel** again (as #15 had it); the
  Arena Extended graphics editor still lists every mode.
- **Resolution** (Video): choosing a size leaves Fullscreen / Fullscreen
  windowed and applies at once (the owner's "resolution doesn't switch").
  On Windows the game is now DPI aware, so a preset is that many real
  screen pixels at any display scaling (before, Windows blew the window
  up and blurred it at 125%/150%); the window is centred and shrunk to the
  largest preset that fits the screen. The log says "window resized to".
- **Hangar 18 pixel art**, animated, drawn in whole screen pixels per art
  pixel, walls traced from the picture, crates/lockers/console solid,
  new parking spots and station labels (`assets/hangar/`).
- **Nebula**: dark_nebula (Pixel Space) instead of filament, same place
  and speed. Licensed: the frames are in
  `reference\Claude outputs\upload-to-artwork-repo\hangar\nebula\` on the
  owner's PC, for the owner to upload to the private art repository
  (this session has no access to it).
- Not verifiable here: the DPI and resize behaviour on Windows (Linux
  builds and CI only). Ask for the session log if the window misbehaves.
- Open: at 1920x1080 the new hangar fills the screen, so the nebula's old
  spot (1735, 540) is mostly behind the right door. Asked the owner where
  it should go.

## 2026-12-15 (later) — Owner's follow-ups on `extended-graphics-new-attempt`

- Dark nebula frames committed to the private art repository
  (`art-upload/hangar/nebula/`, cut from the owner's sprite sheet); CI
  bakes 65 licensed files.
- Save mode over a taken name: overwrite question; Yes updates every arena
  pack (and zone crate copies) holding the mode (`files::overwrite`,
  `manage::update_mode`).
- Base Duel modes record settings folder/file and maps folder; the arena
  builder fills and locks them.
- Hangar: bottom on the window's bottom; ships at in-game size (clicks
  match the bigger ships).
- Game mode builder and graphics editor open with nothing chosen (owner);
  the shared selection file is gone. Opened Base Duel packs lock their own
  settings and map; older Base Duel modes say to overwrite them (owner did,
  it worked).

## 2026-12-15 (evening) — Extended graphics travel with the game mode

Spec `docs/superpowers/specs/2026-12-15-extended-graphics-travel-design.md`,
plan `docs/superpowers/plans/2026-12-15-extended-graphics-travel.md`.

- Done: assignments saved as `graphic` lines in the game mode file;
  `.arena` packs carry their map's PNGs (`extended/` in the zip) and zone
  crates carry the packs; graphics drawn in every test arena, the arena
  builder and zones (`client/src/extended.rs`, `ArenaGraphics`).
- Graphics editor: [Edit Extended Graphics] enters the test arena at once,
  live refresh, [Clear All Assignments] then the Save question (Yes saves
  into the mode and updates packs and crates; No keeps editing); leaving
  with unsaved assignments asks first; built-ins and the template save an
  own copy "<mode> - <map>".
- Arena builder: a Base Duel fork follows a new settings file saved there;
  an opened pack lists only its own game mode.
- Earlier this evening: every countdown under the energy bar with leading
  zeros; the window above the menu bar and the chat under it, wiped on
  leaving a test arena; the save-new-settings windows sized to their
  sentence, and the new file saved beside the one it came from in `conf\`.
- Tests: `owners_flow_graphics_reach_the_zone` walks the owner's whole
  flow (doors in a new settings file → fork → graphics Yes → pack → zone on
  a PC without the pictures folder).
- Next: owner tries the test build; moving countdown timers is later work
  (owner).
- Later: every editor's menu bar shows only Ships and To Hangar (owner:
  Arenas, Zones and Options are for the hangar and zones).
- Later: the graphics editor fills in (and locks) the settings and map a
  Base Duel mode was linked to; the graphics window no longer closes on Esc
  while flying (owner saw it change after `.startbd`; not reproduced here —
  ask for the session log if it still happens).

## 2026-12-16 — Base Duel bot teams (branch `base-duel-bots-behavior-test`)

Spec `docs/superpowers/specs/2026-12-15-base-duel-bots-design.md`, plan
`docs/superpowers/plans/2026-12-15-base-duel-bots.md`; DESIGN "Base Duel
bots".

- Done: a new bot set (`bots/src/baseduel/`): anchor and rusher brains
  after My-Marvin's Devastation Base Duel bot (facts only: no licence) on
  our zero parts; the match shares its base with the bots; Bots section in
  the Game mode builder; `sim::weapon::project_bullet`; log lines.
- Tests: every node; `bots_alone_play_a_match_on_bdeg` (3 v 3 on bdeg to a
  winner, tag and wipe rounds; client crate); `match_budget` (ignored,
  timing: 0.38 ms a tick for 16 bots); `watch_a_match` (ignored,
  diagnostic print of every bot's state).
- Found while testing: rushers froze turning toward enemies behind walls;
  dead bots froze when F7 was refused for low bounty; last bots on both
  sides held back forever. All fixed with tests (see DESIGN).
- Next: owner plays with the bots in the Game mode builder on his bdeg
  settings and says what to tune (hover distances, anchor distance,
  greens). Bots in arena packs later.
- Open: the match test copies a field of greens round the middle; the
  owner's real `[Prize]` settings may differ.

## 2026-12-16 (later) — Base Duel bots rebuilt as a faithful Marvin copy

Owner played the first version: "not even close" (anchor flew into
danger, no shot judging, poor base pathing) and asked for "the entire
marvin stack as a faithful copy", with bots "auto-prized" to attach at
once, then (07:02) that Marvin's energy cheat be kept too. Spec
`docs/superpowers/specs/2026-12-16-base-duel-bots-marvin-port-design.md`,
plan `docs/superpowers/plans/2026-12-16-base-duel-bots-marvin-port.md`.

- Done: Marvin's ray casts, areas with outer walls, path graph and A*,
  base route search, steering, aiming, influence map and the whole
  Devastation tree (incl. warp-home); auto-prize (bounty always, full
  energy at the attach press); first version's extras removed;
  `sim::weapon::project_bullet` removed again (sim as before the branch).
- Tests: every piece against small maps, closed-loop flying in the sim,
  whole-match test (3 seeds, an hour each: 4 rounds, tags, nobody stuck),
  `match_budget` 16 bots 0.39 ms a tick. Graph build ~0.4 s once per ship
  size (logged).
- Rulings: middle = `[Spawn]` centre; Normal and Hard play Marvin's normal
  bot (Easy = Nerf); match test asks for rounds, not a winner (Marvin's
  rounds are long); "stuck" log skips safe tiles; Marvin's ~60-a-second
  turn budget kept while keys are decided 100 times a second.
- Deferred (review minors): `GetMaxSpeed` lacks Marvin's gravity term;
  in-middle hover reads the enemy's true energy; graph built on the game
  thread (one ~0.4 s pause); attach target recomputed every tick.
- Next: owner plays in the Game mode builder and says what differs from
  Marvin in a real Devastation duel.

## 2026-12-16 (07:40) — Anchor safety, anchors never still, rushers apart, 5 v 5 defaults

Owner's playtest (07:29 log): "way better", but anchors died too easily
(team wipes), rushers bunched, an anchor sat on a corner. No live code in
the reference folder judges safety better (Marvin's live anchor is what we
had; zero's Devastation anchor tree is empty; other bots have no base
duel). He chose Marvin's switched-off ideas (enemy gun reach, team
threat, ships as danger), a rushers-apart rule, "anchors cannot sit
still", and 5 v 5 Terrier/Spider defaults. All in DESIGN "Base Duel bots".
Tests: anchors keep moving on their tile, at a corner and in a corridor
without creeping forward; rushers on one spot part; 5 v 5 bot-only: 1
anchor death in 10 minutes (`anchor_deaths`, ignored diagnostic).
Open: bot-only rounds are now long (about one an hour); watch real games.

## 2026-12-16 (11:50) — Lag attaching, `!lagattach`, wall-feeler fix

Owner: "that performed much better"; asked about "lag attach" in the
reference folder (found: Marvin's `AllowLagAttaching` + `!lagattach`,
zero's 0.7 s `kLagAttachTime`, ASSS `PAttach` not checking for death) and
chose to replicate it with `!lagattach on/off`. Done in the game
(`sim::attach`) and the bots. While testing, a bot-only match showed an
anchor wedged on a wall: Marvin's wall feelers pulled it in (fixed, test
`avoid_walls_never_pulls_into_a_wall`). Diagnostics added (ignored tests):
`stuck_bots`, `anchor_deaths`.

## 2026-12-16 (14:00) — League play from the bdl finals replay

Owner asked me to watch the bdl finals replay (Exile v Tycoon, 5-1) and
propose behaviour; then: "please initiate all the proposed changes 1-7".
Measured from the replay's recorded tracks and 38,500 shots (in the
browser), then built: anchor distance 30 along / 28 straight / back off
inside 15; anchor bombs from 27 tiles every 3 s and guns while reloading;
anchor backs off facing the enemy; anchor mines every 30 s; rusher spacing
5; rusher hover just inside gun reach, staggered per bot, a bomb every
sixth shot, repel when low and close. No change to re-entry (ours is
faster than the humans'). Rulings: rushers press in to 7 tiles when they
outnumber the enemy in the base (rounds had stopped), and never back into
a wall to keep their distance (a one-hour standoff on SVS settings).
New ignored diagnostic `replay_stats` prints the replay's numbers for our
bots (`BD_LEAGUE=1` for league settings). Details and measurements in
DESIGN "Base Duel bots".
Open: rounds in bot-only matches are rarer than the league's (2-3 an hour
vs 8; our bots re-attach instantly, which makes wipes hard); rushers still
sit closer to each other and to the enemy than league players; anchors
nearly still ~14% of the time (league 3-14%). Owner to playtest.

## 2026-12-16 (14:45) — League play reworked as enhancements

Owner: anchors hovered round their own warp-in tile; "enhance our last set
of behaviors ... not completely replace them"; mines must go where the
league anchors put them; "go back to our previous rusher movement as
well". Done: anchor and rusher movement back as before (Marvin's 45-tile
hold, 7-tile rusher hover); kept anchor bombs/guns, facing the enemy only
while backing off, rusher bombs/repel/spacing. Mines re-analysed in the
replay (where and when each was laid) and rebuilt: open rooms/junctions,
enemy unseen 14-40 tiles off, pairs, 45 s apart. See DESIGN.
Open: anchors die much less, so bot-only rounds are rarer (owner to
decide whether that's wanted); owner to playtest.

## 2026-12-16 (15:20) — Anchors attach to living rushers, last stand, faster travel

Owner's 14:10 log: wiped the enemy bots while their anchor sat in the
middle; "Alpha attaches to Alpha" lines. Cause: the attach choice could
pick a dead teammate or the bot itself; fixed (tests). Owner: anchors hold
their own warp-in tile as a last stand; bots too slow through the base;
keep rushers 5 apart. Done: last stand; corners passed at speed, thrust
while turning, side wall feelers no longer brake, afterburner on clear
ways and for a retreating anchor. `replay_stats` now measures travel
speed; league settings include the replay's ship speeds. See DESIGN.
Open: travel still slower than league players (~8-9 vs ~15 tiles/s free;
fights ~6-7 vs ~11). Owner to playtest.

## 2026-12-16 (18:45) — Extended graphics live in the arena pack

Owner: the graphics editor made a new game mode ("Warzone - redstar", "...
2") for every graphics setup; graphics belong to one arena, so they should
live in its pack. Brainstormed, design and plan approved (approach A:
the editor lists packs). Done on branch `pack-extended-graphics` (tests
first, screenshots at 1200x650 and 1920x1080): packs carry `graphics.txt`;
arenas from packs draw it; the arena builder, pack rename and mode
re-saves keep it; building a pack copies a mode's old lines; the editor
lists packs, flies one and saves into it and its zone crate copies, never
into a mode. See DESIGN "Extended graphics live in the arena pack".
Open: the linked-mode fill-in code no longer runs (could be removed);
the owner's old "<mode> - <map>" modes can be deleted in the Game mode
editor.

## 2026-12-16 (20:00) — Graphics editor follow-ups, menu hover, Arenas list, Base Duel bots page

Owner: [No] on the save question returns to the pack list (done); remove
the old mode-based graphics editor code (done: mode columns, linked
fill-in, old side folder, Game mode builder keeping graphic lines,
`modes::graphics_saved`); show the picture at least 3/4 size (now its own
size, shrunk only to fit); highlight what's under the mouse in every menu
(builder windows, pack/sound/banner windows, stats tabs, Zone Admin rows);
Arenas list 15 rows, clear of its button; "Base Duel bots" page in Zone
Admin and a built-in "Base Duel bots" set in the Bot set editor (Game mode
builder names its bots from it). All on branch `pack-extended-graphics`.
## 2026-12-16 (16:45) — Arena builder: Overwrite existing file, flag wait at once

Owner: no flags in the arena builder for any flag mode. Cause: not a break;
`EnterGameFlaggingDelay=12000` (SVS) hides flags for 2 minutes after
entering, as Continuum does, and the builder's chat is off (as in the ship
settings editor), so `?flags now` can't be typed there; builder edits never
went back into the original `.conf`. Owner chose: an "Overwrite existing
file?" button beside Save as, with "Overwrite existing file? [Yes] [No]",
and wait edits taking effect at once. Done on branch
`arena-builder-overwrite-flag-wait` (tests first, screenshots checked at
1200x650 and 1920x1080). See DESIGN "Arena builder".
Open: chat in the arena builder (offered, owner didn't ask for it).

## 2026-12-16 (17:00) — Overwrite leaves nothing unsaved

Owner: after Yes on "Overwrite existing file?", Exit still asked about
unsaved changes and the name kept its `*`. Fixed (tests first): with no pack
open the edits now count as saved; with a pack open its copy still needs
Save pack, and the status line says so.

## 2026-12-16 (17:05) — "Save (Overwrite existing file)" when leaving

Owner: the unsaved-changes question's Save should be "Save (Overwrite
existing file)", the rest unchanged. Done (tests first; screenshots at
1200x650 and 1920x1080): for an arena with no pack yet and a settings file
of his own, Save (or S) writes over that file and leaves. With a pack open
or built-in settings, Save stays as before.

## 2026-12-22 — Warzone bots: navigation inside bases (branch `warzone-flagging-bots-v1`)

Owner asked for a major tuning of the Warzone Flagging bots (branch begun
with another agent; that chat couldn't be opened) and sent his `redstar.lvl`
with two bases marked (`BM_01`/`FR_01`, `BM_02`/`FR_02`). Measured with 16
bots on it, `redstar-sscb.conf`, 8 flags, dropped flags stay the team's:

- Before: carriers stopped at the mouth, none ever reached a flag room;
  both teams used base 1; no attaches. Cause: routes were only looked for
  through doors open at that moment, and forgotten at every door change.
- Now: solo flights mouth to flag room and back all arrive (base 1 about
  130 s, base 2 about 75 s: `real_map_flights`, ignored test); 8-minute
  match: carriers in their flag rooms 683 bot-seconds (was 0), 66 attaches,
  hunters still 5% of the time (was 46%). See DESIGN.
- Next (proposed to the owner): Base Duel's anchor and rusher fighting
  inside bases, zero's fighting in open space (bots still fire about once
  every 30 s, ordinary bots every 2 s), gathering several flags per trip,
  regrouping attacks, layered defence, plain team-chat replies.
- Open: no team won in the last matches (flags are held until
  `FlagDropDelay`, 4 minutes on Redstar, and attackers rarely take a flag
  room); the map isn't in the repository (ask the owner first).

## 2026-12-22 — Warzone Flagging: fighting and teamwork

Done (branch `warzone-flagging-bots-v1`):
- See "Warzone Flagging bots: fighting and teamwork" in `docs/DESIGN.md`.
- Bot-only matches, 8 against 8, on the owner's marked Redstar map with
  Redstar's settings (8 flags, 4-minute flag timer), four of 30 minutes each:
  two won, two undecided at the end; 459-664 kills a match; no quiet spells.
  Bots cost 0.2-0.35 ms a tick.
- Found in those matches and fixed: a homeless carrier's team claiming and
  losing a base twice a second; defenders and attackers trading places in a
  corridor for nine minutes; a team splitting between two bases with every
  flag in hand; a whole team sitting in a second base.

Next:
- The owner's impressions from playing; tune from there.

Open questions:
- What "swinging" means to the owner (no reference file defines it).

## 2026-12-22 — Warzone Flagging: defence in depth, attach orders

Done (branch `warzone-flagging-bots-v1`), both from the owner's play test:
- A team with every flag holds the corridor in lines and falls back line by
  line (`warzone_lines.rs`); guards no longer circle their posts (7 full
  turns in 15 s before).
- A teammate told by name to attach does so whatever his job, and stays on
  until "detach" (he used to launch off again after a few seconds).
- Four 30-minute bot matches on the owner's Redstar map: two won, two open;
  506-731 kills. The entrance was often reached by the enemy before the
  guards sent there: it is a minute and a half from the flag room.

## 2026-12-22 — Warzone Flagging: both teams at once, early entrance guards

Done (branch `warzone-flagging-bots-v1`), from the owner's play test:
- Both teams come in on the same tick (they came one every 3 s, all of
  frequency 0 first: 45 s for 16 bots).
- Two pilots man the entrance from three quarters of the flags on.
- Four 30-minute bot matches on the owner's Redstar map: three rounds won in
  two of them, two matches without a win. Two guards slow a full attack at
  the entrance, they don't stop it.

## 2026-12-23 — Warzone Flagging: forecast, dodging, fire control

Done (branch `warzone-flagging-bots-v1`); see "how a pilot thinks" in
`docs/DESIGN.md`:
- New against the previous bots, 8 against 8, sides swapped, 20 minutes each:
  479 kills to 170.
- A guard on Redstar against a still shooter with perfect aim, 112 duels:
  109 won, 3 lost (before: 61 won, 19 lost, 32 in which he did nothing).
- Bot-only matches of 30 minutes on Redstar: about half to one and a half
  rounds won per match. Once in the last six, attackers waited some 15 s at
  the enemy's mouth; cause not found.
- Found on the way: pilots holding a distant fight flickered on the
  afterburner and burnt half their energy standing still.
- Bots cost about 0.7 ms a tick (was 0.2; the limit is 2).

Next: the owner's impressions; rockets, portals, cloak and antiwarp.

## 2026-12-23 — Warzone bots: base watch, calls, cloak and portals

Owner: every bot followed the flag carriers into the flag room and set up the
defence only when the flags had dropped; and they should use cloak, stealth,
antiwarp and portals.

- Up to four pilots without flags hold the entrance and middle from the
  moment flags come home. Non-carriers in the flag room 45-90 s after a
  carrier is inside: 1.6-1.9 before, 0.2-0.9 in six 30-minute matches; at the
  entrance and middle 0.2-1.5 before, 2.1-3.4 now.
- The middle supports the entrance; team chat calls; bots no longer see
  hidden ships; cloak, stealth, X-radar, antiwarp, portals (see DESIGN).
- Six headless 30-minute matches: three wins in them, 0.38-0.48 ms per tick.
  Portals were mostly used to escape; going home by portal to a raided base
  is rare, as those away have mostly died and lost their portal.
- Open: should the game itself forbid warps within 70 tiles of the start (a
  region in the map)? What "swinging" means. Rockets are not used.

## 2026-12-23 — Warzone bots: making a stand, and raids

Owner: defenders ran all the way to the flag room instead of holding, also by
attaching to teammates further in; and nobody went for the enemy's base while
most of the enemy was attacking.

- Causes: one enemy 40 tiles past a line broke it for everybody, the next line
  was up to 500 tiles away, and nobody counted as holding it while running.
  Attackers existed, but were stuck behind the enemy in their own corridor.
- Now: stands, hunters, rotation, no attaching inward, raids (see DESIGN).
- Two 30-minute matches each, old against new, same seeds: deepest attacker on
  average 37-41 % of the way out, now 50 %; somebody of ours in the enemy's
  base while half of them are in ours 0-4 % of the time, now 55-56 %.
  Matches are won now (one each) where the old ones had no winner.

## 2026-12-23 — Warzone bots: the captain

Owner: "a decent round, but still not very dynamic", with the session log of
that round (`egfl`, four bases, ten flags) and two old strategy guides.

- The log: two minutes without a kill while nearly everybody sat at home, five
  to seven bots after the same enemy, a fifth of the job changes undone within
  a second, both teams claiming and losing the same base every few seconds.
- Now: plays, digging in, warping out, light guard, flanking, mines, greens,
  rockets, "how is base?" (see DESIGN).
- The headless matches had no greens until now; they do now.
- Same two 30-minute matches, old against new: time in stretches of over 20 s
  without a kill 1034 and 936 s, now 715 and 683 s (617-852 s in six matches);
  the longest 249 and 194 s, now 103 and 95 s; four or more after one enemy 47
  and 73 s, now none.
- Not tested on `egfl` itself: that map is not in the reference folder.
- Still quiet at times: carriers wait 170-240 s for their flags to drop, and
  a corridor of 1000 tiles takes over a minute to fly.

## 2026-12-23 — Warzone bots: `egfl`, and the guides put to the test

- The owner sent `egfl.lvl` (not in the repository). All four bases are found;
  30-minute headless matches there have wins, no herding, 330-760 s in lulls.
- The guides' remaining ideas were tried team against team there, four
  matches each (one team with it, sides swapped). Striking thin bases: kills
  1684-1635, 57 % of the flags. Getting out when alone: 1664-1589, 52 %. Both
  kept, though two unchanged matches differ as much by chance. Greening after
  each death: 1463-1387 but 43 % of the flags, worse in all four: not here.
  With 5 instead of 40 starting greens it was even (two matches).
- About 140 attaches in ten minutes are refused because of enemy antiwarp:
  as in Continuum.

## 2026-12-23 — Warzone bots: overview written, pull request

The owner: "that seemed to play a lot better than before". History, choices,
state and what is left are in `docs/WARZONE-BOTS.md`. He squash-merges.

## 2026-12-23 — Warzone match tester

The owner merged the Warzone bots (#25) and wanted the program that plays and
measures bot matches kept, cleaned up: `crates/bots/examples/warzone_match.rs`,
guide in `docs/WARZONE-MATCH-TESTER.md`. New in the bots' code: `trial::on`
(an idea for one team only; always off in the game) and `Runner::warzone`.
Found with it, not solved: a rare match that goes to sleep, see "Known weak
spots" in `docs/WARZONE-BOTS.md`.

## 2026-12-22 — Leftovers list

Owner: keep every question still waiting on him, from any point in the
project, in one document, add to it over time, and report from it when he
says "work on leftovers". Done: `docs/leftovers-to-be-considered.md`; rule in
`CLAUDE.md`. (Written on its own branch, #24; merged with the entry below.)

## 2026-12-23 — Warzone bots paused, hand-off for LAN play

The owner: the Warzone bots will be revisited later; next is LAN
functionality, in a new chat.

- `docs/WARZONE-BOTS.md`: "When we come back to these bots", with everything
  known about the match that went to sleep.
- `docs/HANDOFF.md` rewritten for LAN play: what is decided, what the code
  has and lacks, the three ways to share a game, questions for him. It takes
  over what was useful from the open pull requests #19, #23 and #24.
- `ci.yml` makes test downloads for a branch named `lan-play`.
- Nothing in the game itself changed.

Next: a brainstorm with him about LAN play.

## 2026-12-23 — LAN play: brainstorm and design

Branch `LAN-functionality-test` (owner's name). He chose fights the Continuum
way and "keep both" for downloads, and wants joining to rebuild the host's
folders 1:1. Read for it: the snrrrub papers, ASSS (`game.c`, `arenaman.c`,
`net.c`), nullspace's `PlayerManager` and `Connection`. Nothing in the game
changed yet.

Next: his approval of
`docs/superpowers/specs/2026-12-23-lan-play-design.md`, then the plan for
stage 1. Open: leftovers Q16.

## 2026-12-24 — LAN play stage 1: two ships

The owner approved the design, with changes: a beacon runs a crate as it was
made, every arena keeps running, too much lag means spectator. Built after
`docs/superpowers/plans/2026-12-23-lan-stage1-two-ships.md`:

- `crates/net`: messages, QUIC connections (`quinn`), discovery (UDP 7649),
  clock reading, and a network in memory for tests.
- `crates/server`: `Room` (the zone, ticked by hand) and `Beacon` (one on its
  own thread, first free UDP port from 7650).
- `sim::remote`: ships flown on another computer. `tests/unchanged.rs` pins a
  two-minute fight recorded before the change: playing alone is the same.
- `client/src/lan`: beacons, Local VS., the session, dialogs. `Game::lan` is a
  bare arena: no greens, doors open, no flags, mode or bots.
- Hangar: Deployment has "Deploy LAN beacon" and "Currently deployed LAN
  beacons [#]"; `Panel::List` is a scrolling list for these and Local VS.

Measured in the tests: the other ship is at most 2 pixels off without delay
and 20 with 150 ms each way, 5 % loss and jitter; exact when coasting. Two
copies of the game on one computer saw each other.

Developer options: `SSR_LAN_NAME`, `SSR_LAN_DEPLOY=svs`,
`SSR_LAN_JOIN=127.0.0.1:7650`, `SSR_LAN_SPOT=x,y`, and `SSR_LAN=station|deploy|
beacons|shutdown|local|name|address|firewall|quit|note` (a window).

A fresh reviewer checked the branch; everything he found is fixed, except that
a dead ship isn't hidden on the others' screens yet: nobody can die in this
stage, stage 2 must do it. Not tested: anything on real Windows networks.

Next: the owner's test on two computers (`docs/LAN-TEST-GUIDE.md`), then the
plan for stage 2 (fighting).

## 2026-12-24 — First test on two computers

The owner's two Windows computers found each other and saw each other fly.
One join was refused with "The beacon answered something this game can't
read.": positions (datagrams) can overtake the welcome (a stream), about one
join in ten while somebody flies inside. The joiner now passes over them
(`Lan::poll_joining`; two tests, one joining a busy beacon 100 times). Rule for
later stages: **a datagram may arrive before any reliable message sent earlier.**

Next: the rest of the owner's test list, then the plan for stage 2.

Renamed (owner, 2026-12-24): the programs are `subspace-eternal`,
`subspace-eternal-server` and `subspace-eternal-directory`, and the window says
"Subspace Eternal". Older entries keep the old names.

## 2026-12-24 — LAN play stage 2: the whole game in the built-in zones

The owner's two-computer test of stage 1 worked. He asked for everything next:
"full gameplay". Built after
`docs/superpowers/plans/2026-12-24-lan-stage2-full-play.md` (the design's
stage 2, and stage 4's flags, modes and bots, for SVS and Trench Wars):

- `sim`: `World::role` says who decides; `World::sent` holds what the others
  must hear; `remote.rs` plays what came from them. Alone nothing changed
  (`tests/unchanged.rs`).
- `net`: protocol 2, with shots, deaths, greens, doors, bricks, riding, flags,
  points, warps and rounds.
- `server::Arena`: the room asks it about the game. `lan::host::Host` is that
  arena: a whole `Game` without a screen, on the beacon's thread. After each
  tick it tells what differs from what everybody was told last, so nothing
  can be forgotten, and a newcomer gets all of it.
- `lan::wire` turns world into messages and back for both sides.
- `modes::turf::View`: a round others can watch.

The tests play whole games over the network in memory: a duel, flags, greens,
bricks, doors, riding, and Trench rounds with sixteen bots, also with 80 ms
each way and 5 % loss; `Lan::agree` compares every computer with the beacon.
Two real copies of the game in one Trench beacon logged the same 82 kills in
the same order.

A fresh reviewer found four serious things, all fixed with tests: taking the
same ship again told nobody (`Player::entries` counts now); one bad message
could stop a beacon; after a stall old shots arrived in a heap; bricks could
be missing on one computer. Greens and bricks now carry the server's time when
they end, and what depends on the clock waits until it is read. The beacon
weakens shots to what the ship can have. Put off: L16 in the leftovers.
Asked about kill points.

Next: the owner's test (`docs/LAN-TEST-GUIDE.md`), then stage 3 (own crates and
the exact copy of the host's files).

## 2026-12-24 — Kill points

The owner said yes: killing somebody scores as in Continuum, alone and in LAN
games. After ASSS's `points_kill.c`; details in `docs/DESIGN.md`, "Kill points".
`tests/unchanged.rs` leaves points out of its fingerprint now; with that, its old
number still holds, so nothing else changed. Asked: Q17 (bounty for kills) and
Q18 (wins and losses).

He said yes to both: the killer's bounty grows, and wins and losses count. The
full score table's R and Ave were placeholders and follow the original now.
Protocol 3. `tests/unchanged.rs` runs with the bounty growth off and still gives
its old number.

Then flaggers on the radar (yes too): red enemies and bigger dots, as nullspace
and zero draw them. Asked: Q20 (target bounty).

Then the target bounty (yes): `?target` now changes the radar, and starts at 20.

Then your team's flags on the radar (yes): they flash red and orange.

Then your team's decoys on the radar (yes): they are brown.

Then the rest of the radar: bombs and mines flash grey, explosions leave a red
flash, the portal is a circling white pixel (yes to all). The radar keeps SVS's
zoom in every zone (his decision).

The owner tested the LAN beacon on two computers: it "worked great"; both could be
killed and the kill gave points. He couldn't deploy bot sets as the host: L17.

## 2026-12-24 — The host's bots in a LAN beacon

He said yes to building this before own crates. Zone Admin (without Arena settings)
and `?bot` work for the host of a beacon: `lan/orders.rs`, protocol 4. Tested with a
host who edits while the bots come in, renames, moves, calls back and deletes them,
leaves and returns, also over a bad connection; a guest's orders are refused. In two
real copies, ten bots came in on both screens (SVS takes six a team).

Developer option: `SSR_LAN_JOIN` with `SSR_LAN_DEPLOY` joins as the host.

Next: stage 3 (own crates and the exact copy of the host's files).

## 2026-12-24 — LAN play, stage 3: the player's own zones

After long tests on two computers ("working perfectly") the owner asked for this.
Plan: `docs/superpowers/plans/2026-12-24-lan-stage3-own-crates.md`; what it does:
`docs/DESIGN.md`, "The player's own zones over LAN". Protocol 5. This also finishes
stage 4 (Base Duel, several arenas with `?go`, extended graphics).

Tests compare the joiner's folders with the host's file by file, go through each row
of the design's table, give the player something else under every single name, break
off and damage downloads, and play a whole Base Duel match over a bad connection.
Two real copies did the same with a zone of three arenas.

A fresh reviewer found ten things, all fixed: closing the game while files were being
placed, files with built-in names, picture sizes inside a crate, two host folders
meeting in one place, dying just as a Base Duel round starts, and smaller ones.

Next: the owner's test (`docs/LAN-TEST-GUIDE.md`). He settled L17 (not wanted) and put
off the lag limits (L19), and asked for a proposal for lasting stats and records:
proposed in the chat on 2026-12-24, nothing built or approved yet.

## 2026-12-24 — Lasting LAN scores, step 1

The owner approved the stats design. Built: player keys, hidden numbers for zones and
arenas, the score book, scores that come back, [Reset scores]. Protocol 6. Tested over
the real network code with a restart, a new game folder, an edited zone and a reset,
and with two real copies that were ended abruptly.

Next: the owner's test, then step 2 (the full records and their windows; kills on bots
apart from kills on people).

## 2026-12-24 — Lasting LAN stats, step 2: records and their windows

"Proceed to next step." Built: full records for each person (kills on bots apart),
matches, the Records window in a beacon and in the hangar. Protocol 7. Scores of the
last build's books go on. Tested over a bad connection with a kill on a person, on a
bot and by a bot, a flag game, a whole Base Duel match, a reset; and with two real
copies of the game.

## 2026-12-24 — `?stats` in LAN beacons

He said yes (Q30). Built as ASSS answers it, with points, team deaths, flag drops, flag
kills and the "game" period now counted too. Protocol 8, score books version 3 (older
ones are read, and their points taken over). Tested over the network code and typed in
two real copies, on a book from the last build. Not for local games: L20.

Next: the owner's test, then step 3 (every player's game signs the matches), when he
says so.

## 2026-12-24 — Lasting LAN stats, step 3: signed by everybody

"Proceed with step 3." Plan: `docs/superpowers/plans/2026-12-24-lan-stats-step3-signing.md`;
what it does: `docs/DESIGN.md`, "Signed by everybody". Protocol 9, book version 4 (older
ones are taken over into the first entry of each chain).

Attacks tested: a changed number (also with all fingerprints made anew), an entry taken
out, old copies put back, everything deleted, a match broken off or left out, false
signatures and tables, a host whose game writes down more than happened. Against false
alarms: `an_honest_host_is_never_accused`, 360 games of 20000 ticks with six bots, lag,
people changing ship and team, leaving and coming back, resets (`SEEDS`, `FIRST`, `TICKS`
set how much; a normal test run plays two). It found five such mistakes in our own check.

A fresh reviewer attacked it and found twelve things, all fixed and most of them now
tests: three ways to forge "confirmed by all" with a text editor, totals added between
two visits, a host who never shows that the record goes on, players left out of a page,
false accusations after a stall, a broken connection or a sleeping host, guests flooding
the record, hostile numbers, and an upgrade cut off by a power cut. Put off: L21.

Next: the owner's test, then step 4 (moving seal key, security chip, recount, impossible
numbers), when he says so.

## 2026-12-25 — Lasting LAN stats, step 4: recount, notes and copies

He chose from Q31: compare notes and copies on friends' computers, yes ("we are just
focusing on LAN game records"); no online time stamps, no Windows-bound key, no moving
seal key. Linux and Mac releases are planned. Plan:
`docs/superpowers/plans/2026-12-24-lan-stats-step4.md`; what it does: `docs/DESIGN.md`,
"Recounted, compared and copied". Protocol 10. Records of the last build go on.

Tested: a page that doesn't add up, impossible numbers, a lost scores folder put back
from a friend's copy, an old copy of the files found out by somebody who only had a note
from another beacon, forged and shortened copies refused, a copy from before a reset.
Against false alarms: 120 games of 20000 ticks with the checks, copies and notes on. Two
real copies of the game: a record of the last build went on, was deleted, offered, put
back by clicking, and shown again.

A fresh reviewer found some twenty things, most of them in putting a copy back: honest
hosts accused afterwards, an older copy put over a newer record, a crash in between, a
giver who could frame the host. All fixed but the ones named in the design.

Then the owner decided (2026-12-25): everybody may look at his own copies; everybody in a
beacon sees every player's history there, by arena; what happens is covered in every tick,
not every minute; and a host who lost his files can restore them from a trusted player.
Built: pages in the tick of the event, a signed goodbye when leaving, copies in "Pilot
records", `?givecopy`.

That was more than needed, he found; with ten seconds as the compromise ("10 seconds, fix
the remaining problems") pages are written every ten seconds while people fight.

A second reviewer found ten more things, all fixed: a player who dies without end could
spoil a record for good, two saves at once, a damaged record that couldn't be repaired
from a copy, a second loss that wasn't explained, deaths left out one by one, junk notes,
seasons of other arenas, matches of two copies mixed up, and too much work on the game's
own time. The long runs (also of 20 minutes each) found one more: a page written when a
connection breaks, before the others had been told of a kill in the same tick, accused an
honest host.

Next: the owner's test. Then, when he says so, stage 5 of LAN play (bad connections,
several beacons), or L23.

## 2026-12-25 — LAN records shrink to their results

The owner: details are fine while playing, but a player's copy should come down to the
results when he leaves, and the host's record when the beacon closes; every match keeps
its final table. Built as signed totals (`server/src/chain/sum.rs`); what it does:
`docs/DESIGN.md`, "Details only while playing, results afterwards". Protocol 11. Records
of the builds before go on; what others signed in them before there were totals keeps
its details, because otherwise it would no longer count as confirmed.

A review of the first version found ten faults, all put right and tested. The worst: totals
a player's game had refused, or had not counted yet, could still end up confirmed; and
shrinking could make confirmed matches unconfirmed. Now only a signature right under the
totals confirms them, and a stretch of details goes only if the file without it reads
exactly the same (matches, marks, confirmed kills); otherwise it stays.

Tested: 40 busy games on a bad connection and longer ones, in two zones; two real copies.

The owner tried it (2026-12-25): "that worked great". The branch goes into `main` by a
pull request that he squashes and merges himself.

Next, when he says so: the rest of stage 5 of LAN play (bad connections, several
beacons), or something from the leftovers.

## 2026-12-25 — Hand-off for internet play

The owner merged LAN play (#28). Next, in a new chat: "Internet multiplayer (directory
server, and server) in the most de-centralized way possible while still retaining
integrity of data." `docs/HANDOFF.md` is new, for that; the old one is
`docs/HANDOFF-lan.md`. Open question number one: a player's own key, a login server, or
both, because the login server he chose on 2026-12-23 is a centre.

`main` wasn't built after #28: the squash's text held `[skip ci]`. Merging this does it.

## 2026-12-25 — Internet play designed

Brainstorm with the owner; design approved
(`docs/superpowers/specs/2026-12-25-internet-play-design.md`), branch `internet-multiplayer`.
Plan for step 1, Zone Host: `docs/superpowers/plans/2026-12-25-internet-step1-zone-host.md`.
Nothing is built yet. `main` was built after the hand-off and passed.

Next: the owner's word on the plan, then its task 1. He has no VPS yet and tests from home; he
wants a step-by-step guide for a VPS when it comes to that. Open: L19, L25, L26.

## 2026-12-25 — Internet play, step 1: Zone Host

The owner said "proceed". Built, on the same branch; guide: `docs/ZONE-HOST-TEST-GUIDE.md`.

- **Crates:** `zones` (all that runs a zone, no screen), `look` (font, colours, lists,
  widgets, for both programs), `zonehost` (the program). Moving the code changed nothing: a
  whole SVS and Trench game comes out bit for bit as before (`the_same_game_as_before`).
- **Export beacon** in the hangar's Deployment writes `public beacons\<name>.beacon`: files,
  bot sets, each arena's starting bots and who may change them.
- **Zone Host** loads it, runs it and shows pages Zone, Bots, Players and Log. It knows a
  running zone only through the network controls (`net::control`), so step 3 can use the same
  pages for a zone on a VPS. What it keeps is in the Windows user's folder, `hosted\<number>`.
- **Public zones** are apart from LAN: another key (`online\player.key`), other folders for
  records, no copies, a question before the first download. Protocol 12.
- **Who may change bots** is set per arena: the owner, or everyone within limits.
- **Distances** (50, 100, 200 ms each way, 5 % of messages lost): another ship is mostly 3, 6
  or 12 pixels from where its pilot has it, at worst 12, 17 and 39, and moves without jumps.
  Kills, flags, rounds, bots and Base Duel agree.
- **Sixty people changing bots all the time**: longest tick 0.2 ms.
- Tried with the real programs: Zone Host and two games; everyone-arena, bots live, an owner,
  shutting down, starting again, closing the window. This found one fault the tests hadn't: a
  player made an owner while inside was told that the record lies about who the host is.

An independent reviewer found nothing critical and six important things, all fixed with tests:
a small hostile beacon file could freeze Zone Host; a player could fill the disk through the
log; one who doesn't read what he is sent used up memory without end; one address could take
every connection, the owner's too; a second Zone Host window could undo what the first had
kept; "starts with these bots from now on" was said even when it couldn't be saved. The small
ones are L27 and L28. The builds for Windows showed one more: two servers on one port there.

Next: the owner's test, then step 2, Directory Host (list of zones, accounts).

## 2026-12-25 — Internet play, step 2a: the list of zones

The owner started Zone Host, asked how to hide his address, and said "proceed". Step 2 is built in
two parts: the list now, accounts next (their rules for keys and recovery get a design of their own
first, with the attacks written down). Plan: `docs/superpowers/plans/2026-12-25-internet-step2a-directory.md`;
guide: `docs/DIRECTORY-TEST-GUIDE.md`.

- **Directory Host** (`directory`: the list, no screen; `directoryhost`: the window).
- **Zone Host**: directories, how it stands with each and why, and "Address players use".
- **The game**: Zones, Online Zones: zones of all directories joined, with players and ping.
- **A zone can't be invented**: the directory finds the very zone at its address and asks for a
  token back. See the plan's "Decisions".
- `look::panel` is the window both hosting programs share.
- Tried with the three real programs together.

He asked why 128 players at most: L30, a job of its own.

A second reviewer found one critical fault: a zone from a directory passed for a home's beacon,
because it had a fingerprint as LAN beacons do, and would have got the LAN key and skipped the
download question. Now it is written down how a zone was found (`dialog::Way`). Also fixed: a
home whose internet address changes dropped off the list; an "Address players use" could get
lost or turn into "none"; a directory behind a relay told home addresses ("Behind a relay" in
Directory Host); one stranger could wear a directory out; removing a directory didn't ask; and ten
small ones.

Next: the owner's test, then step 2b, pilot accounts.

## 2026-12-25 — Playing over a distance

A friend over playit.gg (140 ms and more) found it choppy. The host's computer wasn't it (ticks
0.04 ms). See "Playing over a distance" in `docs/DESIGN.md`. Protocol 13: everybody needs this build.

- Far ships are told less often (owner: yes; `Room::hears`; the game tells its screen's size).
- Shots by themselves. Until now an ordinary shot was sent once and a lost one never came (Claude
  had told the owner they waited for each other, which was wrong). Measured (`far_away`, 70 ms each
  way): 2 % lost, all come, 99 % within 278 ms; 5 % lost, all come, 90 % within 116 ms.
- Bots' maps are made when the zone starts: 317 to 548 ms once per arena before, now at most 13 ms.
- Ping and loss per player in Zone Host and its log.

Next: his test with his friend and the log (L33), his word on L32, then step 2b, pilot accounts.

Later that day the owner said yes to L32 (shots only to those near: built, protocol still 13) and to
starting the accounts design: `docs/superpowers/specs/2026-12-25-pilot-accounts-design.md`, waiting
for his yes. Nothing of it is built.

## 2026-12-26 — Internet play, step 2b: pilot accounts

The owner approved the design and the `^`. Built as planned
(`docs/superpowers/plans/2026-12-25-internet-step2b-accounts.md`); guide:
`docs/PILOTS-TEST-GUIDE.md`. Protocol 14: everybody needs this build.

- Directory Host keeps pilots; Zone Host shows how many a zone knows; the game has "Your pilot".
- An independent reviewer tried to steal pilots and found 5 critical and 13 important faults. Among
  them: a stop made while the database was away never reached it; a dishonest database could backdate
  a request so that nobody was warned; one pilot could keep a zone from learning anything new. All
  are fixed, with tests. He then attacked the fixed version: nothing critical was left, and eight
  more important faults are fixed too. Windows' automatic check found that the database couldn't open
  its file there at all.
- Left open: L36.

Next: the owner's test. Then step 3 (headless and VPS), or L36.1 first.

He said to go on as recommended: L36.1, then step 3.

- "Chosen pilots" (Zone Host, Bots): the owner types names, the zone looks up who that is in its pilot
  database, and only those pilots, not whoever has the name, may change the bots. A beacon never
  carries them.

Then **step 3, the server version** (see "Built (step 3" in `docs/DESIGN.md`). Protocol 15:
everybody needs this build. Guide: `docs/SERVER-TEST-GUIDE.md`. Tried with the real programs: a zone made
into a folder, run by the server program, controlled and brought home from Zone Host with a player
inside. The automatic checks start both folders with their own scripts on real Linux and Windows,
kill the program, and stop it again; the Linux file runs on Alpine 3.12, Debian 9, Ubuntu 16.04, Rocky
8 and busybox.

An independent reviewer found nothing critical and seven important faults; all are fixed, with tests:
a port changed from afar cut the owner off; a folder copied over a running zone was thrown away; a
power cut on the PC in the last seconds of bringing home left old records in charge; records made in
two places were chosen between without a word; "run it here after all" forgot the server; a port in
use was swapped for another; `stop.sh` could say "stopped" when it wasn't.

The owner (2026-12-25): a headless server should just run, already set up, without Zone Host. It did,
but the guide and windows said otherwise, and settings changed on the PC didn't reach the server
without connecting. Both changed ("Whose settings count?").

Next: the owner's test (part A of the guide), then step 4, records and commands.

**2026-12-26: the owner did part A of the guide with his two computers: it worked.** Part B (a rented
server) waits until he has one. His developer friend's idea, a zone that replays each player's keys a
moment later and only keeps a score, was discussed; he keeps to the plan as it is.

Next: his yes to the design of step 4,
`docs/superpowers/specs/2026-12-26-records-and-commands-design.md`. Nothing of it is built.

## 2026-12-26 — Internet play, step 4a: chats between zones

Done: standing lines between games, zones and the pilot database (`accounts::{talk, board, line}`);
the Chats window; `?find ?usage ?message ?messages ?chat ?zone ?cheater ?getnews`; zones sign and keep
how long pilots were there. Protocol 16, `accounts::say::SPEAKS` 2: everybody needs this build.
Measured with 1,000 pilots on the database: all come in within 0.4 s, 1,000 letters 0.6 s, a line
to a channel of 1,000 under 1 ms. Tried with the real programs: chat, database and reader off and on.

Owner's decisions: step 3 tested, "it worked"; the window as sketched; names never become free;
spares that take over and merging of databases (step 5), players' games confirm results online (4c).

Next: his test (`docs/CHATS-TEST-GUIDE.md`); 4b squads; 4c records of all zones with confirmed results;
step 5 with spares and merging.

Owner's test, 2026-12-26: "that all worked": the zone on one computer, the directory with the pilots on the
other, both in the zone, private chat. (First the Chats button was missing: his directory kept no pilots and
the game didn't say so; now it does.) Not told yet: channels, a message that waits, look and size of the window.

After his test (2026-12-26): a waiting message arrives; note now "(player currently offline, waiting for
return)"; `::`, `:::` cycle through the last five who wrote (nullspace `ChatController`); `?usage` is always your own,
`/?usage` the ticked player's; your own channel lines show in the usual chat like the others'. `#` and `:#sqd:`
come with the squads (4b); until then they are never sent to everybody.

## 2026-12-26 — Internet step 5: backups; hidden files

Done:
- Files of game, zone and directory can't be read or changed with an editor (`net::veil`).
- Backups of the pilot database: be one, accept, copy, take over, give way, hand over, carry on from any copy.
  Zones and games find whoever goes on; zones are also listed at the backup's directory; games keep the book.
- Independent review: 4 critical and 11 important findings, all fixed with tests but for those in L40.
- Tried with the real programs (two Directory Hosts, a zone, two games): the main one killed, the backup went on after
  3 minutes, chats came back.
- Guide for the owner: gone, see `docs/TWO-DIRECTORIES-TEST-GUIDE.md`.

Next:
- His test. His database's number for `accounts/src/official.txt` (it is in Directory Host's log).
- Then squads (4b), then records of all zones (4c).
- 2026-12-26, evening: a download for Windows servers without a graphics card (CI job `no-graphics-card`), and the hosts'
  logs start before their window opens.

## 2026-12-27 — Pilot codes, open copies

- Pilot codes; anybody copies the pilots without asking and can carry on from the copy; [Hide] removed. Everybody needs
  this build (accounts `SPEAKS` 4). Pilots from before get a code when their password is changed.
- After an independent review: copies follow whoever keeps the pilots now; a file says itself whether anything was left
  out of it, so a removed backup keeps what it had; strangers who copy get less of the computer's time; carrying on
  from a copy that was never accepted needs "Its address"; a pilot whose code is on another computer can type it.
- Guide: `docs/TWO-DIRECTORIES-TEST-GUIDE.md` (the older guide is gone). Then kick and ban, squads.
- "Your pilot": [Delete...] takes a pilot off this computer (`Window::delete`, `Account::forget`).
- **Directories as equals** (approved; design `specs/2026-12-27-equal-directories-design.md`, its order of building, step
  numbers from there). **Done:** the rules, `accounts::story` (step 1); all pilots of a directory, on disk, with names and signed
  password data, `accounts::people` (heart of 2, and clashes of 4); two directories compare and swap, `accounts::swap`
  (heart of 3). All tested apart.
  Steps 4 to 7: directory (`desk.rs`, `desk/links.rs`), zones and games on it; the old folder is taken over and kept as
  `pilots-before`; names asked at the other directories; email by two; chats, whereabouts, letters and time played go
  between directories (`far.rs`). Accounts `SPEAKS` 5, `PROTOCOL` 17: everybody needs the new build.
- Tried with the real programs on folders of the older build: three directories in a row, each with one address typed,
  have the same pilots. Found and fixed: pilots of older builds stayed at their first directory until their owner played
  again; now that directory does the work for them. The work was 10 times lighter than meant: 27 bits now.
- Progress bars (owner's wish) for all that takes longer than a few seconds.
- Independent review: 5 critical and 8 important findings, all fixed with tests but for what is in L40. Walk-through of the
  guide with the real programs: also found that zones and games never heard of the second directory (fixed: told at once).
  When the first is killed the zone goes over in 2 s, chats in 21 s.
- **Next:** his test (`docs/TWO-DIRECTORIES-TEST-GUIDE.md`). Then kick and ban in Zone Host, squads (4b), records (4c).

## 2026-12-27 — Kick and ban, and squads (step 4b)

Done (nobody has tried it yet; checked in the real programs on one computer):
- Kick and ban in Zone Host (`server::bans`): for now, for a time, for good; [Let in again]; also for who left.
- Squads (`accounts::squads`): all ten commands, squad chat, a line in Chats, the Squad column. No directory decides anything about them.
- An older pilot's first step no longer waits for work the directory does anyway.
- PROTOCOL 18, SPEAKS 6: everybody updates. The build before (run 52201148581) can be skipped.

Next: his test (`docs/TWO-DIRECTORIES-TEST-GUIDE.md`, then `docs/SQUADS-TEST-GUIDE.md`) once he can reach his friend's server; records of all zones (4c).
Open: Q36, Q40, Q41.

## 2026-12-27, evening — `?kick` in the game, words in macros, records of all zones (step 4c)

Done (tried in the real programs on one computer; matches of several people only in tests, also over bad connections):
- `?kick`, `?listkick`, `?delkick` for zone owners while they play; `%tickname` and the other words in messages and macros (Q40, Q41: yes).
- Records of all zones: signed sums and matches at every directory, confirmed by the pilots' games; `?stats all`, [All zones], Data Terminal.
- PROTOCOL 19, SPEAKS 7: everybody updates. The builds before (52201148581, 52214548712) can be skipped.

Next: his tests once he can reach his friend's server (`docs/TWO-DIRECTORIES-TEST-GUIDE.md`, `docs/SQUADS-TEST-GUIDE.md`,
`docs/RECORDS-TEST-GUIDE.md`); then the rest of the internet design (staff, troublemakers). Open: Q36.

## 2026-12-28 — A directory for Linux servers

Owner's friend has a Linux server: a download that sets itself up (`docs/LINUX-DIRECTORY-START.txt`, see DESIGN). Talks to the build of run
52230562272 (PROTOCOL 19, SPEAKS 7): nobody else has to update. The three tests of 2026-12-27 are still to come.

The owner says it works for him (2026-12-28, 13:05). Squads and internet test 9 wait for his friend. (The failed Linux check of run 52331672150 was a test
that looked too early; fixed, the programs are the same.)

## 2026-12-28 — Walls as solid as they look (branch `tileset-angle-collision`)

The owner's idea: pilots no longer catch on the black half of slanted tiles. From `main`,
beside the internet work. Design, plan and `docs/DESIGN.md`, "Walls as solid as they
look". Protocol 12.

Checked on 57 of his reference maps besides ours: no ship gets anywhere it couldn't
before. A fresh reviewer found eight things, all fixed: maps made to take forever, ships
of exactly 8 or 16 px, shots slipping through thin and dashed walls, tilesets of kinds we
can't read, a brick wasted over the open part of a tile, a ship caught in a notch,
enormous radii, very fast ships.

The owner flew it (2026-12-28): ships glide along slants and bounce at the real angle,
bouncing bombs and bullets too; "felt really good". Next: merge. When this meets `internet-multiplayer`: take that branch's
protocol number plus one.

## 2026-12-28 — `main` brought into `internet-multiplayer`

- The angled and rounded walls (#30 on `main`) are now in this branch too, so
  zones over the internet have them. Everything of both branches is kept.
- Clashes: the three documents (both texts kept), when tests run by themselves
  (`ci.yml`), the network version, and one test's condition. `art.rs` and
  `game.rs` had moved to other crates here; `main`'s changes went with them.
- Network version 20 (this branch had 19, `main` 12). Every game and every
  Zone Host needs this build; directories don't check this number, and their
  own language is still 7.
- Checked: a minute of SVS and of Trench Wars with bots gives the very same
  numbers on `main` alone and here (`the_same_game_as_before`, recorded anew:
  the new walls change it on purpose).
- Each arena of a zone has a thread of its own, so working out the walls
  (up to a few seconds on a crowded map) can't hold up another arena.

Next: the owner's results of the squads test and internet test 9, both with
this build.

## 2026-12-28, evening — The owner's squads and records tests, and what they found

Both went well (still with the builds before the merge). His three findings, fixed:
- The Squad column (F2) stayed empty. Cause, reproduced here: two directories that both have the pilots but aren't linked. `?squad...` goes to the
  first that answers, the zone asks another. Now every game tells all of the player's own directories about its own pilots, when it starts, each
  hour and after every squad command (`lan::pilots::bring`). His zone's log fits; his directories themselves weren't looked at.
- Commands (`?...`) work in the window Chats too; the answer to `?squad...` stands there. They are never sent to the others (one may hold a password).
- What a zone says (kick, full, shut down...) stands under the zone's name, not "Local VS.". A reason that ends with a full stop no longer gets two.

- "Altec~2": his friend deleted his pilots (that only takes them off the computer) and made one of the same name at the new Linux directory; the zone still
  knew the old one. The owner's rule (2026-12-28): a directory that was replaced has no bearing on making a pilot again or getting an old one back.
  Now: names of the zone's directory go first (`People::home`); left-over pilots who never came themselves don't keep a name at a directory
  that is linked with none (`Desk::is_free`); each game brings its own pilots to a new directory (`accounts::pilot::bring`), with what
  passwords of their group are proven with (`Desk::learn_from_copy`), so name and password work there.
- **Who keeps what** (owner, 2026-12-28, after "every other player has my 12 words!?": nobody had, but everybody's game had everybody's locked
  key, on which passwords could be tried). A game keeps its own pilots only; the copy older builds left is deleted. Zones keep who
  everybody is, without locked keys (`People::open_copy`, `swap::Kind`). Directories keep all.

Network version still 20, **SPEAKS 8: directory, Zone Host and games all need this build**, the Linux directory too.
Next: he updates all, takes the old directory out of Zone Host and the games, and looks again. Open: Q42, Q43, Q44.

## 2026-12-28, night — Brainstorming: one network of directories

No code. One leader, automatic backups, a line of succession, signed fingerprints, no chat readable by owners:
`docs/superpowers/specs/2026-12-28-directory-cluster-design.md`. Waits for the owner's yes. Player-to-player was looked at and dropped; no other
websites; Zone Host stays as it is. His test of a new squad at the new directory (build of run 52429416066) is still to come.

## 2026-12-28, late — One network of directories, step 1

He said yes to the plan; he can't test squads further now, and wants us to build on (squad trouble gets a branch of its own later).
Done (tried in the real programs on one computer; four directories in tests):
- A network has an identity (key of who began it) and a signed line of its directories (`accounts::network`, `accounts::desk::cluster`). Pointing to any
  one of it is enough; the wish to stand in the line goes from one to the next until it reaches the first one, who writes the line.
- Two networks don't link. One that is alone in its own gives it up for the one its owner points to; if both point, the older one stays.
- "Point it to an existing directory" comes first, in Directory Host and `start.sh`; else a test network, which can be thrown away.
- Safety light: Directory Host, `status.txt`, and the game under each directory.
- Directories from before begin a test network by themselves, or take that of the one they point to.

SPEAKS 9, list of zones (`net::directory`) 2, PROTOCOL still 20: directories, Zone Host and games all need this build.
Test: `docs/NETWORK-TEST-GUIDE.md`. Next: step 2 (leading, passing on, taking over, to the end of the line, names final at once).

## 2026-12-29 — One network, step 2: who leads

- `accounts::network`: the line has entries for "leads now", "away for too long" and the waiting time;
  `beside` compares two lines. `desk::cluster`: pulses, taking over, giving way, names asked of the leader
  (far messages 8 to 11), "Orders" of an owner in a test network ([Let this one lead], [After 1 minute]; Linux
  `lead`, `wait 1`). SPEAKS 10 between directories, list of zones 3.
- Tried with the real programs: the first one killed, the Linux one led after a minute; back, it stood second.

## 2026-12-29 — One network, steps 3 and 4

- `desk::watch`: the leader's signed sum every minute (`far::Body::Sum`, 12), proofs (13), who leaves things out.
  Each minute is signed once, also after a restart or with a folder put back (`signed.txt`).
- `directory::copies`: folder `copies`, seven days and four weeks; [Copies...] in Directory Host, "go back to DATE" on Linux.
- `Account::get_code`: a pilot code for older pilots, with the password they have.
- Questions in our windows may have several rows of answers (`look::panel::question`).

## 2026-12-29 — One network, step 5: nobody reads along

- `talk::{Said, Up::Mates, Up::Stories, Up::Squad, Down::Mates}`: a game asks who of a squad is online, checks it in their stories, and
  locks the line for their computers. Channels: only marks and locked text leave the game.
- Next: he and his friend test all five steps (`docs/NETWORK-TEST-GUIDE.md`); then which directory is the real genesis.

## 2026-12-29 — First link of two real directories: "but for 1"

- A pilot whose last change only one directory takes (a request that waits 7 days, or changes in two places) made Safety stay red. Now
  `Mate::there` says that both have all pilots; the log names the pilot and the reason (`Mate::notes`).
- One side looked busy for two minutes: it waited for heaps the other tells only when it hears our sums (`Mate::hear`, sums).
- Pilots page: two with one name are both listed.

## 2026-12-29 — "Directory Database Host" (owner)

- New name in every text; the program is `subspace-eternal-directory-database` (was `-directory-host`), its logs `directory-database-...`.
  Settings and pilots stay where they are. The crate is still `directoryhost`, and older notes say "Directory Host".
- A computer that slept (or whose clock was set) listens anew before it thinks that the leader is gone (`cluster::ASLEEP`).

## 2026-12-29 — Directory Database Host asks one thing

- He had expected only the address of an existing directory, as agreed on 2026-12-28. Now `App::first_page`: the address, [Connect], and it starts,
  copies all and stands in the line. Then `simple_page`: how it is, name, start and shut down. All else is behind [Advanced...] (tabs as before),
  the powers for testing under a heading of their own.
- Fixed: the dates of [Copies...] couldn't be pressed.

## 2026-12-29 — Standing in, and 7 days (owner)

- 15 minutes "could just be the duration of the power outage". Now the next one only stands in after 15 minutes and the line stays; it leads for good
  after 7 days without a sign of life. `accounts::network::{WAIT, STAY}`, `desk::cluster::{acting, is_better}`, `desk::watch` (`life.bin`: who was heard when,
  vouched by others). SPEAKS 11: directories, Zone Host and games all need this build.
- Buttons for tests, from any directory of the line: [Let the next one lead], [Short times], [Power cut], [Gone for good], [Catastrophe...] (`cluster::Order`; on Linux
  "short times", "real times", "power cut", "gone for good", "catastrophe"). Who is gone for good leaves the line after 30 days; with short times after 9 minutes.
  While it plays dead, only its pilot database is silent: its list of zones
  still answers.
- Fault found by the tests: a takeover was judged by the waiting time of now, not by that of then.
- Tried with the real programs, a Linux genesis and the window: all three.

## 2026-12-29, evening — The opening screen always asks for the address (owner)

- He had begun genesis anew on Linux; his PC stood in the old network and refused the new one ("scrambling things up"). His wish: type the address on the
  opening screen, as at the first time, and it connects and backs up.
- Directory Database Host: whenever it doesn't run, the opening screen is the one question, with the address of the last time in it
  (`App::first_page`, `asks_address`). While it runs: "Backs up with: ADDRESS [Change]". If that directory is in another network, one question
  (`Ask::Over`): [Yes] puts the pilots here aside and joins.
- Fixed: "Leads" was cut off at the edge (`Shown::who_leads` has two parts now).
- Builds: only Windows and the Linux directory (CLAUDE.md).
- His first test between two real machines: linked, 4 pilots at both, second in line within a minute.

## 2026-12-29, night — Zone Host when a directory is gone (owner's sketch)

- He saw "not listed" while genesis was off. Zones were in the lists of the other directories of the network already (`Listing::also`), but it wasn't
  shown. Now: one line for each directory typed. If it doesn't answer, the one that has the zone takes its place on the screen, below it "in place of ...,
  which is away"; meanwhile "cluster still healthy, re-directing to next in line...". Away for 7 days: replaced for good and kept (`Listing::replace`).
- Only directories that another one could call back from outside are told to zones and games. A PC behind a router without port 7700 is a backup only.

## 2026-12-29, night — "Another pilot has that number here"

- He made a pilot at his PC's directory while genesis was off. The first pilot of a computer takes the number the computer had (`player.key`);
  `first_key` only looked for that number among pilots of the same directory's group, so the second one got it again. Now any pilot counts, and
  `pilot::make` takes a new number if the directory knows it. The directory looks at the number before it keeps the name.

## 2026-12-29, night — "release NAME" (owner)

- His friend was "Altec~2": the old Altec, deleted from his computer, kept the name in every new test network. In a test network an owner writes
  "release Altec" to `directories.txt`: the pilot who has the name first doesn't count for it any more (`What::Release`, `People::released`); directories
  have it from their line, zones are told (`Down::Released`). A real network has no such thing.

## 2026-12-29, 19:08 — Tested by the owner between two real machines

- Power cut, gone for good and catastrophe: as expected. Then a real one: he deleted genesis' `data` folder; set up anew with the PC's address, it was
  called by the PC, had all 4 pilots within a minute and stood in the line again. "release Altec" worked: his friend has his name back.
- He updated into a fresh folder twice (then `start.sh` asks its questions). Idea: `start.sh` could look for an older folder's `data`.
- Still to be tested: a pilot made while genesis is off (fixed, build of run 52660820721); Zone Host going over to the PC (needs port 7700 let through).

## 2026-12-29, 20:21 — Merged into main (#31)

- The owner merged `internet-multiplayer` into `main` (squash, da45015). The branch goes on, with `main` in it.
- Next: his test with his friend (is 76.27.236.55:7700 reached from outside while genesis is off?), then whatever he wants: tests go on, features come and go.

## 2026-12-29, night — Hand-off for more game modes

- The owner wants to talk about more game modes in a new chat. `docs/HANDOFF.md` is new, for that; the old one is `docs/HANDOFF-internet.md`.

## 2026-12-29, late evening — A new mode: Killer Wasp, designed and planned

- Brainstorm of game modes with the owner. All 86 ideas are kept in `docs/GAME-MODE-IDEAS.md` (he wants it for the far future).
- He picked a top-down take on Killer Queen Black first: `docs/superpowers/specs/2026-12-29-killer-wasp-design.md`, with pictures in
  `docs/mockups/killer-wasp-*`. His last addition: the laser sword turns on a mount on top of the hull, always visible.
- Branch `possible-game-mode-killer-wasp`, from `main` as he asked. Downloads for it are switched on in `ci.yml`. The game mode hand-off notes were
  copied from `internet-multiplayer` to `main` the same evening (he asked), and are in this branch, too.
- He named the mode and approved `.startkw`. Region names are his: `freighter track`, `freq0 finish line`, `freq0_cb_01` ... The rest follows that style.
- Plan for step 1, playable alone: `docs/superpowers/plans/2026-12-29-killer-wasp-stage1.md`. Nothing built yet; waiting for his go-ahead.

## 2026-12-30, after midnight — Killer Wasp, step 1: playable alone

- The owner gave the go-ahead for everything and will look at it himself at the end. Built on `possible-game-mode-killer-wasp` (a plain branch of
  `main`; `main` is only merged in when he asks): rules, map scan, first map and settings (both "Built-in"), Killer Wasp in the Game mode builder.
- While it was being built he asked for the role window as in Killer Queen Black, 5 a side, guitar and sword clang, and hives closed by doors until the
  countdown is over. In.
- Tried in the real program by script, with pictures: roles, countdown and doors, all five upgrades, dash, blocking until he burns up, Ctrl to let go,
  a round won with cargo. Test list for him: `docs/KILLER-WASP-TEST-GUIDE.md`.
- Next: his test and what he wants changed; then step 2, bots for the four jobs (hauler, pusher, fighter, queen); then LAN and internet.

## 2026-12-30, morning — Killer Wasp, the owner's first notes

- All eight built, see section 12 of the design. Three new sounds and the molasses are placeholders made here. Pictures checked in the real program.
- To ask him: should the laser go through walls? (KQB: no. One line in the mode's file.)

## 2026-12-30, later that morning — Killer Wasp: freighter and station

- He is happy with the first notes; walls stop the laser (settled). On his phone, so he looks at moving previews (GIFs) until he can play.
- Stations now work like KQB's gates: shut in, a short left or right, the sign blazes, out as the warrior. New pictures for station, freighter, docks.
- He finds both "absolutely perfect": the style for our own graphics everywhere from now on. Written down in `docs/DESIGN.md` and `CLAUDE.md`.

## 2026-12-30, noon — Killer Wasp: pictures that fit any map

- He wants all sorts of maps to be possible. Bays, finish lines, molasses, cargo fields and rails are now laid from pieces that fit any painted shape;
  nuggets are new, too. Checked on a second map with odd shapes. The scan warns of stations of the wrong size or with a wall in them.
- He is on his phone: previews sent as GIFs. Next: his test at the computer, then bots (step 2).

## 2026-12-30, noon (2) — Killer Wasp: nugget like the powerball, stations from one rectangle

- Nugget: size, place on the ship, pace, dim flight and sparks are the original ball's. Stations: `station 1 laser & mace`, 8 x 4 or 4 x 8 tiles.
- Asked him: should a thrown nugget also roll out and be caught like the original's ball? (leftovers)
- Molasses is now a drifting cloud of amber gas instead of syrup (his wish).

## 2026-12-30, afternoon — Killer Wasp: catching and deflecting

- Throws roll out like the original's ball; teammates catch, enemies knock away, then nobody has it until it lies still (his rules). `.kw friend` is new.
- The queen dashes once, then pauses 0.3 s; a kill cancels the pause (his pick of three ideas). Hull stays open (his decision). Engines with the original's
  exhaust, slowly, and smoke. Molasses as slight fog.
- The first map is open now: platforms instead of rooms. Workers' afterburner: more thrust, same top speed, no energy. Freighter lights and radar slower.
- Fixed: the queen was thrown backwards or sideways after a dash (she got her old drift back). It ends forward now, easing out.
- A dash into a wall bounces off softly, along a wall it slides (his wish).
- Speed upgrade +2.5%, a real mace with a slower swing (picture only), our own sound when a round begins (metal guitar on the note of the original shout, a dive at the end).
- Round start sound: **chosen**, the AdLib one like Raptor's time (`scripts/make_round_start_opl.py`).
- Match-end bell **chosen**: his mix (`kwbell.wav`); kept with the DOS one alone in `docs/sound-ideas/`. The other Killer Wasp sounds are being redone in the DOS style for him to hear.
- The nine other sounds in the DOS style are **in the game** (he took all).
- Freighter: no jet flames any more, faint smoke from underneath; an engine roar with faint scrapes of steel while it is pushed ("great, use that for now").
- Killer Wasp's sounds are as loud as the original's now, measured against the green's pickup (`scripts/loudness.py`).
- Sword: "a tesla coil mixed with a lightsaber, but low-pitched", a slow electrical buzz, fainter than the rest, as long as the swoop. His mix is in the game (`sword`): the one with more coil at full volume, the one with more sabre at 10% under it.
- **Step 2, bots: built** ("I'd like for you to still design the killer wasp bot set so that I can play against them locally first"). `crates/bots/src/wasp`, a Bots
  section in the Game mode builder, set "Killer Wasp bots". `cargo run --release -p zones --example wasp_match -- 40` plays bots against bots and counts the wins.
  Push time 75 -> 45 s and matched starting spots came out of that (section 20 of the design). Next: his notes from playing against them; then step 3 when he says so.
- **Queens' pods built** (his idea and design notes, same evening): three over each hive, one a life; section 21 of the design. The map's border went up 12 tiles.
- **He played two full matches against the bots** (2026-12-30, build d580828): "that worked perfectly in the game mode builder! ... phenomenal work". Step 2 is done unless he
  brings notes (skill levels, the 45-second push). Next is step 3, LAN and internet, only when he says so.

## 2026-12-30 — King of the Hill (branch `legacy-mode-king-of-the-hill`)

- The original mode with the disc's KING map and settings, the Crowns switch in every arena, bots who know about
  crowns, LAN, internet and records. `docs/DESIGN.md`, last section; design and plan in `docs/superpowers/`.
- Everybody he plays with needs the build (network version 21). If the Killer Wasp branch raised it too, whichever is merged second
  raises it again.
- After his question about smooth play: the King bots' route searches are rationed. The SVS bots stay as they are (his
  decision, L53 in the leftovers).
- He tested the build of run 52877116490: "that worked great". Next: his squash-merge into `main`.

## 2026-12-30, night — King of the Hill merged into the Killer Wasp branch (he asked)

- Normal merge of `main` (a0333cc), both sides kept. State before it: branch `backup-killer-wasp-before-king`. Killer Wasp's network messages moved to
  numbers `main` doesn't use (to the server 32 to 34, to the players 42 to 45); network version 22. The SVS bots are exactly `main`'s.
- Crowns can be switched on beside Killer Wasp, as in any arena.
- Then on with step 3, LAN and internet: whole matches in the tests, on a good and a bad connection, end alike on every computer, with the same stats.
- **Step 3 is built** (2026-12-31): roles, strikes, shields, pods, stations and freighter between computers; bots make room for people; stats window; records; arena packs;
  the zone "Killer Wasp" ready to deploy. Tried with two real programs on one computer. Test list for him: `docs/KILLER-WASP-TEST-GUIDE.md`, "With friends".
  Next: his test with friends, then step 4 (polish) and the merge, when he says so.

## 2026-12-30 — Team versus (K4): questions answered, design written

- Branch `kill-game-K4-Team-versus` from `main` (git allows no space in the owner's name for it).
- Owner's answers: bots fill empty seats; a fresh set of items each life; groups, ratings, several matches at once and
  penalties all in the first version; `[DPrizeWeight]` for killed ships' greens: yes. He agreed to Gigamon's public rules.
- Design: `docs/superpowers/specs/2026-12-30-team-versus-design.md`, waiting for his approval. Nothing is built.
- Gigamon's server is GPLv2 with no "or later": facts only. His `teamversus.lvl` can't be built in.
- Teammates' energy beside ships (`Misc:SeeEnergy`, `SpecSeeEnergy`): yes (owner), only in arenas that switch it on.
- Ratings (owner): only kills between people count; bots never move a pilot's rating.
- Next: his approval, then the plan. Add the branch to the `if:` lines in `ci.yml` before the first build.

## 2026-12-30 — Team versus, part 1: alone with bots

- The owner approved the design ("i approve"). Three test builds are promised: 1) alone with bots, 2) LAN and internet,
  3) ratings, groups, several matches at once, penalties.
- Built: `modes::versus` (rules), `matchmaking` (queue), `versus_stats`; `sim`: `[DPrizeWeight]` with
  `UseDeathPrizeWeights`, `SeeEnergy` / `SpecSeeEnergy`; `assets/maps/versus.lvl` (ours, made by
  `scripts/make_versus_map.py`), `ships/versus.conf`, `modes/team-versus.mode`, `crates/versus.crate`
  ("Team versus test zone", in the Zones list); the bot set "Team versus" (`bots::versus`), moved in and out of seats by
  `zones::versus_bots`; score under the energy bar, energy beside teammates' ships, the stats window, `?` commands (`?help`).
- Tried in the real program: a whole match with one still pilot, 3:44, 12-4 against his team, stats shown at the end.
- Not yet: any network game (the commands answer so, and the zone isn't in the LAN list); the numbers of the mode can be
  edited in its `.mode` file, not in the Game mode editor's window.
- Bot matches (`matches_report`, ignored test) take 4 to 7 minutes; bots seldom use their rockets (leftover L61).
- Next: his test of this build, then the plan of part 2 (`PROTOCOL` 22: the King of the Hill branch has 21).
- In a match, changing ship and watching need full energy, as in Continuum; elsewhere they don't yet (question Q50).
  Part 2 must see to it that leaving the arena or the game doesn't save a damaged ship either.
- His first test (2026-12-30): leaving, a bot in the seat and `?return` work. Found: the rocket's sound went on after the
  last death until the next ship. Fixed for every mode: it ends with the ship, on watching and on going to the hangar.
- Q50 (full energy to change ship or watch, everywhere) is still waiting for his answer.
- His second round ran at 10 frames a second (log of 19:26): from the diagonal start spots zero's way search met its limit of
  100,000 tiles, 20 ms each time, for every bot again and again. Team versus bots now search greedily (`Mover::go_far`,
  30,000 tiles at most, not again at once, 10,000 a tick shared). Test: `no_tick_waits_for_the_search_for_a_way`, from both pairs.
  Whole bot matches: 0.14 ms a tick, longest 7 ms here. Other modes keep zero's search exactly.
- Also from that log: the bots learn the map while loading (0.6 s freeze at "GO!"); a bot who got the number of one who was
  out could be counted on the old seat; "You now watches".
- Attaching (his wish, same evening): bots attach after a respawn, when asked on team chat, and ask for it when hunting. In 8
  bot matches 8 to 17 rides and 3 to 7 calls each.
- Owner, same evening: **bots let go at once after attaching** (a rider hit near a fight takes both down). Q50 answered yes:
  changing ship and watching need full energy in every arena (`Game::low_on_energy`; the ship settings editor is left out, as its
  panel and ship go together). New questions Q51 and Q52.
- Owner's answers: Q51 no (changing arena stays free of the energy rule), Q52 yes (your own ship again: nothing happens). Built.

## 2026-12-30 — King of the Hill merged into Team versus

- `main` (a0333cc, King of the Hill) merged into `kill-game-K4-Team-versus`, before part 2 (owner). State before it: branch
  `backup-team-versus-before-king`.
- Route searches (`nodes::path_to`): each kind of bot keeps its own limit. King bots `thrifty` (also in a Team versus arena), Team
  versus arenas `go_far`, all others zero's search. Test: `each_kind_of_bot_has_its_own_limit`.
- Crowns can be switched on beside a Team versus match (`crowns_beside_a_match`). One message for one player: `Out::Private` (ours was
  called `Tell`).
- Checked: SVS, King, Trench Wars and Team versus bots fly tick for tick as before the merge; every line of this branch's 13
  commits is there or was joined with King's.
- Network version stays 21: this branch changes no messages yet. Part 2 raises it to 22.
- New rule of the owner (`CLAUDE.md`): every mode records all its statistics in LAN and internet games. For Team versus: part 2.
- He tested the merged build (2026-12-31): "it works". Next: his squash-merge into `main`. **Part 2 only after he says so.**
- Pull request #33. Its checks found an older fault, also on `main`: when a zone closed, its door cut the connections after 0.7 s though
  the arena may wait 0.8 s for the last signatures, so players could read "Connection to server lost" instead of why. The door now
  waits for the arenas (`ARENAS_END`; test `a_slow_arena_still_says_goodbye`).

## 2026-12-31 — Team versus merged into the Killer Wasp branch; no ship changes and `.join` (owner)

- He tested the online build: "it works". Normal merge of `main` (34e6b4f), both sides kept; before it: branch `backup-killer-wasp-before-versus`. Network version 22.
  The stats window has one list of whose stats it shows (`stats_window::Source`): Base Duel, Killer Wasp, Team versus. SVS, King and Team versus bots: files as on `main`.
- His decision: the full-energy rule isn't for Killer Wasp. Then: no ship changes there at all, newcomers watch, `.join` (`modes::wasp::join`).
- The state of a match as told has a new form (`VERSION` 2 in `modes/wasp/net.rs`) while the network version stays 22 as he wants: everybody needs this build.
- Next: his test; the merge into `main` is his.

## 2026-12-31 — The final build of the branch: `.join` at once, all numbers, Team versus online (owner)

- His words: "never have to wait for the bot", stats with "a thorough drill-down", and "a 100% complete status, including the networking for the team versus and king of
  the hill modes".
- `.join`: at once, whatever the bot does (`wasp/join.rs`); no more waiting line. A queen starts just outside the first pod.
- Killer Wasp keeps 78 numbers (`wasp/stats.rs`, `wasp/score.rs`), in the window (five pages, a sheet for each pilot), the records and `?stats`.
- Team versus over LAN and internet, in the list of ready-made zones: seats, substitutes, `?return`, groups, waits, ratings, records. Tests: `a_team_versus_match`, also over a
  bad connection; two real programs on one machine.
- King of the Hill was online already (its tests: `king_of_the_hill`, also over a bad connection); crowns beside Killer Wasp and Team versus are tested now.
- **Network version 23.** Directories and Zone Hosts must be of this build: a pilot's numbers can be longer than older ones take.
- Not built, from Team versus' design: several matches at once (L63), its numbers in the Game mode editor (L64).
- Not tried: two separate computers, and a Killer Wasp or Team versus match over the real internet. That is his test.
- Next: his test; the squash-merge into `main` is his.

## 2026-12-31 — Team versus: several matches at once, any map, rules to click on (owner)

- His words: "let's get several team versus matches at once from one queue", "this game mode will need to be able to be paired with a user's map", and start spots that a scan finds
  "in an appropriate coordinate and radius automatically". Built: design sections 11 to 13; leftovers L62 to L64 settled, L65 to L67 new.
- `?return` before the match begins: he remembered it so; now it is so.
- Tests: copies in `versus_tests.rs`, `two_versus_matches_from_one_queue` (real connections: two matches, a broken connection, back to the seat in the other arena),
  `team_versus_is_paired_with_a_map` (builder, flying, saving). Scan tried on 16 maps of the reference folder.
- **Network version 24**: everybody needs this build, directories and Zone Hosts too.
- Not tried: two separate computers, and the real internet. Next: his test; the squash-merge into `main` is his.

## 2026-12-31 — "Indigo killing masterofpuppets, which didn't happen" (owner's test)

- First test over the real internet: his Zone Host at home behind a play.gg tunnel, Killer Wasp with bots. His game refused to sign the host's record.
- Cause: the recorder kept the name of a bot by its number. When a bot left and another came in the same tick (balancing, a new line-up), the second one got the first one's number;
  everybody was told his name, the record had the old one's, and his numbers went on from the old one's. Now the recorder looks at `Player::stay` and begins anew.
- Also: word of a death on its way while the bots change places is no fault (`witness.rs`, `one_by_one`).
- Test: `a_bot_in_the_place_of_another_kills_by_his_own_name`, both ways. No new network version: the fix is mostly the host's, so the Zone Host needs the new build.
- His Linux server said "kind must be none, carry, warzone, turf flags, turf or base duel" about his Team versus zone: its program was older than the newer modes; a beacon alone
  doesn't bring a newer one. The message now says that a newer version is needed. Test: `the_newer_modes_run_on_a_server`.
- Owner: "Enter an address..." is out of Local VS. (his friend was confused; LAN beacons show there by themselves). It stays in Zones, Online Zones, for zones in no directory,
  behind a tunnel or a VPN.
- Owner: "Directories..." beside Online Zones is called "Add Zone..." now and opens the same window (directories, or a zone's address).
- Owner: kill messages in the middle of the screen as SubSpace/Continuum, ours in yellow (`kill_notes.rs`; "Kill messages over the game" in DESIGN).
- Owner said yes: short game notices are over the game like the kill messages, not in the chat. `?kill`, `?enter` and `?leave` really choose the place now (before, `?enter` and
  `?leave` only said so). Noticed and asked: Continuum says "AntiWarp engaged by: NAME" when a warp is stopped; ours says nothing.
- Owner said yes: "AntiWarp engaged by: NAME" is there, for warp, portal and attaching (`Event::AntiwarpEngaged`; test `who_is_stopped_by_antiwarp_is_told_by_whom`). No new network
  version. Noticed and asked: how far an antiwarp reaches (L69).
- Owner said yes to that too: a circle round the enemy's ship, and only if he is in the part of the map our radar shows (`antiwarp_reaches_in_a_circle_and_on_the_radar`).
  No new network version, but each pilot's own game decides whether he may warp, so everybody should take this build.
- Owner: differences noticed in the reference folders are saved for now, not asked one by one (C7 to C9 in the leftovers); he wants sweeps through those folders in the future.
- Next: the squash-merge into `main` is his.

## 2026-12-31 — The pilot database, step 1 (branch `oath-networking`)

- The owner's new direction after a long talk: one pilot database with as little power as possible, directories that only list, OAuth-like tickets at a zone's door. Design and plan: `docs/superpowers`, 2026-12-31.
- Built: the ticket (`accounts::ticket`), the database gives them (`desk/tickets.rs`), a service with pilots only (`directory`, `zones = no`), the door (`server::gate`), the game fetches one after the zone's files
  (`client/src/lan/ticket.rs`), the window Pilot Database (`pilothost`), a download for Linux servers.
- **Network version 25**, directory messages 12: everybody needs this build, servers too.
- Measured: a ticket has about 750 bytes; signing 500 takes 23 ms, checking 500 takes 19 ms.
- Found while building: a message's list holds 2000 entries, so the door's file counts for itself; two of our test programs took minutes for the work of a new name without `light_work`.
- An independent review found no way in without a ticket, and five ways an honest player was kept out or an owner misled (a dead or an old directory first in the list; a clock set while running; `?go` after
  2000 others came; [Take the new one] could end tickets). All fixed, each with a test.
- Next: the owner's test (`docs/PILOT-DATABASE-TEST-GUIDE.md`), then step 2 (recovery by email at once; codes, words and the 7 days go).

## 2027-01-01 — Step 2: a pilot back by email at once, and no hitches (branch `oath-networking`)

- **Network:** through the real network code, one fight, server and games on one computer. Time a position needs to all others: with 20 pilots half of them 5.8 ms before, 1.2 ms now; with 120 pilots 8.1 ms before, 2.1 ms
  now, the slowest 18.7 and 10.1 ms. An arena waited for the disk and for signatures whenever a pilot came in; writing a page of records took 13 to 17 ms with 3000 known people, now 0.4 ms.
- **Recovery by email** as in the design, section 4. Pilot codes, 12 words, requests and the 7 days are out of the code. Network version 26, messages about pilots 13; pilots of builds before don't show any more.
- `mail.txt` on a Linux server may be written in two steps now.
- An independent review found one real hole before anything was given out: with an old password a thief could undo a recovery. Closed, and each of its attacks is a test now (`an_old_password_undoes_no_recovery`,
  `codes_are_for_one_address`, `a_stranger_spoils_no_code`, `a_story_counts_only_with_a_ticket`).
- Not tested: a real mail server, the real internet.
- Next: his test, then step 3 (the locked safety copy).

## 2027-01-01 — Names, logging in by password, PFRS (branch `oath-networking`)

Done:
- The first start asks for a name; the plate at the top left of the hangar; a LAN name of its own.
- The pilot database is the Pilot Flight Reporting System (PFRS), `subspace-eternal-pfrs`. Its folder is still `pilot-database`, so nothing is lost.
- No computer keys: log in with the password, "Stay logged in" if wanted, [Log out everywhere]. Pilots of the build before log in once with their password.
- PFRS away: `^Name`, never locked out.
- An independent review found no way in without the password, and nine important faults (old keys that could still sign squad steps, logins that outlived a password change, lost answers, two pilots on one
  computer, two games of one pilot, and others). All are fixed, each with a test where one was possible.
- Test guide: `docs/PILOT-DATABASE-TEST-GUIDE.md` (Internet test 11).

Next: step 3, the backup of the PFRS. Then 4 (directory as a small program), 5 (chats), 6 (records), 7 (banned players); the 500-player project when the owner says so (L74).

Later that day, after the owner's test of this build (parts A to E passed on his PC):
- The pilot window shows the PFRS by the name its owner gave it, and no addresses; directories go by their names.
- No login window at the start and no pop-up about a PFRS that doesn't answer. The plate is 100 pixels further right.
- The PFRS tells its name (accounts protocol 15): all programs have to be of the same build.
- The owner copied the folder of a directory over that of his PFRS on a Linux server: "This zone is already running on this computer." Now a PFRS stays a PFRS (and a directory a directory) whatever is
  copied over it, and the reason is said once; `start.sh` and `stop.sh` end whatever else ran the same folder. Test: `a_directory_copied_over_a_pfrs_changes_nothing`.
- The program `subspace-eternal-directory-database` is `subspace-eternal-directory` now (owner); so is the folder it makes for a Linux server. Its window still says "Directory Database Host": asked.
- Zone Host looks for the zone's directories before the zone runs (owner: "listed there once it runs" read as if the directory weren't running): "directory online" and what to click, "no answer", or why it
  can't be used. Test: `a_directory_is_looked_for_before_the_zone_runs`.
- From a zone's question straight into the zone (owner): [Log in...] opens a small window for name and password, and once that is right he enters. The same after making a pilot because a zone asked, or with a
  code for a forgotten password. Tests: `from_the_password_into_the_zone`, `the_window_about_pilots_is_small`.
- The window about pilots is small and in the middle on every page, as high as its lines need (`panel::Pages::small`).
- The owner wants this branch merged as it stands. Step 3, the backup of the PFRS, is put off and gets a branch of its own: `docs/PFRS-BACKUP-PLAN.md`.

## 2027-01-02 — The network, bots exploding unhit, original warps (branch `networking-comb-and-general-ss-continuum-functionality`)

- Bots that exploded unhit or late: 18% of the deaths, even without any delay. The word of the death came in the tick in which the player's own copy of the shot would have hit; the shot then flew on.
  Now the death names its shot. Measured over a bad line: no such death in any set of bots, 0.5% in a long run. No physics or damage changed by it.
- Files and record copies have a stream of their own behind everything else, bots' positions go together, energy and items only to those who may see them. **Network version 28: all programs together.**
- As the original, in every mode but Killer Wasp and Sniper 1996: C7 to C9, round blasts, a proximity bomb on top of an enemy. Both modes are proven to play exactly as before.
- SNIPER.EXE read a second time: most confirmed, eight differences (C26 to C33). Ships now start spread over the middle 256 x 256 tiles (C27); the rest as in 1996, see below.
- The sweep of the reference folder: C10 to C25. Not read there: billing and directory protocols, most of Discretion's modules, several guides of ASSS and Gigamon, other bots' readmes, cheat notes,
  a full disassembly of Continuum, pictures, sounds and maps.
- Not done: an independent review; a test over the real internet.
- Later that day the owner asked for Continuum's own program to be read: `docs/CONTINUUM_FACTS.md`. It confirmed most of C10 to C23 (built), disproved C16, C20 and C22, and corrected C9 and
  the rule for proximity bombs close to an enemy, built that morning from C nullspace. Sniper 1996 follows its program in C26 to C33.
- His answers the same day: C35 to C45 as in Continuum (built), C34 stays ours.
- C46 (a turn begins slowly) built. The test for bots that die without a hit looked for blasts only 150 px around; a thor's now reaches 400, so it counted real hits as misses and failed
  on GitHub. It knows each blast's size now and counts three games. Bots dying without a visible hit over a bad connection: about 1 to 2% (3.3% that morning).
- C25: the modes, maps and voice messages wait for their own time (`docs/leftovers-to-be-considered.md`).
- His answer: small settings and staff commands later. Wormholes were read in Continuum's program (`docs/CONTINUUM_FACTS.md`).
- C47 (wormholes keep their destination for `SwitchTime`) built.
- Tested by the owner ("this played great") and merged as #36. `docs/HANDOFF.md` is written anew for the next session.
