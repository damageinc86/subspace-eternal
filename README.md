# Subspace Eternal

A ground-up re-programming of the classic SubSpace / Continuum: original
physics, modern easy hosting, built-in editors and game modes.

Status: early development (Milestone 4 of 8 under way). See `docs/DESIGN.md` for the
plan and `docs/PROGRESS.md` for what is done.

## Licence

Copyright (C) 2026 damageinc86 and contributors.

Free, for the love of the game. This program is free software: you can
redistribute it and/or modify it under the terms of the GNU Affero General
Public License as published by the Free Software Foundation, either version
3 of the License, or (at your option) any later version (see `LICENSE`).
It is distributed in the hope that it will be useful, but WITHOUT ANY
WARRANTY; without even the implied warranty of MERCHANTABILITY or FITNESS
FOR A PARTICULAR PURPOSE.

In plain words: anyone may use, change and share it. Anyone who shares a
changed version, or runs a changed version as a server that players
connect to, must publish their source code under the same licence. Parts
taken from other projects keep their own notices (see
`THIRD_PARTY_NOTICES.md`).

## Trying it

Download the zip for your computer from **Releases**, unzip it, and run
`subspace-eternal`. Continuum's keys: arrows fly, Shift afterburner, Ctrl
guns, Tab bombs, Shift+Tab mines, Shift+Ctrl repel, Delete multifire,
Shift+Delete burst, Home stealth, Shift+Home cloak, End X-radar, Shift+End
antiwarp, Insert warp, Shift+Insert portal, F3 rocket, F4 brick, F5 decoy,
F6 thor; Esc then 1-9 changes ship; typing chats. Until prizes can be
picked up, type `?prize all` in chat to get every weapon and item.
Alone there is only one green on the map at a time (as in SVS); type
`?players 20` to see greens as in a busy arena.

Esc then O (or the Options button) opens Settings: zoom, fullscreen,
screen shake, light effects, HUD and radar size, sound, every key,
gamepad buttons and chat macros. Ctrl+S saves them to `settings.cfg`
next to the program.

Esc then Z (or the Zones button) lists the **Local Zones**: the SVS test
zone and a **Trench Wars test zone** with its turf flag game and 16 bots
(5 Spiders, 2 Sharks and a Terrier per team). In a zone, the "Game mode
details" button at the top right explains the rules. Select a teammate in
the F2 list and press F7 to attach to them (in Trench Wars only the
Terrier takes turrets).

To see the original graphics, put the `graphics` folder from SubSpace /
Continuum (with `tiles.bm2` and `ships.bm2`) next to the program.

## For developers

    cargo test      # run the physics tests
    cargo run --bin subspace-eternal

The Windows download appears under **Releases** when a release is
published on GitHub (Mac and Linux downloads are paused for now).
