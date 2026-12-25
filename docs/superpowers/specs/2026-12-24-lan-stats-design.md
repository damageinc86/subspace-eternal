# Lasting stats for LAN games: design

Status: **approved by the owner, 2026-12-24.** Built step by step; see `docs/PROGRESS.md`.

## What it is for

When somebody hosts a zone again, today or next month, everybody's score and
records are still there. The host can't quietly change them.

**Decided by the owner (2026-12-24)**

- LAN history stays in home LAN games. It never goes to an online profile, server
  or ranking.
- A returning player gets his points, wins and losses back, as in Continuum, until
  the host resets the scores for that crate or beacon with the game's own reset.
- Kills on bots count apart from kills on people.
- Use every protection we can find against a host who alters results.

**Not part of this:** online stats, logins, global rankings, stats for playing alone.

## What players see

1. **The scoreboard goes on.** Come back to a zone and your points, wins and losses
   are as you left them, for each arena. A new player starts at nothing.
2. **[Reset scores]** for the host, beside each beacon in "Currently deployed LAN
   beacons" and for each crate in Storage Depot: "Do you really want to reset all
   scores of this zone? [Yes] [No]". It sets the scoreboard to nothing for
   everybody. The records below stay: the reset only starts a new season in them.
3. **`?scorereset`** still clears only your own scoreboard line. Records stay.
4. **Records window** in the game, and **Archive & Records** in the hangar: season,
   all time and single matches, for each arena and for the whole zone. Lists scroll
   with the wheel and light up under the mouse, like every other.
5. Each match says how sure it is: **confirmed by everyone**, **confirmed by some**,
   **unconfirmed** or **altered**.

## What is recorded

| | |
|---|---|
| Each match | date, arena, zone version, who played, teams, result, stats table |
| Fighting | kills and deaths on people, the same on bots, team kills, best streak, damage given and taken, whom you beat most |
| Weapons and ships | shots, hits and kills by weapon; kills, deaths and time by ship |
| Flags | taken, dropped, carried how long, claimed, games won and lost |
| Base Duel | what its stats window shows today |
| Time | played and watched |

A match is a Base Duel match, a turf round or a flag game. In an arena without any,
it is a visit: from the first person entering until the last one leaves.

## Whose record is it?

- **Players:** the game makes a secret key the first time and proves with it who you
  are. There is nothing to type or remember. A changed name keeps its record.
- **Zones and arenas:** each gets a hidden number of its own when built; older crates
  get one the first time they are deployed. Renaming changes nothing.
- **An edited zone keeps its record** (owner, 2026-12-24): a new map, settings, game
  mode or extended graphics change nothing for returning players; they still have all
  their stats. The version is noted beside each match.
- An arena is known by its hidden number, or else by its name in the zone. So one
  that was built anew under the same name goes on too. Of an arena taken out of the
  zone the records stay, and it goes on if it comes back.
- **If a friend hosts your zone from his computer, he starts a book of his own.** Yours
  stays with you.
- **Kept in the Windows user's own folder, not in the game folder.** Otherwise every
  new version of the game, unpacked in a new folder, would start at nothing.

## Protections

1. **Each computer signs for what it decides itself.** Your computer decides when you
   die, so it signs your deaths, who killed you and the damage you took. Somebody's
   kills on people are the deaths the others signed.
2. **All sign the result.** What the host decides (bots, flags, rounds) is told to
   everybody at once; each game keeps its own count of it and signs it.
3. **A chain.** Each entry holds the fingerprint of the one before, so nothing can be
   changed or taken out in the middle.
4. **Witnesses.** Each player's game remembers the newest fingerprint of the host's
   book. On joining, the host must show that today's book continues from there.
5. **Round by round.** Entries are written and signed as the match goes, so a match
   broken off on purpose shows.
6. (A seal whose key moves on: **not wanted**, owner, 2026-12-24. Instead: players'
   games compare notes, and each keeps a copy of the whole record.)
7. (The PC's security chip: **not wanted**, owner, 2026-12-24.)
8. **Recount.** The events of recent matches are kept; any game can add them up again.
   Impossible numbers are marked.
9. **The zone's fingerprint** beside each match, and a scrambled file (not built: L22).

An altered record is marked, never deleted. If the host's book is lost or damaged,
the game says so and starts a new one; it never stops anybody from playing.

**What can't be prevented**

- Nobody else was there: a match against bots alone stays "unconfirmed".
- Everybody works together.
- The host runs a changed game that tells everybody false things about bots, flags or
  rounds while playing. Your deaths and damage stay out of his reach.

## For the builder

- ASSS (`stats.c`, `persist.c`) keeps "forever", "reset" and "game" and sends the
  scoreboard from "reset". Our all time, season and match are the same three.
  Its saving every 180 s is the slowest we may be; we save at every round's end too.
- Signing Ed25519, fingerprints SHA-256. New dependency for signing only in `net`.
  Hello gains the player's public key and an answer to the beacon's challenge.
- The same key twice in one zone (a copied computer): the second plays without a
  record, and is told why.
- Never log keys or signatures' secrets. Log each match written, each check on joining
  and each mark.
- Witness state is only for checking. It isn't shown as history.
- Bots have no records.

## Order of building

1. Keys, zone numbers, the book, scores that come back, [Reset scores].
2. The full records and their windows.
3. Signing by everyone, the chain, witnesses, marks.
4. Recount, impossible numbers, games comparing notes, copies on every player's
   computer. (Built 2026-12-25.)

A test build after each. **Tests that decide it:** leave and return, restart the host,
a new game version in a new folder, reset, an edited zone; then a set of attacks:
change a number, take out a match, put back an old copy, break off a match, fake a
signature, copy a key. Each must show.
