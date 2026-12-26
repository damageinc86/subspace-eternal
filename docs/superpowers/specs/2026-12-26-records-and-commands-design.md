# Internet play, step 4: records and commands

**Status: waits for the owner's yes.** Nothing of it is built. The frame is the approved
`2026-12-25-internet-play-design.md` ("What is kept", "Commands", "Records online"); this fills it in.

# Part 1: what you see

## In the game

All of this is for pilots of your directory. A guest (`^Name`) sees a line that says he needs a pilot.

| You type | You get |
|---|---|
| `?find dave` | "Dave is in Warzone Night." Part of a name is enough. Offline: "Dave is not online, last seen 3 days ago in Warzone Night." |
| `?usage` | this session, the total in all zones, first played. With a player ticked: his |
| `:dave:hello` | a private message, whichever zone he is in |
| `?message dave:hello` | left for him if he is away |
| `?messages` | reads what was left for you. When you come in: "You have 2 messages. Type ?messages to read them." |
| `?chat=mates,aces` | your chat channels, the same in every zone. `;hello` talks in the first, `;2;hello` in the second. Whoever types a channel's name is in it |
| `?squadcreate`, `?squadjoin`, `?squadleave`, `?squad`, `?squadlist`, `?squadkick`, `?squadpassword`, `?squadgrant`, `?squadowner`, `?squaddissolve` | squads, joined with a name and password; one squad at a time |
| `:#aces:hello` | to everybody of that squad who is online |
| `?zone` | goes to another zone of the list |
| `?cheater hello` | to this zone's owners who are in the zone. Real staff comes with step 6 |
| `?getnews` | the zone's news, a text its owner writes in Zone Host |

The words of the answers are the original's (ASSS, SSCB, isometry) wherever we have them.

## The Chats window (owner, 2026-12-26)

He wants private messages as a list of chats that open like mIRC's private windows, learning from (and
where the licence allows, reusing) Halloy and HexChat. Sketch: `img/2026-12-26-chats-window.png`.

- A button **"Chats"** right of "Game mode details", made like it, with the number of new messages.
- It opens a window at the right edge, from under the numbers to above the radar, about as wide as a
  quarter of the screen. Its background is ever so slightly transparent. Weapon symbols at the edge stay visible.
- **The list:** each player with whether he is online and where, new messages, and when the last one came.
  A click opens that chat in the same window; [< Chats] goes back.
- **A chat:** times and names as in IRC, a line to type in, [Delete chat] (on this computer only), [Ignore].
- Typed letters go there only while its line is selected. The ship flies on. Esc, or a click
  elsewhere, gives the keys back to the ordinary chat.
- Nothing is replaced: each message stays until deleted. Who is offline gets it when he comes back.
- **The ordinary chat stays as it is**; private messages appear there too and can be answered there.
- Waits for his word: channels and the squad in the same list.

## Records

- Each zone keeps its records as now. In addition it sends signed **results** to the directory's
  pilot database: per pilot and arena the sums (kills, deaths, flags, points, matches, time), and
  each match's final table. Not every shot or position.
- `?stats` gets a choice: this zone, or **all zones**, each number with the zone it comes from.
- Your own game keeps the signed results about you. That is what the survival test (step 5) uses.
- LAN records stay at home, as always. Kills on bots stay apart, as always.

## Who can read what

| | Who |
|---|---|
| Where you are, when you were last on, time played, squad, results | everybody (you said so) |
| Private and left messages | only sender and receiver. Not the zone, not the directory's owner |
| Channels and squad messages | who is in them, and the directory's owner could, as in the original |
| Squad passwords | nobody; kept only as a scrambled value |

## When the directory is down

You play on. `?find`, channels and messages say that the directory can't be reached. Zones keep
their results and send them later; nothing is counted twice.

## Three parts, each with a test build

1. **4a, talking:** the Chats window, `?find`, `?usage`, private and left messages, channels, `?zone`, `?cheater`,
   `?getnews`.
2. **4b, squads.**
3. **4c, records of all zones.**

---

# Part 2: for the builder

## Approaches

| | For | Against |
|---|---|---|
| **A. Zones pass everything on**, as the original's billing protocol does | one line per zone | every zone could read messages, and speak in its players' names |
| **B. Each game has its own line to the database**, beside the one to its zone (chosen) | no zone sees or forges a message; it holds while changing zones | one more connection per player at the directory |
| **C. Games talk to each other directly** | no middle | shows players' addresses to each other; fails behind many routers |

Zones still report sessions and results themselves, with their own signature.

## Rules

- **The line:** QUIC to the database, opened once the pilot is known, kept with a sign of life; again
  after a loss with growing waits. The player proves himself with his device key bound to the
  connection, as at a zone's door. One line per computer; several computers of one pilot are allowed.
- **Where he is:** the game tells its zone's identity; it counts only once that zone reports the pilot
  as present too. Neither alone can place somebody in a zone. Zones report comings and goings in
  batches of a few seconds, the full list after each reconnection.
- **Sessions:** the zone signs (pilot, from, to, number). `?usage`'s total adds them up, overlapping ones
  once. A running session counts from the zone's report.
- **`?find`:** exact match first, then the match nearest the start of the name (ASSS `playercmd.c`).
  Offline text as isometry's `ProcessFind`. The arena is told only inside the same zone; a private
  arena (`#`) as "a private arena".
- **Private messages:** encrypted from game to game and signed by the sender's device. Each pilot has an
  encryption key, made from his master key and announced in the name book, signed. Left messages the same,
  dropped from the database once read. Limits: 250 letters, 100 waiting per pilot.
- **Chats on the player's computer:** one file per chat in his data folder, kept until deleted, never in the
  session log. What he has read is told to his own other computers only (idea: IRCv3 read-marker).
  After a break the game asks who wrote meanwhile (idea: IRCv3 chathistory TARGETS). Not the IRC
  protocol: its servers can read everything.
- **Halloy (GPL-3.0) and HexChat (GPL-2.0, check each file for "or later"):** look for how they order and
  mark chats, scroll, wrap and handle the typed line. Anything copied goes into `THIRD_PARTY_NOTICES.md`.
- **Channels:** nothing is stored; the database only knows who is in which now. Up to 20, names up to 23
  letters, case ignored (SSCB). The list is kept in the game's own settings and sent at each connection.
- **`?ignore`** works on all of it, by pilot, not by name.
- **Squads** are entries in the name book (create, join, leave, kick, give, dissolve), each signed by
  the pilot who does it, so every zone has them and they survive the database. Names up to 23
  letters, unlike any other squad's, case ignored. Passwords: salted hash at the database only.
  An owner who leaves must give the squad away or dissolve it first (my call).
- **Results:** numbered per zone, signed with the zone's key, sent until acknowledged. SQLite as an index
  over the signed entries. The pilot's game gets those about him over his own line. One zone's results
  never touch another's sums. An entry says how many pilots confirmed the match.
- **Against nuisance before step 6:** limits per pilot and per address on messages, channels, squads and
  searches. Never log messages, channel names, passwords or encryption keys.
- Protocol number goes up at each part. Older databases: the game says which side to update.

## Tests

- Two zones, one database, four games over the in-memory network with loss and delay: every command.
- Hostile: a zone that claims absent pilots, repeats or alters results, forges messages; a pilot on two
  computers; a database that drops, repeats or swaps messages (the receiver must notice swaps and
  forgeries); squads grabbed, passwords guessed.
- Database off for an hour, then on: results complete, none twice.
- A thousand lines to one directory: memory, processor time and traffic measured, before 4a is delivered.
- LAN and single play unchanged.

## Look up before building

Continuum's own texts and limits for `?chat`, `;`, `?squad…` and `?message`
(`Continuum40-analysis`), and the squad rules in SSCB `squads.c` and isometry.

## The owner's to decide

1. (Settled by the Chats window: every message is kept.)
2. Do names and squads nobody uses ever become free? Until he says so: never.
3. Channels and squad in the Chats window too?
