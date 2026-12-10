# Test data

Real files from the original game, used by automated tests.

- `svs/svs.cfg`: settings of a standard SubSpace (SVS) zone, supplied by the
  project owner (2026-11-28). The `sim` tests check the built-in SVS defaults
  against it.
- `svs/svs.lvl`: the SVS map, supplied by the project owner (2026-11-28).
  Plain `.lvl` (no embedded tileset): 30 903 tile records, 4 bytes each
  (x: 12 bits, y: 12 bits, tile id: 8 bits, little-endian). For the
  Milestone 2 map loader tests.
- `original-cd/*.cfg`: five `SERVER.CFG` files from the original 1990s
  SubSpace CD-ROM, supplied by the owner (2026-11-28). Renamed after each
  file's `Misc:SheepMessage`: `hello-dolly` (the base of `svs.cfg`),
  `alpha-zone`, `jolly-roger`, `mafia` (a buy zone: `[Cost]` prices, 3-minute
  timed game, 3 per team) and `castle`. They have 7 ships (no `[Shark]`) and
  no `Radius` key, and 139 keys fewer than `svs.cfg` (added later). Ship
  movement and `BounceFactor` are identical in all five and in `svs.cfg`.
- `modern/*.conf`: 18 later Continuum-era zone settings (eight sent first,
  ten more from the owner's Continuum folder the same day:
  Battlestar Galactica, Deva-Strikeball, EG Super Ships (speeds ~8000),
  Hyperspace, Omega Fire, Redstar, T3, Zone66, Deva Bombardment, Deva
  Abyss Base Wars). The first eight, supplied by the
  owner (2026-11-28): Deva, Powerball (ISOJ), Death Star Battle (SSCU),
  ASWZ (ISOJ), T3G, 17th Parallel (ISOJ), a modern SVS, and Chaos SVS
  (SSCX; same as the modern SVS except `PrizeFactor`). Flat files with the
  31 sections a zone sends to players (no `[Cost]`, `[King]`, `[Owner]`, ...).
  Used by `crates/sim/tests/zones.rs`, which flies every ship of every file
  here on `svs/svs.lvl`.
- `bdeg/bdeg.lvl`: a Base Duel map from the owner's zone, supplied by the
  owner (2026-12-10, allowed in the repo). Its eLVL section has 98 DCME
  regions (`EG1_0` .. `EG48_1`, one tile each, plus `SKIP_...` and
  `STYLE_BDEG` with no tiles), five `DCWT` wall-tile sets and a `DCID`.
  Used by the region tests (`sim::elvl`, `sim::map`).
