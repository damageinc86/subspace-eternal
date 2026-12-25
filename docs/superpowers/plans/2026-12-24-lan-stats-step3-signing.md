# Lasting LAN stats, step 3 (signing, chain, witnesses, marks) Implementation Plan

> Built by the session's own agent, tests first; one fresh reviewer at the end.

**Spec:** `docs/superpowers/specs/2026-12-24-lan-stats-design.md`, protections 1 to 5 and 9.

- **The chain** (`server::chain`): one text file for each arena, `<zone>.<place>.chain`.
  Entries, each with the SHA-256 of the one before and its own text. It is the source of
  all totals: the book is added up from it on opening, so changing the book does nothing.
- **Entries:** who somebody is here (a number, a label, his signing key, his name); a
  *page* (what each person did since the last page, scoreboard lines, who was there, a
  match that began or ended); signatures; resets. What was in older books is carried over
  in the first entry.
- **A page** is written when a match begins or ends, before somebody comes in, every
  30 s when anything happened, and when the beacon ends.
- **Nobody's own key is told to others.** A label is SHA-256 of the chain's id and the
  player's key; the signing key is made for this one chain from the player's key.
- **Signing:** every game in the arena counts for itself what it sees (deaths, flags,
  rounds, scores), and what only it knows (its own deaths and damage). If the page
  agrees, it signs the page's fingerprint, which stands for all entries before it too.
  If not, it doesn't sign, says so in the chat and remembers it.
- **Witnesses:** every game keeps the newest fingerprint of each arena it was in. On
  joining the host must show that today's chain goes on from there.
- **Marks** of a match, over all its pages: confirmed by everyone, by some, unconfirmed,
  altered. The host's own signature doesn't count. Altered entries count no more.
- **[Check]** in the Records window: the player's own game gets the whole chain and
  checks all of it, with every signature.
- A match cut off by a crash is closed as "broken off" the next time.
- `PROTOCOL` 9.

**Attacks to test:** change a number; take out an entry; cut off the end; put back an old
copy; begin a new chain; break off a match; a false signature; a copied key; a host whose
page says something else than what was played.
