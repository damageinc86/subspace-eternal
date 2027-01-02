# Backing up the PFRS: the plan

Written 2027-01-01. Status: **put off by the owner, nothing of it is built.** It gets a branch of its own later.

**To pick it up again:** merge `oath-networking` into `main`, make a new branch from `main` (for example `pfrs-backup`), and tell Claude:
"Read docs/PFRS-BACKUP-PLAN.md and let's start with it."

---

# Part 1: what you get

## Why

The PFRS knows every pilot: names, password proofs, squads, linked email addresses. It is on one computer. Players' games used to hold enough
to bring their pilots back; since no key is kept on players' computers any more, they can't. **If that computer's disk dies today, all
pilots are gone.**

## How it works, once it is set up

1. The PFRS locks a copy of everything it has and sends it to a second computer, by itself.
2. Every change follows within about a minute.
3. The second computer runs the same PFRS program, set to **"Keep copies only"**. It can't open what it keeps.
4. Your PFRS shows one line:
   - green: "Backup: up to date, 20 seconds ago"
   - red: "Backup: the last copy is 3 hours old", and why.
5. It keeps the last 24 hourly copies and one of each of the last 14 days, so you can also go back to a time before a mistake.

## The key

- The copy opens only with a small **key file**. The PFRS makes it once and doesn't keep it.
- You hold one. A second person you trust holds the same one, and he is **not** the one who keeps the copies.
- So nobody can look inside alone, and the game can go on without you.
- If all key files are lost while the PFRS still runs, it can make a new key. If the PFRS is gone as well, nobody can open the copies.

## Setting it up

**On the second computer** (Windows or Linux):
1. Start the PFRS program and choose **[Keep copies for another PFRS]**.
2. It shows its address and a short code.
3. Let its port through in the router, as you did for the PFRS.

**On the PFRS:**
1. **[Set up the backup...]**, and type that address and code. (On Linux: one line, given in "START HERE.txt".)
2. Save the key file in two places. It asks you to confirm that.
3. Wait for the green line.

## If the PFRS's computer dies

1. On the second computer: **[Start from this copy...]**.
2. Choose the key file, and which copy. The newest one is chosen already.
3. It says how many pilots are in it and how old it is. Click **[Start]**.

- Games and zones recognise it as **the same PFRS**: pilots, passwords, squads and linked email addresses are as before.
- It tells your directory its new address by itself. Nobody has to type one.
- While nothing answers, players still get in as `^Name`. Whoever is in a zone stays there.
- If the old computer comes back, it notices that it was replaced and stops, so there are never two.

## What can be lost

- At most the last minute or so: a pilot made in it has to be made again, a password changed in it is the old one again.
- Saved logins ("Stay logged in") don't come along, on purpose. Everybody types his password once.

## What the keeper of the copies can and can't do

- **Can't:** open them, see names or how many pilots there are, or start the PFRS from them without the key.
- **Can:** delete them, or switch his computer off. You see that as the red line.
- **Sees:** the PFRS's address, and how big the copies are and when they come.

## For you to decide, before or while it is built

1. **Who keeps the copies, and who has the second key?** For testing: your PC keeps them, and you hold both keys.
2. **Does the switch need a click?** Recommended: yes. By itself, a short fault in the internet could start a second PFRS while the first
   still runs.
3. **More than one computer with copies?** Recommended: one at first, built so that a second can be added.

## Until it is built

Once a week, and before every new version, on the Linux computer:

    cd ~/subspace-eternal-database
    sh stop.sh
    tar czf ~/pfrs-copy.tar.gz data
    sh start.sh

Then move `pfrs-copy.tar.gz` to another computer with WinSCP. **Keep it private:** this copy isn't locked, and whoever has it can
pretend to be your PFRS. While it is stopped, usually for less than a minute, players come in as `^Name`.

---

# Part 2: the order of work

Each step is a build that can be tested.

1. **Mend the daily copies that exist now.** They leave out the folders `pilots/pilots` and `pilots/talk`. After
   "go back to <date>", linked email addresses, saved logins and letters waiting for their readers are gone.
2. **Locked copies:** the key file, making a copy, opening it again. On one computer, without a network.
3. **Keep copies only:** the second computer, sending, the green or red line.
4. **Changes within a minute.**
5. **Starting from a copy:** the new address at the directory, and the old PFRS that stops by itself.
6. **An independent review, a drill, and a test guide:** you pull the plug on purpose and start again from the copy.

---

# Part 3: for the builder

Read first: `docs/DESIGN.md`, "One pilot database, and tickets" and "Names, logging in by password"; section 7 and "Safety copy" of
`docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`. Where that and this differ, this one counts: the hourly copy alone was
planned while games still kept their pilots.

**State today**
- Everything is in `data/directory`. Without these it isn't the same PFRS: `server.key`, `server.cert`, `pilots/book.key`, `pilots/which.bin`,
  `pilots/tickets.key`, `pilots/lodges.bin` (the OPAQUE setup: no password works without it), `pilots/people.bin`.
- Also: `directory.txt`, the mail account, `pilots/results.bin`, `pilots/pilots/<id>` (email mark, sessions, saved logins), `pilots/talk/`.
- `directory::copies` makes the dated copies; its `copy()` takes files only, no folders (step 1 above). Test first: link an address, make a
  copy, go back, and recovery by email must still work. Decide what `go_back` does with sessions: they should end, as below.
- `net::veil` hides files with a key that is in the program. That isn't enough here.

**Locked copies**
- Encrypt to a public key (X25519 and an AEAD, both there already: `accounts::talk`); the private half is the key file. The PFRS keeps the public half only.
- Signed by the PFRS, with a counter, so that the keeper can't change one or pass an old one off as the newest unnoticed: the window shows
  date and number, and warns if it isn't the last one the directory heard of.
- A copy has to be of one moment. Take it between two messages of the `Desk`, never file by file while it writes, and never hold
  the desk up: the disk and the encryption belong to a thread of their own.
- Drop sessions and saved logins when starting from a copy. An old rotating secret would otherwise raise the "used twice" alarm, or live again.

**Changes within a minute**
- A whole copy each hour; between them a log of changed files or appended pieces (`Growing` files only grow). Each piece is encrypted, numbered and signed.
- The keeper confirms each number. The PFRS goes on when it is away, and sends what is missing later.
- The limits of the keeper: one PFRS, known by its key and the code; a cap on size; old copies go only after a new one is whole.

**Starting again**
- The same signing keys, so zones (`server::gate`, which remembers the first PFRS it met) and games need no [Take the new one].
- A signed "I am here now" with a term that goes up with each start from a copy. The directory changes its stored address only for the key
  it knew, and only for a higher term. Today it has just an address (`Pilots::At`): it has to remember the PFRS's key from the first meeting on.
- Zones and games carry the highest term they met. A PFRS that hears of a higher one stops, says so, and doesn't start again by itself.
- The public address may not be known to the program itself: the directory sees it. Check that it can be reached before it is told to players.
- Accounts messages change: raise `accounts::say::SPEAKS`, so all programs are replaced together.

**Tests that must be there**
- Everything back: password, email recovery, squad, name clash, results, a letter that was waiting.
- The keeper's files hold no name, address or password in the clear; without the key file, or with a wrong one, nothing opens.
- A changed, cut, missing or old piece is noticed.
- Power cut in the middle of a copy, on either side; a full disk at the keeper; the keeper away for a day.
- Two PFRSs at once: the lower term stops. A stranger can't move the address at the directory.
- No hitch in an arena and no slower login while a copy is made, with 20,000 pilots.
- Session logs hold no key, code, name or address.

**House rules:** the windows in the existing look, a progress bar for what takes longer than a few seconds, Windows and Linux only, a test guide in
plain language. A new branch gets a Windows download only once its name is added to both conditions in `.github/workflows/ci.yml` ("Build test zip"
and the upload after it).
