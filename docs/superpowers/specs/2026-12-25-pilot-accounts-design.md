# Pilot accounts: design (step 2b)

Status: **approved by the owner, 2026-12-25**, with the five changes. It fills in "Your pilot", "Keys" and
"The name book" of `2026-12-25-internet-play-design.md`, and changes that design in five places,
listed under "Changes to what you approved".

Part 1 is for the owner, in plain words. Part 2 is for the builder.

---

# Part 1: how a pilot could be stolen, and what stops it

## The one rule

> **With your password, everything happens at once.**
> **Without it, everything takes 7 days, you are warned, and your password stops it.**

Somebody who has your computer or your email, but not your password, can ask to take over your
pilot. For 7 days every zone you enter, and your game, tells you so. You type your password, press
[Stop this], and it is over.

If you like, 12 recovery words stand above the password. They are the only thing that helps
against somebody who knows your password.

## What you do

| | What you do | How long |
|---|---|---|
| New pilot | name, password, email address if you like | at once |
| Your usual computer | nothing | |
| Another computer | name and password | at once |
| New password, and you know the old one | type both | at once |
| Computer lost or stolen | remove it from your list, with your password | at once |
| Password forgotten, computer still there | choose a new one there. You can play all the while | 7 days |
| Password forgotten, computer gone | a code by email, then a new password | 7 days |
| Somebody knows your password | 12 recovery words, if you wrote them down | at once |

## Who could try, and what happens

| Who | What he tries | What happens |
|---|---|---|
| A stranger | your name in a zone | Refused: his game can't prove that it is yours |
| A stranger | guessing your password | A few tries, then he has to wait. Your own computers aren't held up by it |
| A thief with your computer | plays as you | Works until you remove that computer from another one |
| A thief with your computer | a new password, to lock you out | 7 days, you are warned, your password stops it |
| A thief with your mailbox | a recovery code | 7 days, you are warned, your password stops it |
| Somebody who knows your password | everything | **He is you.** Only the 12 words take the pilot back |
| A bad zone | using your visit there to enter another zone as you | Refused: the proof is good for that one zone and that one visit |
| A bad zone | asking for your password | Your game never sends it. It is only typed in the game's own account window, which no zone can open or write in |
| The database's owner | reading your password | It never reaches him |
| The database's owner | guessing it on his own machines | Possible for weak ones, so the game refuses those |
| The database's owner | giving your name to somebody else | Zones that know you refuse it and warn their owners |
| The database's owner | "recovering" your pilot himself | Only if you gave an email address. Then 7 days, you are warned, your password stops it |
| Somebody who breaks into the database | any of the above | The same as the database's owner, no more |

## What remains (said plainly)

- **Away for more than 7 days:** a thief with your computer or mailbox can take the pilot
  meanwhile. The 12 words bring it back.
- **No email address, no words, computer gone, password forgotten:** the pilot is lost. The game
  says so when you leave out the email address.
- **A zone that opened today** knows nobody yet and has to believe the database.
- **A zone that can't reach the database** may let a stolen computer in until it hears that you
  removed it.
- **A virus on your computer** can read what you type. Nothing here helps against that.

## Changes to what you approved

1. **Password forgotten, computer still there:** it was "set a new one on that computer", at once.
   Now it takes 7 days. Otherwise a thief with your computer could lock you out at once.
2. **Only the password (or the words) stops a recovery.** It was any of your computers. Otherwise a
   thief with your computer could stop yours for ever.
3. **Your email address isn't kept.** The database keeps only a scrambled mark of it. To recover you
   type the address, and if it fits the mark, the code goes there. So nobody can steal or sell a list of
   addresses. The price: the database can't write to you by itself.
4. **`?password` opens the account window** instead of taking the password in the chat line, where a
   slip of a finger would show it to everybody.
5. **Outlook.com can't send the recovery emails.** Microsoft no longer lets other programs send with a
   password. Gmail works, with an "app password" that Directory Host explains step by step, for up
   to 500 emails a day. [Other...] takes any mail provider that allows it.

## What it looks like

```
YOUR PILOT                                   database: dir.example.com
  Name:            Destron
  Password:        [Change]
  Email recovery:  on                        [Change] [Turn off]
  Recovery words:  none                      [Write down 12 words...]

  Computers
    This one (Living room)      since 2026-12-26
    Laptop                      last seen yesterday          [Remove]

  [Another pilot...]
```

```
  ! Somebody asked for a new password for Destron, by email, on 2 January.
    It will count on 9 January. If this wasn't you:  [Stop this]
```

Directory Host gets two pages: **Pilot database** (on/off, how many pilots, look up a name) and
**Recovery emails**.

## Your records so far

Your game already has a key for public zones, and your results there are kept under it. That key becomes
the first one of your new pilot, so your results go on under it (leftovers L31). If several people
play on one computer, they go to the first pilot made there; the game says so.

## Without an account

A zone's owner chooses in Zone Host whether pilots without an account may come in. Usually yes.
They get a `^` before the name and no staff powers, as in the original (owner: yes), so they can't pass
for somebody who has an account.

---

# Part 2: for the builder

## Changed while building (2026-12-26)

- The pilot's id is his first computer's key, so old records and owners carry over.
- The game scrambles the email address itself: the database sees it only when a code must be sent.
- What a pilot brings to a zone is kept apart from the zone's book, and a zone hands requests about
  a pilot to his game. (A reviewer broke the first version in both places.)
- The game counts 7 days itself too, and repeats a stop until the database knows it.

## Keys and entries

- **Pilot id:** the fingerprint of the first master public key. Never changes.
- **Master key** (Ed25519): signs everything about the pilot. Never lies unlocked on a disk. The
  locked copy (XChaCha20-Poly1305 or AES-256-GCM, key from the password by Argon2id, own salt,
  strength stored with it) is kept by the database and by each of the pilot's computers. The local
  copy lets a pilot enter a rebuilt database with his password.
- **Device key** (Ed25519): `online/<database>/<pilot>.key`; the first pilot takes over
  `online/player.key`. Signs the zone's challenge, as `net::player::prove` does today, bound to the
  connection and the zone's certificate. A device key belongs to one pilot for ever.
- **Words key**, optional: BIP-39, 128 bits. Its public half stands in the book. Set with the
  password after a wait of 7 days, which the password can stop; changed only with the old words.

Each database has its own book and its own pilots. A game keeps one pilot or more per database.
A successor continues the book, and so the pilots.

| Entry | Signed by the database and | Counts |
|---|---|---|
| `register` (name, master, device, recovery consent) | master, device | at once |
| `device added` / `removed` | master (added: also the device) | at once |
| `new master` (password changed; also after a removal) | old master | at once; ends all open requests |
| `consent` (email recovery on/off) | master | on: at once. Off: at once |
| `asked` by device (new master) | that device, not removed | after 7 days |
| `asked` by email (new master) | nobody else, needs consent | after 7 days |
| `words asked` | master | after 7 days |
| `stopped` | master or words | at once |
| `new master by words` | words | at once; ends all open requests and removes all devices but the signing one |

- **When two rival:** words, then master, then requests. Of two requests the first that comes due counts
  and ends the other. A device or master that an earlier entry replaced signs nothing any more.
- When a removed device could know the locked copy, `removed` and `new master` always come together.
- After a request is through, all other devices are removed.

## Who checks

- **Zones don't believe the database about time.** For a pilot a zone already knows, a request's 7
  days start when that zone first sees it, by the zone's own clock. A zone that knew nothing of the
  pilot takes the book as it is.
- **`stopped` needs no database.** The game hands it, signed by the master, to every zone it enters, and
  the database. A zone that has it refuses the request, whatever the book says.
- A zone tells a pilot of open requests on every entry, from its own copy of the book. The game
  asks the database at every start and hourly.
- Joining with the database down: the game brings along the entries the zone lacks, signed by the
  database.
- A zone never accepts a shorter book, a changed old entry, or a name with another id. It keeps its own
  and warns its owner. Zones compare only with their own copy; games and zones don't compare notes
  with each other (owner's decision for online play).

## Passwords

- OPAQUE (RFC 9807), crate `opaque-ke` 4 (MIT or Apache-2.0; an early release was audited by NCC Group for
  WhatsApp, version 4 not as far as we know: say so in `docs/DESIGN.md`). A login at a false
  database gives it nothing to guess with; a registration there does.
- Argon2id: aim at 1 second on a slow PC; measure, never below 64 MB.
- At least 10 characters, not in the shipped list of common ones, not containing the name.
  [Make one for me] gives four random words.
- Wrong tries: 5 per name and address in 15 minutes, 50 per name in a day from addresses that never got
  it right. Known devices and requests aren't touched by it.
- The password window is drawn by the game alone. No text, picture or key from a zone reaches it. Wipe
  password and master from memory after use (`zeroize`).

## Email

- Kept: Argon2id of the address in lower case, with the pilot's own salt. The address itself is
  in memory until the mail is out, and in no log.
- Code: 8 digits, 10 minutes, 5 tries; 3 mails a day per pilot, 5 per asking address, 300 in all (Gmail
  allows 500). The answer is the same whether name and address fit or not, and takes as long.
- `lettre` with TLS always. The mail password lies in a file only its user can read. Test email button.
- With recovery emails off, consent isn't offered.

## Names

- Printable ASCII, 1 to 19 letters (check against the original's packet), no spaces at the ends or two
  in a row, not starting with `^`, compared without case. A game's name for bots can still be the same.
- 3 registrations a day per address, and a proof of work of a few seconds. Unused names: never free
  (L25).

## Code

- `accounts` (new crate): entries, book, rules, checking. No sockets, no clock, no randomness of its own;
  so every row of the tables above is a test.
- `net::accounts`: messages. `directory`: the database job beside the list, SQLite not needed yet
  (append-only file, index in memory). `directoryhost`: two pages.
- `server`: the zone's copy, checking at the door, records under the pilot id, moving a device's records to
  its pilot. `zonehost`: owners and "Chosen pilots" by pilot id (settles L27.1 and L27.2).
- `client`: account window, warnings, several pilots.
- LAN play and playing alone don't touch any of it. LAN keys and records never go online.
- Never logged: keys, passwords, words, codes, addresses, proofs.

## Tests

Every row of "Who could try" and of the entries table, as an attack that must fail or wait. Also: a book
cut short, forked, with a changed entry; `stopped` hidden by the database; a database down at each step;
clocks an hour and a month off; two pilots on one computer; records of the old key moving once and
not to a second pilot.

## Order

1. `accounts`: the book and its rules, with the attacks as tests.
2. The database in Directory Host; making a pilot, logging in, devices.
3. Zones: checking at the door, records, owners by pilot.
4. Requests: 7 days, warnings, stopping; recovery emails.
5. The 12 words. Review by a fresh reader. Test build and guide.

Rebuilding a lost database and spares remain step 5 of internet play.
