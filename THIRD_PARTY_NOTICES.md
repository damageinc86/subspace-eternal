# Third-party notices

Subspace Eternal as a whole is under the GNU AGPL, version 3 or later (`LICENSE`). These parts come
from other projects, whose licences require the notices below.

## nullspace (C++) by plushmonkey — MIT licence

https://github.com/plushmonkey/nullspace

The weapon, damage, prize and item rules (`crates/sim/src/weapon.rs`,
`world.rs`, `prize.rs`), the prize and notice messages, and the sound
rules (wall bounce, ship explosion) follow this project.

```
Copyright (c) 2021 plushmonkey <plushmonkey.ss@gmail.com>

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
```

zero (https://github.com/plushmonkey/zero, same author and licence) is
followed for the bots: the SVS and Trench Wars behaviour trees
(`crates/bots`), the flag-room finder (`crates/bots/src/sector.rs`) and the
Javelin's bomb prediction. `crates/bots/src/zero/` is a translation of
zero's code (commit b3858f8) under the MIT licence above; each file there
names the zero file it comes from.

## zubspace by Peter Kieltyka and contributors — MIT licence

https://github.com/pkieltyka/zubspace

The built-in sound files in `assets/sounds` were taken from this project's
`assets/sound` folder (they are the Continuum game's sounds), and the
rules for when the engine sound and low-energy alarm play follow it.

```
MIT License

Copyright (c) 2026 Peter Kieltyka and zubspace contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Fonts built into the game (SIL Open Font License 1.1)

- *Squarish Sans CT* by Tim Larson (menu labels).
- *Julius Sans One*, Copyright (c) 2012 LatinoType (luciano@latinotype.com),
  with Reserved Font Name "Julius" (big radar sector names).

Both are licensed under the SIL Open Font License, Version 1.1
(https://openfontlicense.org); the full licence texts are in the source
under `assets/fonts/`. The fonts may be used, shared and changed freely,
but not sold on their own.

## Ship settings editor arena tileset

The tileset inside `assets/maps/editor-preview.lvl` is the "trench wars
jav league" tileset,
taken from `Javs.lvl` in the subspace-infinity project's map collection in
the project owner's reference folder, at the owner's request (2026-12-08).
Its own pictures credit the map to "banzi fuq (aka influx_)", "digi, skater
+ more". No licence was published with it.

## Trench Wars map and settings

`assets/maps/trench.lvl` and `assets/ships/trench.conf` are the Trench
Wars zone's own map and settings, from the project owner's archive, kept
so the test zone and its tests use the real ones. They belong to their
makers (the Trench Wars staff); no licence was published with them.

The same goes for the round timer, chevron and VICTORY/DEFEAT pictures in
`assets/packs/trench/`, read in from the zone's `cntrtimer.lvz` (kept as
`assets/packs/trench-source/cntrtimer.lvz`, from the owner's archive).

## ASSS (A Small Subspace Server) by Grelminar

`crates/modes/src/king.rs` (King of the Hill: when rounds start, the messages, how a
crown is won back) is ported from `src/core/koth.c` of ASSS, Copyright (C) Grelminar
and the ASSS contributors, GNU General Public License, version 2 or later. Changed
2026-12-30: rewritten in Rust, a round ends with one crown left.

## Read for facts only (no code taken)

- nullspace-rs (Rust) by plushmonkey, https://github.com/plushmonkey/nullspace-rs:
  no licence is published, so it is only read to cross-check rules.
- Otherwise ASSS, and its C# port Subspace Server .NET (GPL): read for setting names,
  units and server rules (e.g. how brick walls are laid).
- oss-client (GPL): read for comparison only.
- mervbot-trench and MERVBot (no licence): read for the Trench Wars turf
  rules and timings only.

## Pixel Space Complete Pack by CipriEnt

https://ciprient.itch.io/pixel-space-complete-pack

The planet and nebula animations around the hangar. Licensed to the owner
for use inside the released game; not part of this repository and not
covered by its licence.

## Network libraries (LAN play)

Compiled into the game from crates.io, unchanged: `quinn`, `tokio`, `rcgen`,
`sha2`, `socket2`, `ctrlc` (MIT or Apache-2.0), `nix` (MIT), `rustls` (Apache-2.0, ISC or MIT),
`rustls-webpki` and `untrusted` (ISC), `ring` (Apache-2.0 and ISC), `subtle`
(BSD-3-Clause), `if-addrs` (MIT or BSD-3-Clause), and what they need under the
same licences. `Cargo.lock` lists the versions; each one's notice is in its
source on crates.io.

Tickets of the pilot database: `jsonwebtoken` (MIT), `serde`, `serde_json`, `base64` and `signature`
(MIT or Apache-2.0), unchanged, from crates.io.

## Mesa (only in the download for Windows servers without a graphics card)

`opengl32.dll` and `libgallium_wgl.dll` of Mesa 26.2.4 (https://mesa3d.org, MIT licence), as built by
https://github.com/pal1000/mesa-dist-win, unchanged. They contain LLVM (Apache-2.0 with LLVM exceptions).
