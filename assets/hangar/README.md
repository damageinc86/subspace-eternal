# Hangar pictures

- `back.png`: the owner's pixel-art "Hangar 18" (Hangar-FullPack,
  `no_signs/hangar.png`, 2026-12-13), 640x360 on a see-through background
  (the game draws its starfield behind it). `layout.txt` says `pixel 3`:
  one art pixel is 3 game pixels, so the scene is 1920x1080 game pixels.
- `animation.png`: the same hangar animated (`no_signs/animation.png`):
  60 frames of 640x360, 6 across and 10 down; their times are the
  `durations` line in `layout.txt` (from the pack's `animation.json`).
- `layout.txt`: the picture's size, the deck outline the ship flies inside
  (its walls and the blue barrier are outside it), the parked ships and the
  four stations (see `crates/client/src/hangar/layout.rs`).

A `hangar` folder next to the program overrides any of these files (an
own `back.png` without an own `animation.png` shows still).

## Space around the hangar (not in this repository)

`layout.txt` also names a backdrop and two animations, drawn only when
their files are in the `hangar` folder next to the program:

- `hangar/backdrop.png`: the owner's blue/purple backdrop.
- `hangar/neptune/*.png` and `hangar/nebula/*.png` (the nebula is
  `dark_nebula`, 32 frames of 96x96, owner 2026-12-13): frames from the
  **Pixel Space Complete Pack by CipriEnt** (https://ciprient.itch.io/pixel-space-complete-pack),
  bought by the owner. Its licence allows shipping them inside the released
  game but not uploading them to a public repository, so they are never
  committed here.

They live in the owner's **private** repository
`damageinc86/subspace-eternal-artwork-assets` (folder `hangar/`). The
release builder checks it out into `art/` (needs the `ART_TOKEN` secret, a
read-only key) and `crates/client/build.rs` bakes the files into the game.
Builds without it simply leave them out. Loose files in a `hangar` folder
next to the program still win over baked-in ones. Locally:
`SSR_ART_DIR=/path/to/art cargo build`.
