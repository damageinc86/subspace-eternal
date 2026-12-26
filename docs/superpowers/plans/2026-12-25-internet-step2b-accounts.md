# Internet play, step 2b: pilot accounts. Plan

**Spec:** `docs/superpowers/specs/2026-12-25-pilot-accounts-design.md` (approved 2026-12-25).
**Executed inline**, one task after the other, each with its tests; a fresh reader reviews the whole.

## Decisions made while planning

- **A pilot's id is his first computer's public key** (`online/player.key`), not the master key's.
  Records and owners in zones are kept under that very key, so they carry over by themselves
  (L31). It stays his id when that computer is removed.
- **A zone looks up every key in its book**, whether the game claims to have an account or not:
  a computer of a pilot is that pilot, a removed one is refused, an unknown one is a guest with `^`.
  So a removed first computer can't come back as "somebody without an account".
- **Every deed names the pilot's entry before it**, so an old one can't be used again. `Stop` names the
  request instead and stands alone: it works without the database.
- **One Argon2id** over the password (salt: book and name). Of the result one half goes into OPAQUE, the
  other locks the master key.
- **Accounts have their own connection** to the directory's port. Old directories refuse just that.
- **A zone tells games only which book it uses.** Games find the database through their own directories:
  the zone's own address for it may be one inside its home.
- Labels of computers and when they were last there: with the database, for the pilot only, not in the book.

## Tasks

1. `accounts` (crate): `book.rs` entries, state, 7 days, a zone's view; `lock.rs` password, master key,
   words; `say.rs` messages. Attacks as tests.
2. `accounts::desk`: the database's side (register, log in, devices, renew, requests, mail codes,
   limits), kept on disk; `accounts::mail`. Directory carries it; Directory Host's two pages.
3. `accounts::pilot`: the game's side, without a screen (worker thread; making, logging in, stopping).
4. Zones: the zone's copy of the book, fetched and checked; the door; `^`; owners; Zone Host's settings.
5. The game: "Your pilot" window, question on joining, warnings, `?password` and friends.
6. All real programs together, review, guide, test build.
