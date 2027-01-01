# One pilot database: tickets, chats and records

*Owner: damageinc86. **Approved by him on 2026-12-31.** Nothing is built, no branch
exists, `main` is untouched. Sections 8 and 9 (chats, records) were added the same evening.*

Marks: **[owner]** he decided it. **[call]** Claude's choice, open to change. **[now]** the game
does it already.

Part 1 is for the owner, in plain words. Part 2 is for the builder.

---

# Part 1

## 1. Why

Being as decentralized as possible became very complicated and frustrated players, who lost their
codes. Some trust in one place is accepted. But whoever runs that place, the owner included, should
have as little power over pilots as can be managed. [owner]

**Goals**
- A player needs a name, a password and, if he wants to be safe, an email address. No codes to keep, and no waiting times. [owner]
- One pilot for all zones and all directories.
- Kicks and bans belong to each zone alone. [owner]
- A banned player who comes back under another name is noticed, without anybody seeing IP addresses. [owner]
- Private messages, squad chat and channels work as players know them, and can't be read on the way. [owner]

**Not in this project:** the stats website and "log in with your pilot" for websites; a second
database that takes over by itself; renaming pilots; names of unused pilots becoming free again
(talked about and put off by the owner, 2026-12-31: too much for now); LAN and single play (they don't change).

**It would be a failure if** a player lost his pilot while he still has his email; a pilot could be
taken over without anybody being told; the database's window let its owner look at, change or ban pilots; or a
zone saw a password.

## 2. Three programs, three jobs

| Program | Keeps | Never has |
|---|---|---|
| **Directory server** (many, anybody can run one) | the list of zones | anything about pilots |
| **Pilot database** (one) | pilots, squads, who is online, chats (locked), a second copy of all zones' records | passwords, readable private messages |
| **Zone Host** | its kicks and bans, its scores, the pilots who were there | passwords, other zones' bans |

This goes back on two earlier decisions: one program for both jobs (2026-12-25), and the network of
directories with a leader and a line (2026-12-28). [owner]

Who talks to whom:

```
   Directory servers  <-- "here I am" ---  Zone
          |                                 ^  |
     list of zones                   ticket |  | who is here, results, bans
          v                                 |  v
        Game  --- password proof, chat ---> Pilot database
              <-- ticket ------------------
```

Directories and the database don't exchange anything about pilots. A directory only passes on the
database's address, signed by the database, so games still find it after a move. [call]

## 3. Logging in

1. You type name and password in the game's own window. The game **proves** to the database that it
   knows the password; the password itself is never sent. [now]
2. Your computer is remembered. From then on you type nothing. [now]
3. You click a zone. The game asks the database for a **ticket**: for this pilot, this computer, this
   one zone, good for 5 minutes.
4. The zone checks the ticket by itself and lets you in. It can't use the ticket anywhere else, and
   neither can somebody who copies it: it only works together with a key that never leaves your
   computer.

The ticket is only for the door. Once inside you stay, however long you play.

**When the database is down:** whoever was in that zone within the last 30 days, on the same
computer, still gets in. Others can come in as guests (`^Name`), if the zone allows guests. New
pilots, squad changes and chat between zones wait. [call]

## 4. Getting a pilot back

No pilot codes and no 12 words any more. [owner: no codes]

**No waiting times anywhere.** What you do counts at once. [owner, 2026-12-31]

| What happened | What you do |
|---|---|
| New computer, password known | name and password |
| Password forgotten, computer still there | you can go on playing on it; for a new password, a code by email |
| Password and computer gone | a code by email, then a new password |
| Computer stolen | remove it from your list, with your password; if it is longer on the list than yours, with a code by email too |
| Somebody knows your password | a code by email, then a new password |
| Password forgotten, **no email address linked** | nothing helps. On a computer that is still logged in you can play on, but with the last one **the pilot is lost** [owner] |

- The code is sent at once and is normally there within a minute. It is good for 10 minutes. **[Send again]** after one minute.
- **The email address is optional.** [owner] Who leaves it out reads, in red, before the pilot is made: [owner, his words]

  > If you do choose not to link an email address to this pilot account, and forget/lose your password, you will not be able
  > to receive a password reset code.

  A linked address is confirmed with a code, so that a typing mistake shows at once. It can be linked later, with the password; until then "Your pilot" shows
  the red line. [call]
- After a new password by email the game asks: **"Sign out your other computers? [Yes] [No]"**. Yes if one was stolen. No lets an old
  computer of yours open your old chats (section 8). [call]
- **The hidden key of your computer stays**, as in the builds so far. [now] It keeps you logged in, and tickets only work
  with it. By itself it can't set a new password. [owner: a code is needed for that, too]
- **Another email address** needs your password and a code sent to the old one. If the old mailbox is gone: your password, on the computer that is
  longest on your list. To remove a computer that is longer on the list than yours, a code is needed. So somebody who only learned your password
  can't shut you out. [call]
- The game and the zones show for a while that the password was changed by email. It is only a notice.
- So **whoever has your email has your pilot**, as with most accounts anywhere.

**Your chats after a recovery:** section 8 says which come back.

## 5. What the database's owner can and can't do

**Never reaches him in readable form:** passwords, private messages and squad chat. They are locked on the
player's computer before they leave it. (Two ways around that remain: guessing a weak password, and taking
over a pilot (next paragraph). After a takeover he could read what is written to that
pilot from then on, not what was written before.)

**With a changed program he could take over a pilot**, as he could make the email code himself. It would work at once, since there is no
waiting time. It can't stay hidden: the pilot's own game and the zones say that the password was changed by email. This is the trust
that is needed here. [owner: some trust is needed] Any other change of a pilot is signed by the pilot himself [now], and zones that know him refuse a
wrong one and warn their owner.

**Can't with the program as it is:** look a pilot up, edit, ban, rename or delete him, see an address
or see who wrote to whom. The window shows only: running or not, number of pilots and zones, the
email account that sends codes, and the state of the safety copy.

**Can, and nothing prevents it:** switch it off, delete it, or refuse people. And with a *changed*
program: collect addresses, see who writes to whom and when (for all chats still kept, as they lie there
locked), and try out passwords one by one on his own
machine. A long password is the protection against that last one.

**A zone that never saw a pilot** has to believe the database about him.

**The one thing anybody in between can read:** what you say openly in an arena passes through that
zone's program, as in the original. And whoever knows a channel's name can join it, so a short,
obvious name is no secret.

## 6. Bans and other names of a banned player

**The ban itself stays in the zone**, as now: by pilot, by computer and by IP address, with time and reason.

*IP address* means the number of an internet connection, **not where somebody lives**. Every zone sees it anyway, as the game
connects to it. It is in a ban so that the banned player can't come straight back as a guest or with a new pilot, as in the original's servers. It
isn't shown in Zone Host, and goes with the ban when that ends.

**New: the database helps to notice him.** When somebody enters, it compares him with the pilots this
zone has banned and tells the zone one of two things:

| It matches | The zone is told | What happens (the owner can change it) |
|---|---|---|
| the same computer | "very likely the same person as ban 12" | he is kept out |
| only the same IP address | "perhaps the same person as ban 12" | he gets in; staff in the zone are told |

- The zone never hears an address, or anything about other zones' bans. The database's window shows
  none of this.
- Wrong guesses happen: brothers, dormitories, internet cafes. Staff can click **[Always let this pilot
  in]**.
- It only answers about somebody who is really at the zone's door, and only for bans of pilots who
  really were in that zone. So it can't be used to spy out who is who.
- Addresses and computers are kept scrambled, for 90 days after they were last used, then erased.
- The game tells every player about this, in two sentences, when he makes a pilot.
- Somebody with a new computer, or a few tricks, *and* another address gets through. Nothing stops that.

As you said, this part can be refined later. It is the last step, so nothing else waits for it.

## 7. If the database is lost

- It writes a **locked safety copy** every hour and sends it to another computer, such as your
  friend's. He can't open it.
- The key to it is a small file. **You keep one, and so does a second person who isn't the one with the
  copy.** So the game outlives you: those two together can start it again, and neither can look inside
  alone.
- Pilots made in the last hour come back by themselves: each player's game still has his own pilot. [now]
- Starting it again is done by hand. Until then, section 3 says who can still play.

## 8. Chats that stay

**What you have now:** private chats are kept on your own computer until you delete them, and a message to
somebody who is offline waits for him. Channels (`?chat=`) and squad chat are **not** kept: what is
written while you are away is lost, and the rest goes when you close the game. [now]

**New:** private chats, channels and squad chat are all kept, locked, in the pilot database **until nobody has written in them for 30 days**. [owner]

- You see them in the **Chats** window in any zone on that pilot database, and on any computer you log
  in on. You write from there to anybody, whichever zone he is in, as with `:name:`, `:#squad:` and `;`.
- **A chat in use never expires.** Each new line, whoever writes it, starts the 30 days again. Only when a chat has been quiet for
  30 days does it go, all of it. [owner, 2026-12-31]
- So that one chat can't fill the disk, the database keeps the newest 20,000 lines of each. At 200 lines a day
  that is more than three months. Auto-backup keeps the older ones too. [call]

```
  CHATS
  Destron        in Warzone Night                    2 new
  #aces          4 online
  ;mates         2 online
  Killer         offline       expires in 3 days  [Backup]

  Inside a chat:   [x] auto-backup    [Backup]    [Delete]
```

- The note appears 7 days before the end. **[Backup]** saves the chat once, as a `.log` file: plain text you can open
  in Notepad. It can be clicked any time, not only at the end. The game says that whoever uses your computer can read that file.
- **Without [Backup] a chat is lost for good**, on your own computers too: their copies go when the chat expires. [owner,
  2026-12-31] This changes today's private chats, which stay until deleted. A computer that was off erases what is overdue when the game starts.
  Backups and chat logs are your own files: the game never erases those.
- **"auto-backup"** is a box to tick in each chat, off at first. [owner] Ticked, it first writes everything still kept, then each
  new line as it comes, to that chat's `.log` file. Lines from while you were offline are added when you are back.
  Un-ticked, it stops, and what is in the file stays. [owner] Ticked again, it goes on in the same file and adds what it missed, as far as
  that is still kept. It counts for the computer on which you ticked it. [call]
- **[Delete]** asks: *"Are you sure you want to delete this chat? (any previous backups remain) [Yes] [No]"* [owner] Yes: the chat leaves
  your list on all your computers and its auto-backup ends. Deleting isn't leaving: you stay in the squad or channel, and the next line there
  opens an empty chat again. [call]
- *The original:* the billing server passed private messages to other zones, squad chat and channels on to whoever was online, and kept
  only `?message` (Sius: table `messages`). It could read all of it. So keeping everything, locked, is new.
- **You leave a chat, or delete it:** it is gone from your list. The others keep it until it expires. [owner]

**Who sees what was written earlier** [call]

| Chat | You see |
|---|---|
| Private | everything between you two |
| Squad | from the moment you joined it; nothing new after you left |
| Channel | from the moment you put it in your `?chat=` list, also what is written while you are offline |

Otherwise somebody who guesses a channel's name next month could read all that is kept of it.

**Who can read it in the database:** nobody. Each line is locked on the writer's computer for the pilots in that
chat. The database sees who is in a chat and when something was written, not what.

**On a new computer**
- with your password: all chats still kept are there;
- after recovery by email, password forgotten: they stay locked, unless an old computer of yours comes online
  and opens them for the new one. This is on purpose: whoever steals a pilot by email doesn't get his old chats.

### A log of the ordinary chat

`?log` and `?logbuffer` are in the game already, with the original's words and its file name `session.log`. [now] New is a setting,
so nobody has to type it each time: [call]

- **Options: "Save the chat of every session"**, off at first. One text file for each day in the folder `chat logs`.
- A second tick, "private, squad and channel lines too", off at first, since these files are readable by anybody at the computer.

## 9. Scores and statistics

**Short answer: both, and the player has a copy too.** The zone is in charge of its numbers. Most of this exists.

| Copy | What | For how long |
|---|---|---|
| **Zone** | everything in full detail. It alone counts [now] | until its owner clears it |
| **Pilot database** | for each pilot and arena all sums, this season and of all time; every match's final table, and who confirmed it [now, but only the newest 1000 matches of a zone] | for good [call: no limit of 1000 any more] |
| **Player** | his own full sheet, whenever he wants | his own file |

- **A zone goes down for good:** its players' numbers and matches can still be looked up in every zone and in the
  hangar, marked "zone closed".
- **A zone owner loses his computer:** with a copy of the zone's key file he gets sums and matches back from the database. [call]
  Without the key nobody can: otherwise anybody could claim to be that zone. What only the zone had (each
  single kill, for example) comes from his own backup.
- **[Back up my statistics...]** in Records: one file with everything about you in this zone, or in all zones: sums by
  ship and weapon (the database has these, too), every match, your place in it. Two forms at once: a page you can read and print, and
  the same signed by the zones, so that nobody can doubt or improve it.
- The signed file is a proof and a keepsake. **No zone takes scores from it**, or people would bring in numbers from
  zones of their own. [call]
- Numbers of different zones are never added up into one: an owner can write what he likes about his own zone. [now]
  Each match shows how many players' games confirmed it. [now]
- Clearing scores starts a new season. The all-time numbers stay. [now]
- LAN records stay at home. [owner, earlier]

**The zone's files stay scrambled**, as since 2026-12-26: nobody reads or changes them with an editor. [now] That doesn't stand in the way of a website,
because the zone program itself reads them and sends the numbers on. [owner: scrambled if a website can still get them] Scrambled isn't secret: who builds his
own program could open them. They are sealed too, so changes show. [now] Zone Host gets **[Save as a table...]** for an owner who wants to look at them in a spreadsheet. [call]

**Later, as a project of its own: statistics on a website.** [owner] A zone's owner enters a web address and a key in Zone Host. The zone sends kills, flags, results and
sums there as they happen, and what was missed when the site was away. The page reads its own copy, never the zone. No IP addresses, chats or bans are
ever sent.

**No MySQL needed.** In ASSS the scores themselves are in a small built-in database; MySQL is an extra. Gigamon's server does the
same: a built-in one (SQLite) for players and arenas, and PostgreSQL only for match statistics and leagues. We take the
built-in kind too, so nobody has to install or look after a database. The stats website can read from it later.

## 10. Order of work

Each step is a build you can test, like before.

1. The pilot database as its own program, with tickets at the zone's door.
2. Recovery without codes.
3. The safety copy, and starting again from it.
4. The directory server as its own small program; the old network of directories is taken out.
5. Chats that stay, [Backup], auto-backup, and the daily chat log.
6. Records: no limit in the database, getting them back to a zone, [Back up my statistics...].
7. Noticing banned players under other names.

**Everything starts empty.** Pilots from the test network don't come along: their passwords are tied to
codes and to that network. (Claude said earlier that they could largely carry over. Starting empty is
cleaner, and you wanted that for the real network anyway.) [call]

---

# Part 2: for the builder

## Approaches considered

| | For | Against |
|---|---|---|
| **A. Own login (OPAQUE) + OAuth-style signed tickets** (**chosen by the owner, 2026-12-31**) | password never reaches the server; no browser, domain or web pages; least new work | not full OAuth: no other site can use it |
| B. OAuth server library inside the database (`oxide-auth`, `oauth-as`) | standard; websites could use it | browser login, HTTPS pages; an ordinary page sends the password; the libraries are old or pre-1.0 |
| C. A finished server beside it (Rauthy) | audited, least own code | second program; admin pages with power over users |

B can come later on top, for the website alone.

## What exists and stays

- `accounts::login` (OPAQUE, `opaque-ke` 4), `lock`, `mail`, `talk` (locked letters), `squads`, `results`, `board`.
- `accounts::story`: each pilot's chain of signed steps. It is what makes a secret takeover visible. Keep it.
- `server::bans`, `net::player::prove` (device key bound to the connection), `net::quic::one_home`.
- The game's own line to the database beside its line to the zone: zones never carry chat.

## What goes

- `accounts`: `network`, `swap`, `far`, `desk::{cluster, links, many, watch}`; group marks, several marks,
  `Name~2`, `Count`/branch rules needed only for rival directories. `directory::{copies, lost}`.
- Pilot codes and recovery words: `lock::{make_code, read_code, make_words, key_of_words}`, `Secret::coded`, their
  windows and texts.
- The zone's copy of *all* pilots (`server::pilots::Roll` swapping like a directory).

Read each before removing it: some helpers are shared. `directoryhost` is split into two programs.

## Ticket

JWT (RFC 7519), signature **EdDSA only**; the header's `alg` is never used to choose. Crate `jsonwebtoken` 12, as named
to the owner. Its built-in back ends bring a second crypto library, while `ring` is here already: first
see whether it takes `ring` for signing. If not, `pasetors` or its `rust_crypto` back end; tell the owner which.

| Claim | Meaning |
|---|---|
| `iss` | fingerprint of the database's key |
| `sub` | pilot id |
| `aud` | fingerprint of the zone's certificate |
| `cnf` | the device key (after RFC 7800) |
| `iat`, `exp` | 5 minutes |
| `jti` | random; the zone remembers it until `exp`, so a ticket works once |
| `name`, `squad`, `head` | as shown; fingerprint of the last step of his story |

Door: signature with the pinned database key, `aud`, `exp`, `jti`, then the existing `prove` with the `cnf` key for
this connection. Time is the database's, learnt over the zone's line, not the PC's clock. The signing key is
separate from the OPAQUE setup. Never log a ticket.

The story still comes along at the door (`Pass`), and must end in `head`.

## What a zone remembers

Only pilots who entered: id, name, master key, devices, last step, when last here. New steps must go on from the
known one. Otherwise: refuse, warn the owner, log it (without keys).

- **Recovery by email** counts at once: a step signed by the database and the new device. The zone takes it, notes it in its log and tells
  staff and the pilot for 7 days. That is a notice only; nothing waits for it.
- **Removed computers** are pushed to the zones; whoever is inside on one is disconnected.
- **Database away:** entry by device key alone if this pilot entered here with that device in the last 30 days. Recheck
  when the line is back.

## Passwords

- The master key's lock today is made from the stretched password alone (`lock::Stretched::lock_up`), so a stolen file can be
  guessed at offline. Mix in OPAQUE's **export key**: then guessing also needs the server's OPAQUE setup.
- That setup lies in a file of its own. The database's owner has both, which Part 1 says plainly.
- Keep: 128 MB Argon2id, 10 characters, `lock::weak`, the limits on tries in `desk`.
- The export key changes with the password, so lock the master key anew at each change, in the same step.

## Email

As now: only a scrambled mark is kept; the player types the address and the code goes there if it fits. New: if given for a new
pilot, it is confirmed by code; the pilot is made either way. None linked: linking one takes the master signature and a code to the new address. Same answer and same time whether name and address fit or not.

- Gone: `Deed::Ask`, `Count`, `stop`, `WAIT` and everything else about the 7 days. A recovery is one step, signed by the database *and* the new
  device. A device alone can't start one.
- Change of address: master signature + code to the old one; or master signature by the first device on the list. Removing a device that is
  older than the signing one: + a code. The code is checked by the database, which signs along.
- Limits as now (`desk`: codes last 10 minutes, 5 tries). Mails: 3 a day to one pilot is too few now, take 10; 300 a day in all stays below Gmail's 500:
  the window warns at 80 %, and says how to enter another mail provider.

## Squads

As built: they follow the original's billers (Sius, SSCB). `?squaddissolve`: the owner only, at once, no waiting, all are out, the name is free, "Squad
dissolved." Nobody is locked out of it after a recovery. [owner]

## Matching banned players

- Kept per pilot: HMAC-SHA256 of `one_home(address)` and of a computer mark, with a secret of the database, and the day last
  seen. 90 days. The database sees the address itself, since the game connects to it directly.
- Computer mark: made by the game from the system's machine id and a random file, hashed before sending. Changeable by
  whoever changes the game; no security chip.
- Zones send their bans (number, pilot id, until) over the line. The database keeps a ban only if it saw that pilot in that
  zone. Compared when a ticket is issued; the answer goes to the zone over its line, never into the ticket,
  which the player can read. Direct matches only, no chains.
- The zone waits up to 2 s for the answer, then lets him in and acts when it comes.
- Exemptions are kept in the zone (`bans.bin`, new version). Guests: the rule in `bans.rs` stays.
- The gap this closes: `Ban::is_for` lets in a pilot from a banned home if the zone knew him before the ban.

## Chats in the database

- Today: `talk::Letter` is locked per *device* and dropped from `board` once delivered; `chats::store` keeps private chats in one file
  each; channels hold 500 lines in memory (`CHANNEL_LINES`); a channel line is locked with the channel's name (`far::tag`).
- New: each chat has a **chat key**, with a number. Lines are locked with it and signed by the writer's device. The chat key is
  locked for each member's **pilot** box key, which is derived from his master key, so every computer he opens with the password has it.
- A new chat key when somebody leaves, is kicked or has his master key recovered, and at least every 7 days. Joining gives no
  older keys. This stays apart from the channel's name: knowing the name lets you join, visibly, but opens nothing kept.
- Who hands a newcomer the key: any member's game that is online. Nobody online: he starts a new one; the others get it later.
- Recovery by email makes a new master key, so the old box key is gone. An old device that still has it and is still on the list
  may lock the old chat keys for the new one, after asking its user.
- The database keeps: chat id, members with from/to, line number, time of arrival (its own clock), sealed line. A chat is erased 30 days
  after its *last* line arrived; looked at hourly. Lines beyond the newest 20,000 go one by one. The safety copies hold erased ones
  up to 14 days longer, locked: say so in the game's text.
- Deleted by one pilot: his mark "nothing before line n", told to his other computers. The lines stay for the others. Once all
  members deleted it, it is erased.
- `.log` files: `chat backups/<pilot>/<chat>.log` in the player's folder, UTF-8, one line each with date, time and name; file names cleaned,
  names that clash numbered. Remember the last line number written, so nothing comes twice. A full disk or a file that is open
  elsewhere: say so in the chat and try again, never drop lines silently. The chat's expiry waits for nobody's backup.
- Limits [call]: 250 letters a line as now; 20 channels; 20,000 kept lines a chat, 20,000 written by a pilot a day at most; oldest go first.
  Size: about half a kilobyte a line, so a full chat is about 10 MB, and a hundred full ones 1 GB.
- Before writing our own: look at MLS (RFC 9420, `openmls`) for the group keys. Use it if it fits members who are offline for weeks.
- `?ignore`, `;n;`, `::` and `:::` work as now. Reading marks go to the pilot's other computers as now (`Up::Read`).
- The game's own copies (`chats::store`) go when the chat does: 30 days after its last line, by the database's clock. Offline the game
  can't know whether others wrote meanwhile, so it hides an overdue chat and erases it once the database confirms. Rewrite or remove
  the file, don't only hide lines. A line that never reached the database stays until it is sent or deleted.
- LAN chats aren't kept.

## Chat log

`Effect::Log` exists. The setting opens `chat logs/YYYY-MM-DD.txt` in the player's folder, appending. Lines as `log_line`, with the time.
Never mix it with the session log for troubleshooting, which holds no chat.

## Records

- Keep `accounts::results` as it is in meaning: `Sheet`, `Game`, `Vote`, signed by the zone, never believed beyond that zone.
- Lift `MOST_GAMES` (1000 a zone) and `MOST_BYTES` (64 MB, all in memory): SQLite (`rusqlite`, bundled) in the pilot database for
  records and chats. Pilots' stories stay as they are. Instead a limit on speed: a zone that sends more than 2,000 matches a day, or more
  than its pilots confirm, waits; unconfirmed ones go first when the disk gets full.
- Zone backups: Zone Host gets [Back up this zone...] (records, scoreboard, bans, key), locked with a password its owner chooses.
- Back to a zone: the same certificate key asks for its sheets and games; taken only into an *empty* book, shown to its owner first.
- Player's file: HTML for reading, plus `Told` with the zones' signatures. A viewer in the hangar checks it. Numbers by ship and weapon are in
  `Sheet` already; details of a single match that only a zone has are asked from the zone he is in, signed by it for this purpose.
- Every new mode's numbers are in it without extra work: they come from `records::Number` by name.

## Safety copy

- Hourly snapshot, encrypted to a public key; the private half is the key file, made at first start and then **not** kept
  by the database. The window asks for it to be saved twice before pilots can be made.
- It includes the signing key and the OPAQUE setup, without which nothing could be started again.
- The keeper runs the same program in "keep copies only". Last 24 hourly and 14 daily copies. Status in the window: green, or
  red when the last one is older than 3 hours.
- Starting again: program + copy + key file. Same signing key, so games and zones recognise it; the new address is signed and
  handed to the directories. Games offer their own pilot's newer steps.
- Two running at once (the old one comes back): each start raises a signed number; the lower one stops by itself
  once it, a zone or a game meets the higher.

## How a game finds the database

Key fingerprint built into the game; address from a built-in name, then from directories (signed card, newest number). Test
builds may point elsewhere. The real one starts new and empty.

## Tests

- Ticket: wrong zone, expired, used twice, copied to another computer, `alg` changed, signed by another key.
- A dishonest database: new master key from nowhere, a recovery the pilot and zones aren't told of, older story.
- A thief with: the password only; the mailbox only; a computer only; password and mailbox. Each row of section 4.
- Database off for an hour and for 31 days; clocks a month off; zone off during a recovery; mail late, never, or to a wrong address.
- Copy: keeper tries to open it; start again on another machine; old and new running together.
- Matching: same home, same computer, IPv6, exemption, a ban of a pilot who was never there, log files hold no address.
- No password, code, ticket, address or key in any log.
- Chats: read on a second computer; joined later; left; kicked; guessed channel name; recovered by email; quiet for 29 and 31 days; a line on day 29; 20,001 lines; auto-backup off, on, offline, disk full; deleted by one and by all; a line
  dropped, repeated or swapped by the database; 300 members; both offline for two weeks.
- Records: 100,000 matches; a zone that invents matches; a zone back from nothing with its key, and with another key; a player's
  file with one number changed.
- LAN and single play unchanged.

## Left to the builder

Names and layout of the windows in the existing look; file formats; limits per address; protocol number (`SPEAKS`) goes up
with each step. Windows builds plus Linux servers for directory and database; no Mac. Test guide for each step.

## The owner's to decide, before the real start

1. Who keeps the safety copy, and who is the second person with the key.
2. Whether a pilot can be given up for good, and his name become free (Q42).
