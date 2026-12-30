# Internet play: design

Status: **approved by the owner, 2026-12-25**, with his changes worked in. Branch
`internet-multiplayer`.
Part 1 is for the owner, in plain words. Part 2 is for the builder.

Marked **(owner)**: he decided it. Marked **(my call)**: chosen for him, his to change.

## Why

The game must be able to outlive everybody involved (owner). Today's SSC billing
server holds every pilot since 1998, and a few people who can't be reached decide its
fate. Here, anybody can put up a new directory or pilot database, zones point to it,
and pilots are still who they were.

**It has failed if** hosting needs settings files or technical knowledge, if one
person's disappearance costs pilots their names, if a zone can steal somebody's password, or if playing alone or LAN play changes in any way.

**Not in this project:** real Continuum players joining; a world ranking; LAN history
going online (owner: never); a blockchain; logins through other companies (a zone may
ask for one later; the door for it stays in the messages).

---

# Part 1: what you see

## The programs

| Program | What it does | Who runs it |
|---|---|---|
| **Subspace Eternal** | The game. Exports public beacons, lists online zones | everybody |
| **Zone Host** | Serves one public beacon as a zone | zone owners |
| **Directory Host** | Two jobs, each with its own on/off switch: the list of zones, and the pilot database (owner: one program for both). Who runs only the list uses somebody else's database, and never sees emails or anything private | whoever keeps a community going |

Zone Host and Directory Host are real programs with windows, menus and buttons, in the
look of the game without the hangar (owner). Both run on an ordinary computer, and both
can make a **headless version** of themselves for a VPS (owner for Zone Host; my call
for Directory Host).

## From crate to online zone

1. **Export beacon** (Deployment station): pick a zone crate, and the game writes
   `public beacons\Warzone Night.beacon`. In it is all that players download, and the
   bot sets you made that the zone uses. No keys: it is safe to share.
2. **Zone Host**, [Load beacon...]:

```
ZONE HOST
  Beacon:      Warzone Night            [Load beacon...]
  Zone name:   Warzone Night
  Description: Flag war, all welcome
  Directory:   dir.example.com          [Add another...]
  Owner:       Dave                     [Staff...]
  Max players: 60        Port: 7650
  Bots:        redstar - Warzone set    [Change...]

  [Start hosting on this computer]
  [Create headless server version...]     [Connect to my server...]

  Status: ONLINE   12 players   listed in 1 directory
```

3. **Start hosting**: the zone runs, and the list shows it. If nobody outside can reach
   it, the program says so and which port to open on the router.

## The VPS

- **[Create headless server version...]** asks Linux or Windows and makes a folder: the
  server, the beacon, your settings, a start file and a page of plain steps.
- **[Connect to my server...]** (owner): Zone Host on your PC shows the same screens for
  the zone on the VPS: players, bots, staff, chat, log, load a new beacon, shut down.
- Only your owner key opens it. That key stays on your PC and is not in the folder.
- The folder does hold the zone's own key, so it must not be shared. The program says so.
- A zone runs in **one place at a time**, or its records split. Creating the folder
  offers to stop the one at home. The directory warns you if it sees the zone twice.
- Making the folder again later replaces program and beacon, never the records already
  on the VPS. [Bring this zone home] fetches everything back.

## Bots, live (owner)

The owner and his sysops can add, change and remove bot sets while people play, in a
zone at home or on a VPS:

- **in the game**, with Zone Admin and `?bot`, as a LAN host does today;
- **in Zone Host**, under Bots, also when connected to a VPS.

The ability is in the programs, so every beacon has it. What the file holds is the bot
sets themselves and which arena starts with which.

- A live change lasts until the zone restarts (my call), so an evening's experiment
  doesn't stay by accident. **[Keep as starting bots]** makes it permanent for that zone.
- **[Save into beacon file]** puts it into the beacon, for whoever gets that file.
- One of your own sets works too: your game or Zone Host sends it along.
- `?set` stays off, as in LAN beacons: settings are locked in when the crate is built.

**Who else may change bots** (owner). Set for each arena, in Zone Host, also while people
play:

```
redstar     Who may change bots:  [Owner and sysops]
duel                              [Moderators too]
practice                          [Chosen pilots...]   Dave, Ace
botwars                           [Everyone]           at most 20 bots
```

- **Owner and sysops** is the default: usually the bots are fixed by them.
- They can always change bots, whatever is chosen here.
- With **Everyone**, any pilot playing in that arena can, as in some of the original's zones.
- Others choose from the bot sets the owner allows, up to his limit, and only in that arena
  (my call). They can't send sets of their own, nor make a change permanent.
- The arena's chat says who changed what. The owner has **[Back to starting bots]**, and can
  take the right from one pilot (my call).
- The choice travels in the beacon file, except the names of chosen pilots: those belong to
  one zone.

## Joining

- Zones menu, **Online Zones**: [Add directory...] takes an IP address or domain name
  (owner), then lists every zone that points to it: name, description, players, ping.
  Several directories can be listed; the lists are joined.
- **Enter an address...** works with no directory at all.
- Before the first download from a zone: "Warzone Night wants to send you 14 files
  (8 MB). [Download] [Cancel]" (my call). Files are placed as in LAN play: yours are
  never touched.

## Your pilot

An ordinary account with **name, password and, if you like, an email address** (owner: 12
words to write down felt like blockchain; he wanted something friendlier). Behind it is a key
that the player needn't know about.

| | What you do |
|---|---|
| Your usual computer | nothing, you are recognized |
| New computer | type name and password |
| Password forgotten, computer still there | set a new one on that computer |
| Password forgotten, computer lost | get a code by email |
| Computer stolen | log in elsewhere and remove it from your list |

- **No zone ever sees the password,** and it isn't sent to the pilot database either. The
  database keeps your key locked; the password unlocks it on your own computer.
- The game insists on a good password: the database's owner could try to guess weak ones.
- **Email is optional but recommended.** The game says what you lose without it.
- **Recovery by email takes 7 days** (my call; owner told why). Your computers warn you, and so
  does every zone you enter, with [Cancel]. It is on public record. So a dishonest database
  owner can't take a pilot unnoticed, and never one that gave no email address.
- **12 recovery words** remain under "Advanced", for who doesn't want to rely on a database.
- The name is yours in every zone that uses that pilot database. The first to register
  it owns it; upper and lower case count as the same.
- A zone with no database lets the first Dave there keep the name in that zone.

**Recovery emails** are sent by Directory Host itself (owner), from an email account that the
database's owner enters once:

```
RECOVERY EMAILS
  Send from:   [Gmail]  [Outlook]  [Other...]
  Address:     mydirectory@gmail.com
  Password:    ****************        [How do I get this?]

  [Send me a test email]        Status: working
```

It should be an account made for this only. Without one, recovery by email isn't offered.

## What is kept, and who may see it

| | Kept by | Seen by |
|---|---|---|
| Names and public keys | database, and a copy in **every zone** | everybody |
| Results and totals, signed by the zone | that zone, the pilot, the database | everybody (owner) |
| Time played, last zone and when | database | everybody, through `?usage` and `?find` (owner) |
| Messages left for a pilot | database, until read | that pilot only; locked with his key |
| Your key | your computer; locked with your password in the database | nobody else |
| Password, recovery words | nowhere | nobody |
| Email address | database, not in copies | the database's owner |
| IP addresses | the zone and directory you connect to | their owners. **A zone's address is seen by everybody who sees the list**, also when it is your home |

"Signed" means anybody can read it and nobody can change it without it showing. It does
**not** prove that a zone was honest while people played. So every number says which zone
it comes from, and people can choose which zones they trust.

## When something disappears

| What | What happens |
|---|---|
| **Database is down** | Registered pilots log in and play; results wait and are sent later. New names, `?find`, messages and chat between zones wait |
| **Database is gone** | Somebody starts Directory Host with [Start from existing copies]. It gathers names from zones, and signed results from zones and pilots, and checks each. The directory owner enters its address; zones follow. Your game still has your key: you enter password and email once more. Only who loses his computer at the same time loses his pilot |
| **Directory is gone** | Somebody starts another. Zone owners and players enter its address. Those who listed two notice nothing |
| **A zone is gone** | Its results remain with its pilots and the database |
| **A bad database** gives your name away | Your zones compare it with their own copy, refuse the change and warn their owners |

Directory Host can also run as a **spare** that copies another one all the time.
What can be lost: names registered just before a crash, and results nobody still has.

### Spares, and books that grew apart (owner, 2026-12-26; step 5)

- The main database names its spares, in order, in the signed book. So every zone and
  every pilot's game has the list. A spare copies the main one all the time.
- When the first spare and most of the zones it knows have lost the main one for a while,
  the spare goes on with the book and everybody follows. Only a named spare can: zones'
  votes only keep it from doing so too early. A main one that comes back finds the newer
  book and becomes a spare.
- Two books that share a beginning can be merged, also when no spare was left and two
  people each started one. What both have counts once. New pilots of both go in. Of two
  with one name, the one in the book most zones follow keeps it (not the "earlier" one: a
  time can be made up). The other keeps his key, chats, squad and records, and picks a new
  name when he next comes in.

### Results a zone can't make up alone (owner, 2026-12-26; part 4c)

- The game of every pilot who was in a match compares the result with what it saw, by
  itself, and signs it if it agrees. Records say "confirmed by 9 of 10 pilots".
- A zone whose results its players' games often deny is marked.
- Stats stay apart for each zone. A ranking over several zones counts only those a
  directory marks as trusted.
- This is an exception from "comparing notes is for LAN only" (2026-12-24): only results and
  yes or no. LAN records and keys never go online.
- Limit: an owner with pilots of his own in the match can still confirm himself.

## Commands

As in the original wherever it still makes sense (owner). These are recognized by the
game already and wait for this:

- `?usage`: this session, total, first played, as in ASSS. The total covers all zones of
  the database. `?find`: which zone somebody is in, part of a name is enough; if offline,
  where and when he was last on.
- `?squad`, `?squadcreate`, `?squadjoin`, `?squadleave`, `?squadlist`, `?squadowner`,
  `?squadgrant`, `?squadkick`, `?squadpassword`, `?squaddissolve`.
- `?chat` channels, `:name:` and `:#squad:` messages between zones, `?message`,
  `?messages`, `?zone`, `?cheater`, `?getnews`.
- `?password`: changes it, as before. `?login`, `?changepassword`: open the account window with
  password, email and computers (my call).
- `?getfile`, `?putfile`: later, with staff powers. `?adduser` isn't needed.
- New: `?source`, which our licence requires.

## The stats website

Directory Host offers its public data at a web address for programs (a "web API"),
read only: zones now and past, pilots, results, squads. A website shows it with tables,
searches and filters: by pilot, zone, arena, mode, ship, time, and trusted zones. Kills
on bots stand apart. Anybody can build another website on the same data.

## The order of building

Each step ends in a test build. Each gets its own plan, and its own short design where
marked *.

1. **Zone Host.** Export beacon, the program, joining by address, live bots by the
   owner or everyone; 100-200 ms of delay in tests. *Test: your two computers.*
2. **Directory Host and pilots.** The list, accounts, recovery emails. *Test: as 1,
   then somebody outside, or one computer on a phone's hotspot.*
3. **Headless version** and [Connect to my server...]. *Test: headless on your second
   computer, controlled from the first. Later on your VPS, with a step-by-step guide.*
4. **Records and commands***: online records, `?usage`, `?find`, squads, chat, messages.
5. **The survival test.** We delete the database on purpose and rebuild it from copies.
6. **Strangers***: staff powers, kick, ban, mute, passwords, lag limits.
7. **Stats website***.
8. **Easy home hosting for everybody***: getting through routers without opening ports,
   codes to share, relays.

Until step 6 is done, a zone should be shared with friends only.

## Still yours to decide, before the step that needs it

- **Step 6: lag.** What happens to a pilot with a bad connection (leftovers L19).
- **Step 6: staff.** Who may do what: the original's moderator, super moderator, sysop?
- **Step 4: old names.** Do unused names ever become free? Until you say so: never.

---

# Part 2: for the builder

## Approaches

**How the hosting programs are run**

| | Trades | |
|---|---|---|
| Separate programs with the game's look | must share the drawing code | **chosen (owner)** |
| Separate programs managed in a web browser | same on a VPS; looks foreign | offered; he preferred real programs |
| Inside the game | familiar; stops with the game | LAN beacons stay so |
| Programs with settings files | quickest; breaks the no-knowledge rule | |

**Who knows a pilot**

| | Trades | |
|---|---|---|
| A key only, names per zone | no centre; no unique names | the fallback without a database |
| A login server with passwords | resets; a centre nobody can replace | |
| Keys, with a central but copyable name book; password and email on top | database's owner is trusted a little; community must agree where to move | **chosen (owner)** |
| The same with 12 words as the only way back | nobody trusted; feels like blockchain | declined by the owner; an extra |

**Transport:** keep `quinn` as in LAN play for steps 1-7. `iroh` 1.x (QUIC, hole punching,
relays one can run) is the first candidate for step 8; measure it then against UPnP plus
our own. Don't put it in earlier: a VPS or an opened port needs none of it.

## Parts

| Crate | Holds |
|---|---|
| `zones` (new) | What runs a zone without a screen, moved out of `client`: `game::Game`, `lan::{host,zone,recorder,files,wire,orders}`, `zonecrate`, `library`, `arena_builder::{pack,zip,maps}`, bot and mode files |
| `look` (new) | The shared drawing: `ui`, bitmap fonts, art, lists, hover, wheel, text fields |
| `accounts` (new) | Name book, device keys, signed results; checking. No sockets, no clock of its own |
| `net` | + owner's link, directory and database messages, IPv6 |
| `server` | the beacon, as today; the headless program |
| `zonehost` (new), `directory` | the two programs: window, or headless with `--headless` |

- Move code without changing it first, in commits of their own. Playing alone and LAN play
  must give identical results (existing deterministic tests, `an_honest_host`).
- The headless build must not link macroquad or need a display or sound library.
- **One path:** Zone Host always controls its zone through the owner's link, also on the
  same computer, over `127.0.0.1`. Local and VPS screens are then the same code.
- Closing Zone Host with a zone running asks first, as the game does with beacons.
- All programs: session log, wheel in every list, hover highlight. Windows and Linux.

## The beacon file

A zip: `beacon.txt` (format number, zone name, number, and per arena its
starting bot set and who may change bots), the
crate, the files `lan::files` collects for joiners with their game-folder paths, and used
bot sets. It must hold these originals, since Zone Host has no game folder. The limits and
name checks of LAN downloads apply on reading. An older format is still read.

Hosting a beacon makes a **new** zone identity (certificate) on that computer. Two hosts of
one file are two zones. Loading a newer beacon into a zone keeps identity and records.

## Bots without a host

- `lan::orders` carries a whole line-up from the holder of the beacon's secret. Replace
  "holder of the secret" by "has the right `bots`": the secret on a LAN; online, the owner's
  key, or a pilot whom the arena's rule allows. Check the right for every order on the server.
- The rule per arena: `staff`, `mods`, `pilots` (by pilot id, never by name) or `everyone`,
  with the allowed sets, the most bots, and a wait between one pilot's changes. Orders from
  anybody but owner and sysops name an allowed set or a bot from it; a line-up of their own is
  refused. Spectators have no right under `everyone`. This settles leftovers L11 for online
  zones.
- By step: owner and `everyone` in 1, `pilots` in 2, sysops and `mods` in 6 with staff powers.
- Two people changing at once: the server's line-up counts; `orders::merge` as today. Tell
  both who changed what, and log it.
- Three layers: beacon's starting set, the zone's kept set, the live one. Restart falls back
  to kept, then beacon. Several arenas each have their own (part of leftovers L4).
- Limit bots per arena and in all; show the tick time in Zone Host, for small VPSs.

## Keys

- Each pilot has a **master key**, made by the game. The fingerprint of its first public half is
  the pilot's permanent id.
- Each computer makes its own **device key** (`online.key`, never the LAN `player.key`). The
  master key signs "this device belongs to me", or "no longer".
- **Locked copy:** the master key, encrypted with a key made from the password by Argon2id
  (random salt; strong settings, measured on a slow PC). The database keeps it. To hand it only to
  who knows the password, use OPAQUE (RFC 9807; look for a reviewed Rust library), so that a
  stranger can't collect copies to guess at. Few tries per name and address.
- **Master key on the player's computers:** kept, so that he can set a new password and move to a
  rebuilt database. So a thief with an unlocked computer can take the pilot: removing a device
  therefore makes a **new master key**, signed by the old one, and of two rival changes the one
  made with a password check or email recovery wins. Settle the exact rule in step 2's design,
  with the attacks written down first.
- **Email recovery:** at registration the pilot signs "this database may recover me", with the
  database's key. After a right code the database writes "recovery asked" into the name book with
  the new key; it counts 7 days later unless any device of the pilot cancels. Zones and games read
  that from the book, never from the database's word. Without the pilot's signature nobody
  accepts a recovery. The consent names one database; a successor needs a new one.
- Codes: 8 digits, 10 minutes, 5 tries, few per day and address. The answer is the same whether
  the name exists or not. Mail over TLS (`lettre`); the mail password lies on the server's disk
  readable by its user only, and is never logged.
- **12 words** (BIP-39 list) under "Advanced": another way to write down the master key.
- On joining, a device key signs the server's challenge bound to the connection and the
  zone's fingerprint, so one zone can't use the answer in another. Same code as
  `net::player`.
- Never log keys, passwords, words, codes, email addresses, challenges' answers or messages.

## The name book

- An append-only list. Each entry holds the fingerprint of the one before and is signed by
  the database: register (also signed by the pilot), add or remove device, new
  master key, recovery asked, cancelled or done, continued-by. Zones fetch what is new, check it, and keep it all.
- Names: printable ASCII, the original's length limit, compared without case, spaces
  trimmed. Registrations are limited per address, and need a small proof of work.
- **Following a new database:** a zone accepts it if every name it knows still has the same
  pilot id. Fewer recent entries: accepted with a note. A name with another id: refused, old
  copy kept, owner warned.
- **Rebuilding:** gather books from several zones, check signatures, take the longest that
  agree, list conflicts for the operator, start with `continued-by`. Entries only one zone
  has are kept if the pilot's own signature is good.
- No reachable database: use the last copy. A device removed meanwhile is still accepted;
  say so in the docs.

## Directory

- A zone sends every 60 s (as the original): name, description, port, players, versions,
  certificate fingerprint, time; signed by the zone. Gone after 3 minutes.
- Before listing, the directory connects back to the address the message came from. That
  stops invented servers and floods at others, and tells the owner when his port is closed.
- **"Address players use"** (owner, 2026-12-25): a zone may name another address for players, any
  IP or name with a port (a relay, a domain). The directory checks that the same zone answers
  there and lists only that. If it doesn't answer, the zone isn't listed; its real address is
  never shown instead.
- **Zone and directory in one house:** the directory then sees a private address, useless to
  outsiders. It marks such a zone "same place as me", and the game uses the address it
  reached the directory by. Test from inside and outside.
- It tells zones which database it uses, signed. A zone with several directories follows the
  first one's.
- A directory's own fingerprint is remembered at the first visit. If it changes, the player
  is asked, since a rebuilt directory at the same domain is legitimate.
- Replies are never larger than the question until the address is proven (QUIC retry).
- A directory's owner can hide zones on his own list only.

## Records online

- Reuse `server::{book,records,chain}` in a separate folder, starting empty. Nothing from
  `scores\`, `seen\` or `copies\` of LAN play is read or sent.
- To the database go signed results: per pilot, arena and period totals, final match tables,
  sessions (from, to), how many pilots confirmed. Each numbered, so that resending is
  harmless. The pilot's game keeps those about him.
- Whole chains aren't copied to every player online; measure first.
- Database storage: signed entries are the truth, SQLite the index, which can be rebuilt.
- `?usage`'s total adds up signed sessions, overlapping ones once.
- Messages are encrypted for each of the receiver's devices. Squad passwords go encrypted to
  the database, are kept as salted hashes and are **not** in public copies; after a rebuild
  the owner sets a new one. Membership survives.

## Headless folder

`server` or `server.exe`, the beacon, `zone.txt`, the zone's keys, the owner's *public* key,
`data/`, `START HERE.txt`, a start script that also survives a reboot. Linux: one static
x86_64 file that runs on common systems. Zone Host brings both server files along, so CI must
build them for each other's package. Zone, Directory Host and the server show their version;
connecting to a different one says which to update. Programs aren't replaced from afar in the
first version (my call): a new folder is uploaded.

## Network load

Up to 128 a zone, 60 as the default. Everybody is sent every position today. Before step 6
measure 60 players' upload, then send less to those far away, as ASSS does; the choice is in
one function already.

## Tests

- Singleplayer and LAN: unchanged, as above.
- Two clients and a server over the in-memory link at 100 and 200 ms, 5 % loss: as the LAN
  design's limits; how late shots and moving ships look is judged on a recording.
- Beacon file: export, load, join; the joiner's folders equal a LAN join's. Hostile files.
- Bots: orders from owner, sysop, moderator, chosen pilot, player and spectator under each
  rule; a set that isn't allowed; over the limit; the same name with another key; restart after live, kept and saved.
- Name book: attacks: take a name, reuse a challenge in another zone, a recovery without
  consent, one hidden from the pilot, one cancelled, guessing codes and passwords, a book that gives a name away, a shortened book.
- Survival: ten zones, a hundred pilots, database deleted: all names and results held by
  anybody return.
- Directory: same house, outside, closed port, two copies of one zone, forged listing.
- Headless: starts in a container without display or sound; controlled from Zone Host.

## To look up at its step

Step 1: IPv6 with `quinn`. Step 2: OPAQUE and Argon2 libraries, mail limits. Step 3: static Linux builds with `ring`; services on Windows.
Step 6: ASSS `capman`, `auth_ban.c`, `lagaction.c`. Step 8: `iroh`, UPnP/PCP, traffic prices.

## Left to the builder

Message layout, module names, file names not shown above, and window layout, as long as the
rules hold.
