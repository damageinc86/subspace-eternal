# LAN play stage 3 (the player's own zone crates) Implementation Plan

> Built by the session's own agent, tests first; one fresh reviewer at the end
> (the owner's approved way of working).

**Goal:** any zone crate can be deployed as a LAN beacon; whoever joins gets the
host's folders and files and plays it, every arena and mode of it.

**Spec:** `docs/superpowers/specs/2026-12-23-lan-play-design.md`: "What joining
downloads", "Downloads". Also the rest of stage 4: Base Duel, several arenas.

## How
- **One port.** The beacon's door thread takes connections. `Look` is answered
  with the zone's file list, `Ask` with a piece of a file (the joiner asks for
  so many at a time, so nothing piles up). `Hello` names an arena; the door hands
  the connection to that arena's thread. `?go` is a new `Hello`.
- **What is played** is always the host's crate as sent (`play`), never placed
  copies. A text crate is packed into such a crate for playing.
- `lan::files` collects (host), `lan::place` places (joiner), `lan::zone` is what
  both make games from.
- `from` lines in packs become relative to the game folder; old full paths are
  read from `conf\` or `library\` on.
- Placing works by unit: a folder in `conf`, `maps`, `arenas`, `library\packs`,
  `extended graphics`; a file in `crates`, `library\modes|maps|ships`. One file in
  the way renames its whole unit. Order: conf, maps, pictures; modes; packs;
  crate: each is repointed to the names those before it got.
- A file the player changed while the host's stayed the same is left alone.
- Host's order to warp a player moves the host's own picture of him at once, and
  older positions don't count until his computer did it. Otherwise a Base Duel
  round would end at once: everybody still seems to be in the middle.
- Damage taken is reported for Base Duel's stats.

## Global constraints
- Only the folders and endings the spec lists; 64 MiB a file, 256 MiB and 2,000
  files a zone, also when unpacking.
- No file of the player's is ever changed or removed, unless it is still exactly
  what an earlier download wrote.
- `PROTOCOL` 5.

## Tests that decide it
- The joiner's tree equals the host's, file by file, and the builders open it.
- Each row of the spec's table; every kind of clash at once, twice in a row.
- A cut-off or damaged download leaves nothing. Hostile paths are refused.
- A Base Duel match over a bad connection ends the same for all, stats too.
- Two arenas, `?go` there and back.
