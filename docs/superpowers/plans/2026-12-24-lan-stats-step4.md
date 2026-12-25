# Lasting LAN stats, step 4 (recount, impossible numbers, comparing notes, copies)

> Built by the session's own agent, tests first; a fresh reviewer at the end.

**Decided by the owner (2026-12-24):** no security chip, no online time stamps, no key
tied to a Windows account (Linux and Mac releases will come), no moving seal key. Yes to
comparing notes and to copies on every player's computer: for LAN games only, never online.

- **Recount.** A page lists what happened to people, one by one (`deed` lines: kills with
  the weapon, flags, tiles, rounds). Anybody's game adds its totals up from that again, and
  compares each kill with what it saw. A match shows its story.
- **Impossible numbers.** More time than there was, more kills with ships or weapons than
  kills, a streak longer than all kills, dying faster than one can come back. Marked "ODD".
- **Notes.** The beacon signs how far its record goes (a key of its own for each chain,
  named in the chain). Players' games pass the newest such notes on to each other in any
  beacon. Each can be proved; a false one can't be made up. Only entries that are safely
  on the host's disk are signed.
- **Copies.** Each player's game keeps the whole record of the arenas it was in, up to
  500 MB in all. It names the matches that are missing; and the host can have a lost
  record put back: his window of beacons gets [Put back records], used at the next
  deployment, with the present record kept aside. The chain says that it was put back.
- `PROTOCOL` 10. Records of step 3 go on.
