# Hand-off: after the networking work and the original's behaviour

Written 2027-01-02, after the owner squash-merged `networking-comb-and-general-ss-continuum-functionality` into `main` (**#36**, 3db3c82). He played it: "this played great".

**His next job isn't chosen yet.** Wait for his words. The candidates are below.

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
2. The end of `docs/PROGRESS.md`, from "2027-01-02 — The network" on.
3. `docs/leftovers-to-be-considered.md`: what is open, and "Settled" for C7 to C47.
4. By what he asks for:
   - how the original behaves: `docs/CONTINUUM_FACTS.md`; Sniper: `docs/SNIPER_1996.md`
   - a mode, command or setting of the original: `docs/superpowers/specs/2027-01-02-c25-original-modes-design.md`
   - the network: `docs/superpowers/specs/2027-01-02-network-and-original-warps-design.md`
   - pilots, logging in, PFRS: `docs/DESIGN.md` from "One pilot database, and tickets" up to "Progress bars"; the specs `2026-12-31-pilot-database-and-tickets-design.md` and
     `2027-01-01-login-and-names-design.md` (where they differ, the second counts); leftovers L74 to L83 and "Q"

## What was done last (2027-01-02, #36)

- **Network:** bots no longer explode unhit or late (a death names its shot); files and copies of records go behind everything else; less is sent. Holds for every set of bots.
- **The original's behaviour,** in every mode but Killer Wasp and Sniper 1996 (`World::as_original`): C7 to C47, each asked and answered (C16, C20 and C22 turned out not to be true; C25 waits). What a player feels most: a turn begins at half
  speed; repels push three times; proximity bombs, blasts and antiwarp reach as in Continuum; 0 energy is alive; greens are shared with teammates; King's wormholes keep their spot for 10 s.
- **Killer Wasp** plays exactly as before. **Sniper 1996** follows its own program, but ships start spread over the middle 256 x 256 tiles (his wish).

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
- **The last build he was given:** GitHub Actions run 53277066376 (the branch's last; `main` is the same code). He hasn't said whether his Linux machine has the new directory and PFRS yet.
- Versions of the messages: game 28 (`net::msg::PROTOCOL`), pilots 15 (`accounts::say::SPEAKS`), directory 3. **When one goes up, tell him to replace all programs together.**

## Decided: don't ask again

**The original**
- To settle how the original does something: Continuum's own program first (facts only, never its code), then the whole reference folder until the sources agree.
- A new difference is asked in the exact words in `CLAUDE.md`, and nothing is built before his answer.
- C34: bullets and bombs hit 3.5 pixels beyond a ship; ours stays. No 5-second wait between ship changes. No help lines: an interactive flying tutorial will come instead.
- Rabbit, running, jackpot, speed and powerball: later, as modes in the arena builder. Maps aren't put in our download: players will put them in a folder. Voice messages: a branch of their own.
- Greeting, repeating messages, `?sheep`, near death, the spectators' settings, size of private teams: later, once he has decided where each is edited (arena pack builder, zone crate
  editor, Zone Host). `*ufo`, `*super`, `*shields`, `*watchdamage`: later, in the Zone Host. Map pictures by command and game recording: later.

**Pilots and logging in**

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
7. **The original's modes** in the arena builder, voice messages, or the small settings (see "Decided"): what was read about them is in the C25 spec.
8. **"Work on leftovers":** read `docs/leftovers-to-be-considered.md` back to him.

## Open

**To find out** (he said to go on looking)
- What `Kill:MaxBonus`, `MaxPenalty` and `RewardBase` do. What was tried is at the end of the C25 spec; next would be Continuum's code for a kill message.

**Waiting for his answer**
- The directory's window still says "Directory Database Host". Should it say "Directory Host", now that the file is `subspace-eternal-directory`?
- L80: a clearer message when a zone's address is typed where a directory's belongs.

**Known faults, not mended**
- L83: the daily copies of the PFRS leave out linked email addresses, saved logins and waiting letters. Step 1 of the backup plan.
- L81: `start.sh` refuses in a folder that was emptied while the server still ran. What helped: delete the new `data` folder (only when nothing in it matters) and start again.
- L75: the test `accidents_convict_nobody` failed once on GitHub's Windows computer, never here.

**Not tested**
- A game over the real internet since #36. No independent review of #36 was made either.
- Recovery by email with a real mail account. He wants to set one up later: a Gmail account only for the game was recommended. Sending by itself, without an account: L79.
- He hasn't said yet whether the small login window works for him, or whether he was in Lunar Strain without the `^`.

## How the work goes

- **Recordings of games** guard the physics: `the_same_game_as_before` and `modes_with_rules_of_their_own_play_as_before` (`crates/zones/src/game.rs`), `crates/sim/tests/unchanged.rs`. A
  change made on purpose gets a new number there; those of Killer Wasp and Sniper must stay unless he changes those modes.
- **Bots dying unhit** is measured by `bots_die_of_shots_we_see...` (`crates/client/src/lan/session.rs`): about 1 to 2% over a bad line.
- All tests take about 8 minutes here, the game's own (`-p client`) nearly all of it.
- **Continuum's program** is `Continuum40.exe` in his reference folder, with `Continuum40-analysis/strings.txt`. To read it: link his PC to the session, copy only the needed bytes, and
  disassemble them (Python `capstone`). His PC asks him about each PowerShell command, so few and small ones.
- Tests first; a fresh reviewer for anything about security; then push and wait for GitHub (25 to 30 minutes).
- **Downloads:** the run's page, "Artifacts": `subspace-eternal-v0.0.1-windows-x86_64`, `subspace-eternal-linux-pfrs`, `subspace-eternal-linux-directory-server`.
- **A new branch gets no Windows download until its name is added** to both long conditions in `.github/workflows/ci.yml` ("Build test zip" and the upload after it).
- "[skip ci]" in a commit text skips the build. "[all]" builds Mac and others too: only when he asks. **Before he squash-merges, remind him to empty the box
  "Extended description"** (it appears only after the first click on [Squash and merge], above "Add a comment"), or those words end up in `main`'s commit. He may also ask Claude to
  merge for him: only on his word for that branch.
- At the end of a session: `docs/PROGRESS.md`, `docs/DESIGN.md` if something was decided, and the leftovers.
- His reference sources are on his PC, in `Documents\subspace-eternal\reference`.
