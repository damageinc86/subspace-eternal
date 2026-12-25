# LAN play stage 2 (full play in the built-in zones) Implementation Plan

> Built by the session's own agent, tests first; one fresh reviewer at the
> end (the owner's approved way of working).

**Goal:** everything that happens in SVS and Trench Wars alone also happens
between two computers (owner, 2026-12-24: "full gameplay"). Joins the design's
stages 2 and 4, for built-in zones; own crates and downloads stay stage 3.

**Spec:** `docs/superpowers/specs/2026-12-23-lan-play-design.md`

**Architecture:** `World::role` says who decides: `Alone` (as ever), `Member`
(a player's computer: owns his ship only) or `Host` (the beacon: owns bots and
all shared things). What an owner did that others must hear goes to
`World::sent`. The beacon runs a whole `Game` without a screen (`lan::host`),
behind the `server::Arena` trait.

**Changes to the design, found while planning**
- The host sends the greens themselves instead of seeds. Seeds only give the
  same greens if every computer counts players and ticks alike.
- The host judges flag touches from the ships it sees, instead of being asked.
- Mines, bricks and deaths travel reliably; other shots as datagrams.

## Global Constraints
- Playing alone gives exactly the same results (`tests/unchanged.rs`).
- `sim`, `modes`, `bots`: no new dependencies.
- A datagram may arrive before any reliable message sent earlier.
- `PROTOCOL` 2.

## Tasks
1. `sim`: `role`, `sent`, `fire_remote`, `died_remote`, `respawn`, `set_doors`,
   `brick_for`; `Member` runs no doors, flags, seeds or death greens.
2. `net`: messages for shots, deaths, damage, greens, bricks, riding, doors,
   flags, points, warps, mode state and mode announcements.
3. `server`: `Arena` trait; the room relays, the arena decides.
4. `modes`: a turf state that can be sent and shown.
5. `client`: `lan::wire` (world to messages and back), `lan::host`, the
   session's new half; bots, chat with bots, `?time`, stats of the mode.
6. Tests over the in-memory network: hits hurt only the one hit, each death
   counts once for everybody, greens go once, flags have one holder, bricks and
   doors agree, riding, a Trench round with bots, late joiner sees it all, all of
   it also at 150 ms and 5 % loss.
7. Review, docs, test build.

**Not here:** own crates, Base Duel (needs own crates), `?go`, host commands,
lag limits.
