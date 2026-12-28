# Tileset angle collision: plan

**Goal:** ships and shots collide with a wall tile's picture, not its square.
**Spec:** `docs/superpowers/specs/2026-12-28-tileset-angle-collision-design.md`
**Architecture:** `sim::bmp` reads which tileset pixels are black;
`sim::walls` turns map + tileset into a wall shape per tile once per world;
`ship` and `weapon` ask it for contacts and slopes. A map without a shape
(built in code) keeps the old square rules exactly.

## Constraints

`sim` stays dependency-free, integer-only and deterministic. Flat walls give
the same results as before to the last unit. Bots' code is not changed.

## Review focus

- RLE8, 16, 24, 32-bit and damaged tilesets: same black pixels as drawn, never a crash.
- A ship already inside a wall (door shuts, brick, bigger ship): gets out as before.
- Settings with small or huge ship radii; very fast ships and shots.
- Maps edited after loading (`TileMap::set`): that tile is square again.
- Ship on a V of two slants or a worn wall: never stuck, never through.

## Tasks

- [ ] 1. `bmp::opaque_tiles(&[u8]) -> Option<Vec<[u16; 16]>>`; test every format
      against the client's own decoder on real tilesets.
- [ ] 2. `walls::Walls::fit(...)`: free places before/after, leaks, filled
      shapes. Tests: a sealed hollow stays sealed, a slant opens, black stays
      solid, a fence is filled.
- [ ] 3. Ships (`ship::glide`). Tests: flat walls equal the old rules over
      random flights; slanted corridor flown without touching; mirror bounce;
      random flights over real maps never enter a wall.
- [ ] 4. Shots. Tests: pass the black half, bounce off a slope, equal to the
      old rules on flat walls.
- [ ] 5. World, log line, developer overlay `SSR_SHOW_WALLS`, network version,
      test builds, documents.
- [ ] 6. Every map in the reference folder: loads, stays sealed, time taken.
- [ ] 7. Independent review; fixes; build for the owner.
