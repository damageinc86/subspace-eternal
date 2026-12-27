# Internet play, step 5: the pilots outlive any server

**Approved by the owner on 2026-12-26** (approach: one keeper at a time that anybody can succeed; first question Q35).
His rules: one player, one pilot, one set of password, recovery email and 12 words, however many directory servers
there are; nobody may be needed for it to go on; no volunteers may be needed.

## What he gets

- **A backup.** On another computer Directory Host offers [Be a backup of another directory...]: type its address; the main
  one shows "somebody wants to be a backup" with a short code that is the same on both screens; [Accept].
- The backup copies everything, passwords' check values and waiting messages too.
- **The main one is gone:** the backup goes on by itself: after 3 minutes if more than half of the zones the
  main one had last come to it, or after 10 if anybody at all comes. Zones and games find it without anybody
  typing its address: it stands in the book.
- **It comes back:** it sees that another goes on, and is its backup from then on. What was written there meanwhile
  is put into the book again. [Hand over] makes it the main one again.
- **All are gone:** anybody with a copy (every zone, every pilot's game) starts [Carry on a lost directory...]. Zones and
  games take that only if they heard nothing of the old ones for 30 days, or their owner says so.
  Players type their password once more.

## How

- The book's id stays the first keeper's key for ever; accounts, letters and passwords don't change.
- Two new entries: `Keep` (the keeper's address, and the spares in order) and `Take` (another keeper goes on;
  signed by him). An entry is signed by the keeper of its time. The entries of these two kinds alone (the *line*)
  prove who keeps the book; every answer to `Which` carries them.
- **Whom to follow:** the line with more `Take`s, if it goes on from ours: the first entry of theirs we lack follows on
  what we have, and no `Keep` of ours after that point took this spare off the list. Same number of `Take`s but
  different: refused, and said aloud. Our entries after that point go; the old keeper hands them to the new one.
- **Mirror:** the backup asks for entries as a zone does, and for the files that changed.
- Not signed by everybody and not voted on by strangers: anybody can make up zones. Zones only keep a named spare
  from going on too early.

## One set of pilots for everybody (owner, 2026-12-26)

"I don't want to allow an island to form"; agreement must come about by the programs alone, and everything must work
the same self-hosted at home as later on a VPS (which he can't pay for yet).

- The book's id (public: the first keeper's key) is built into game, Zone Host and Directory Host. They take no other
  book. Directory Host offers no separate database: a new directory shares these pilots, or asks to be a backup.
- The id says nothing about a computer or address. From home to VPS: the VPS becomes a backup, then [Hand over].
- Test builds are locked to a test book that works the same. Names never become free, so the owner starts a clean book
  when he opens to the public; its id goes into that release. Only for this the program can still make a new book
  (not offered in the window to others).
- Both sides of a gap wrote: the line everybody follows stays; the rest is put in again. A name given on both sides
  stays with the one in that line; the other pilot must choose another.
- Several carry on a lost book: the one most known zones hold.
- A changed program can still make its own island. It can't touch these pilots.

## Not in this step

Equal keepers (possible later with the same book). Names given while no keeper answers: who has no pilot plays with `^`
in front, as now.
