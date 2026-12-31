# Built-in graphics

Original SubSpace / Continuum default graphics, supplied by the project
owner (2026-11-28) from their Continuum installation. Built into the
client so it works with no setup; a `graphics` folder next to the program
overrides any of them (ship packs, custom tilesets).

| File | Picture | Layout (columns x rows of frames) | Animation |
|---|---|---|---|
| `tiles.bm2` | map tiles 1-190 | 19 x 10, 16 px | - |
| `ships.bm2` | the 8 ships, 40 directions | 10 x 32, 36 px (4 rows per ship) | - |
| `over1.bm2` | small asteroid (tile 216) | 15 x 2, 16 px | 30 frames / 150 ticks |
| `over2.bm2` | large asteroid (217, 2x2 tiles) | 10 x 3, 32 px | 30 frames / 150 ticks |
| `over3.bm2` | small asteroid 2 (218) | 15 x 2, 16 px | 30 frames / 150 ticks |
| `over4.bm2` | space station (219, 6x6) | 5 x 2, 96 px | 10 frames / 100 ticks |
| `over5.bm2` | wormhole (220, 5x5) | 4 x 6, 80 px | 24 frames / 250 ticks |
| `goal.bm2` | goal (172) | 9 x 2, 16 px (row 0 own team, row 1 enemy) | 9 frames / 50 ticks |
| `tallfont.bm2` | text font (menus, lists) | 48 x 16 characters of 8 x 12 px; chars 32-127, 2 rows per colour, 8 colours: white, green, blue, red, yellow, purple, orange, pink | - |
| `nightwasp.png` | the Nightwasp, a 9th ship removed from early SubSpace | 10 x 4, 36 px (one ship) | - |
| `flag.bm2` | flag (170) | 10 x 2, 16 px | 10 frames / 100 ticks |

Pure black is see-through. Timings follow the nullspace-rs reference client.

**Weapons and HUD (wired in Milestone 4, layouts as nullspace-rs):**
`bullets` 4 x 10 frames of 5 px (rows 0-3 bullet L1-L4, 4 inactive burst,
5-8 bouncing L1-L4, 9 active burst); `bombs` 10 x 13 of 16 px (rows 0-3
L1-L4, 4-7 EMP, 8-11 bouncing, 12 thor); `mines` 10 x 8 (0-3 L1-L4, 4-7
EMP); `shrapnel` 10 x 6 of 8 px (0-2 L1-L3, 3-5 bouncing); `exhaust` 19 x 2
(row 0); `rocket` 13 x 2 (26 frames); `Icons` 9 x 6; `icondoor` 12 x 2.
So a weapon's level and type (from prizes) choose its row: picture and
sound both follow the level.

`bullets.bm2` was replaced on 2026-11-28 with the Continuum default (from
zubspace's `assets/graphics`): the earlier file was a PNG from a custom
pack (24 x 60, solid colour rows). All other `.bm2` files here are
identical to that Continuum set. A test checks every built-in sheet.

`king.bm2` (the crown after a name, 10 frames in a second) and `kingex.bm2` (your crown's
time, top right) are drawn since 2026-12-30.

Also stored, layouts to be confirmed when they are wired in: `bullets`, `bombs`, `mines`, `shrapnel`,
`explode0/1/2`, `empburst`, `repel`, `rocket`, `prizes`, `exhaust`, `warp`,
`spark`, `trail`, `wall` (bricks), `turret`, `turret2`, `shield`, `super`,
`bombflsh`, `warppnt`, `powerb`, `colors`, `engyfont`, `hlthbar`,
`dropflag`, `icondoor`, `Icons`, `gradient`, `spectate`,
`ssshield`, `led`, `radarh`, `radarv`, `disp`, `damage` (all `.bm2`).

`ledblue.bm2` and `ledgreen.bm2` are the owner's blue and green LED digits
(2026-12-09, sent as JPEGs): rebuilt pixel for pixel on `led.bm2`'s shape
with the owner's colours, so the JPEG blur is gone; the lit segments were
then made bolder, as bright and saturated as the red ones (owner,
2026-12-09). Blue shows
the frequency, green the flags, red (`led.bm2`) the bounty on `disp.bm2`.

`nightwasp.png` comes from the owner's archive `old125ships/ships.bm2`
(SubSpace 1.25, dated 1997-08-30), whose `installation.txt` says the
Spider slot holds the Nightwasp; rows 8-11 of that sheet.
