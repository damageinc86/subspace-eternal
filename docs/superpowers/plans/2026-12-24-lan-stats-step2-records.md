# Lasting LAN stats, step 2 (records and windows) Implementation Plan

> Built by the session's own agent, tests first (the owner's approved way of working).

**Spec:** `docs/superpowers/specs/2026-12-24-lan-stats-design.md`.

- `server::records`: the numbers (named counters, so later versions can add some), a
  person's record, a match, and the view of a book that windows show and that travels
  to players. Keys never travel: only names.
- `server::book` keeps, for each person and arena, a season and an all-time record. The
  reset clears the season. Version 1 books are still read. Matches go to
  `<zone>.matches`, one after another.
- `lan::recorder` (client) watches the beacon's world: events, ship and flag time, the
  mode's news. Kills on bots and on people are counted apart. Bots stand in a match's
  table, but have no record.
- What hit whom: `Event::Damaged` names the weapon; `Hurt` carries it and is always sent.
- A match: a Base Duel match, a turf round, a flag game; else a visit, from the first
  person in to the last one out. With no person in it, nothing is kept.
- Windows: `?records` and a button in a beacon; hangar: Data Terminal, Pilot records.
- `PROTOCOL` 7.
