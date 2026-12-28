# Walls as solid as they look: design

Approved by the owner 2026-12-28. Branch `tileset-angle-collision`, from `main`.

## Why

In SubSpace/Continuum a wall tile stops ships with its whole 16 x 16 square,
even where its picture is black (see-through). In a slanted corridor pilots
catch on corners they can't see. The owner wants walls to be as solid as they
look, in every existing `.lvl` and every new one. This departs from
Continuum's physics on purpose; everything not named here stays as it was.

## What it does (approved)

- **Follow the artwork.** A wall tile's shape is read pixel by pixel from the
  map's own tileset, or the game's built-in one. Pure black = open. No setup.
- **Completely black wall tiles stay fully solid** (owner): they are meant as
  invisible walls of a full square.
- **Round ships.** Against walls a ship is a circle of its radius, so flat
  walls feel exactly as before. Gaps too small for a ship (chain-link fences,
  lettering) are glided over.
- **Bounce off the real angle**, with the map's bounce speed loss. Flying
  parallel to a slant never touches it.
- **Shots too**: they pass the black part and hit the artwork.
- **Sealed stays sealed.** Where following the artwork would let ships into a
  place they couldn't get to, the walls responsible stay as in Continuum.
- **Unchanged:** doors, bricks, asteroids, stations. Bots plan around whole
  squares.
- **On everywhere**, never from a player's own graphics, so all players in a
  game have the same walls.

## Approaches

1. **Pixels from the tileset, worked out per map (picked):** any angle or
   curve, any map, nothing to set up; costs a moment when a map is entered.
2. A fixed list of slope shapes matched to tiles: simpler and faster, but
   misses curves, odd angles and most custom art.
3. Map makers mark their slopes: exact, but does nothing for old maps.

## Left to the builder

- "Too small for a ship": the smallest ship radius in the arena's settings
  (at most 15). The same filled-in shape is used for shots, so a bullet can't
  slip through a chain-link fence.
- "A place they couldn't get to": two areas Continuum kept apart, or anywhere
  more than 40 pixels beyond where a ship could be.
- Slopes flatter than about 8 degrees, and bumps of a pixel or two, count as
  flat, so worn-looking walls still bounce straight.
- Almost-black pixels that aren't pure black are drawn, so they are solid.
