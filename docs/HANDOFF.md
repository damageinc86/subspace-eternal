# Hand-off: after the PFRS and logging in

Written 2027-01-01, after the owner squash-merged `oath-networking` into `main` (**#35**, d9aaf6c). `main` is the same as that branch was.

**Next chat, first thing:** this file replaces the older `docs/HANDOFF.md`. Save it there with the first commit of the new branch. It isn't in `main`
yet, because Claude doesn't commit to `main`.

**The owner's next job isn't chosen yet.** Wait for his words. The candidates are below.

## Who you work for

damageinc86, owner of the project, **not a programmer**: plain words, click-by-click steps. `CLAUDE.md` has his standing rules. What came up
again and again:

- **Never commit to `main`.** Every project gets a branch of its own from `main`, named as he spells it. He squash-merges himself.
- **Plan first, in plain language.** He approves it before anything is built.
- He tests each build himself and sends screenshots. Answer what the picture shows.
- He likes short, clear texts in the game, and has strong views on them. Don't reword one he has approved.
- Never ask him for a password in the chat. No addresses, names, keys or codes in logs.

## Read first, in this order

1. `CLAUDE.md`, then this file.
2. `docs/DESIGN.md`: "One pilot database, and tickets" up to "Progress bars".
3. `docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`: the seven steps. Part 1 was written for him.
4. `docs/superpowers/specs/2027-01-01-login-and-names-design.md`. Where the two differ, this one counts.
5. `docs/leftovers-to-be-considered.md`: L74 to L83, and "Q".
6. The end of `docs/PROGRESS.md`.

## What runs now

| Program | File | Port (UDP) |
|---|---|---|
| Game | `subspace-eternal` | |
| Zone Host | `subspace-eternal-zone-host` | 7650 |
| Directory: the list of zones | `subspace-eternal-directory` | 7700 |
| PFRS: who the pilots are | `subspace-eternal-pfrs` | 7701 |
| All three without a window, for servers | `subspace-eternal-server` | |

- **His setup:** directory and PFRS on a Linux machine (`subspacevm`, in the folders `~/subspace-eternal-directory` and `~/subspace-eternal-database`),
  zone "Lunar Strain" on his Windows PC. Tested by him over the internet on 2027-01-01: the zone is listed, and his game reached the PFRS.
- **The build he has:** GitHub Actions run 53224670432. `main` had no run of its own (the merge text held "[skip ci]"); the code is the same.
- Versions of the messages: game 28 (`net::msg::PROTOCOL`), pilots 15 (`accounts::say::SPEAKS`), directory 3. **When one goes up, tell him to replace all programs together.**

## Decided: don't ask again

- No key is kept on a player's computer. Logging in is by password; "Stay logged in" is a box, off by default.
- PFRS away: everybody comes in as `^Name`, whatever the zone's owner set. Who is inside stays.
- Zones never hold passwords. Zones always may let `^` players in.
- Players see only addresses they typed themselves; the PFRS goes by its name.
- No login window at the start, and no pop-up when the PFRS is missing. All of that is behind the "Pilot:" button, 100 pixels right of where it was.
- The pilot window is small and centred. When a zone asks for the password, a small login window opens, and the right password leads straight into the zone.
- The chat line "The PFRS couldn't confirm who you are (...), so you play as ^Name for now." stays word for word.
- Email is optional, with his red warning. No email and a forgotten password: the pilot is lost.
- No linking of two PFRSs.

## What can come next

1. **Backup of the PFRS** (step 3): planned, put off. `docs/PFRS-BACKUP-PLAN.md`. Claude's advice: before real players come, since a dead disk loses all pilots.
2. **The directory as a small program of its own** (step 4); the old network of directories is taken out.
3. **Chats that stay** 30 quiet days, with backup to a `.log` file (step 5).
4. **Records without a limit**, and [Back up my statistics...] (step 6).
5. **Noticing banned players** who come back under another name (step 7).
6. **Fights with up to 500 players** (L74).
7. **"Work on leftovers":** read `docs/leftovers-to-be-considered.md` back to him.

## Open

**Waiting for his answer**
- The directory's window still says "Directory Database Host". Should it say "Directory Host", now that the file is `subspace-eternal-directory`?
- L80: a clearer message when a zone's address is typed where a directory's belongs.

**Known faults, not mended**
- L83: the daily copies of the PFRS leave out linked email addresses, saved logins and waiting letters. Step 1 of the backup plan.
- L81: `start.sh` refuses in a folder that was emptied while the server still ran. What helped: delete the new `data` folder (only when nothing in it matters) and start again.
- L75: the test `accidents_convict_nobody` failed once on GitHub's Windows computer, never here.

**Not tested**
- Recovery by email with a real mail account. He wants to set one up later: a Gmail account only for the game was recommended. Sending by itself, without an account: L79.
- A friend on another internet connection, with the current build.
- He hasn't said yet whether the small login window works for him, or whether he was in Lunar Strain without the `^`.

## How the work goes

- Tests first; a fresh reviewer for anything about security; then push and wait for GitHub (25 to 30 minutes).
- **Downloads:** the run's page, "Artifacts": `subspace-eternal-v0.0.1-windows-x86_64`, `subspace-eternal-linux-pfrs`, `subspace-eternal-linux-directory-server`.
- **A new branch gets no Windows download until its name is added** to both long conditions in `.github/workflows/ci.yml` ("Build test zip" and the upload after it).
- "[skip ci]" in a commit text skips the build. "[all]" builds Mac and others too: only when he asks. **Before he squash-merges, remind him to empty the description box,** or those
  words end up in `main`'s commit.
- At the end of a session: `docs/PROGRESS.md`, `docs/DESIGN.md` if something was decided, and the leftovers.
- His reference sources are on his PC, in `Documents\subspace-eternal\reference`.
