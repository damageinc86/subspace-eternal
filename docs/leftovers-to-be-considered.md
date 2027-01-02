# Leftovers to be considered

Everything that was asked, offered or put off while building Subspace
Eternal and is still waiting. Started 2026-12-22 at the owner's request.

**Owner:** say "work on leftovers" in any chat to get this list read back
to you. Answer by number, in any order ("Q3 yes, F1 do it, L4 drop").

**Agents, how to use this file:**

- When the owner says "work on leftovers", read this file, check each item
  against the code and `docs/DESIGN.md` (it may have been settled since),
  and report what is still waiting, in plain language, questions first.
  Then wait for him to choose.
- Whenever he leaves a question unanswered, or a fix, idea or review
  finding is put off, add it here in the same session with the date and
  where it came from.
- When an item is answered or done, move it to "Settled" with the date and
  his answer, and record decisions in `docs/DESIGN.md`.
- Numbers are never reused. Give a new item the next number in its group.
- Listing an item is not permission to build it.

## Q. Questions waiting on the owner's answer

**Stats and records** (design approved 2026-12-24, all four steps built:
`docs/superpowers/specs/2026-12-24-lan-stats-design.md`)

**Decided by the owner (2026-12-24):** LAN history stays in home LAN games. It never
goes along to an online profile, server or ranking. So no signed copies that travel
and no linking of LAN records to a login.

**Decided by the owner (2026-12-24):** use every protection we can find against the
LAN host altering stats, round results and rankings. In the design; all built but the scrambled file (L22):

- Matches in a chain (each holds the SHA-256 of the one before), as in Crosby and
  Wallach's tamper-evident logs; round by round, so an unfinished match shows too.
- Every player's game counts for itself from the events it sees, and signs the
  result. Results show as confirmed by all, by some, unconfirmed, or altered.
- Every player's game keeps the newest fingerprint of each host's book, and checks on
  joining that today's book still contains it (witnesses, as in transparency logs).
  Used only for checking in LAN games; it is no history that travels.
- Host seals with a key that moves on and is wiped (forward-secure sealing); keys in
  the PC's security chip: **no** (owner, 2026-12-24).
- The match's events are kept, so any game can recount; impossible numbers flagged;
  the zone's fingerprint beside each match; the file scrambled.
- Limits to tell plainly: a match nobody else was in, everybody working together, or
  a changed game program feeding false events while playing.

**Internet play**

- **Q36. Renaming a pilot** (asked 2026-12-26 after he wondered why a new name didn't count). Now a name is
  for good and a new name is a new pilot, as in the original. Should a pilot be able to take a new name and
  keep record, squad and chats, with the old one reserved for him?
- **Q42. Giving a pilot up for good.** [Delete...] only takes a pilot off this computer. At the *same* directory the name stays his, so it can't be made
  anew there (at a new directory it can, since 2026-12-28). Should there be a [Give up for good...] (with the password) that frees
  the name? Every directory would need the new build (SPEAKS goes up).
- **Q43. [Save my pilot to a file...]** (offered 2026-12-28 after he asked what happens when a hard drive dies). One small file for a USB stick, which
  opens only with the password; it works with an empty new directory. Until then: copy the folder
  `%APPDATA%\\Subspace Eternal`. Asked whether to build it.
- **Q44. One network of directories.** Approved 2026-12-28, all 5 steps built 2026-12-29, not tested between two homes
  (`docs/superpowers/specs/2026-12-28-directory-cluster-design.md`). Still to come from him, before the real start: which directory is the
  genesis. The network of the real one is then built into the game, and a hidden switch begins it.
- **L45. One directory for each internet address** isn't enforced yet (test networks may have two at home). Needed for the real network.
- **L52. The real network starts completely empty** (owner, 2026-12-29: "every piece of software to start completely empty without any
  leftovers from testing. A brand new genesis and brand new network"). To be built before it begins: directories, zones and games of the real
  build take nothing from the test networks (pilots in the game's folder, what zones know of pilots, records, squads, chats, copies, addresses of
  directories, identities). Players' settings, graphics, sounds, maps and beacons stay. Until then: tests go on for long, features come and go.
  Belongs to L48 and Q44.
- **L46. The line of directories can fill up** (300 entries, each change of the leader is one): after years it needs a
  way to begin anew with the same order. 2026-12-29.
- **L47. Games don't compare the leader's signed sums.** Directories do, also when two of them meet for the first time. A game
  that uses directories of two halves which never meet could be the only witness. 2026-12-29.
- **L48. Before the real network: the button for a network of its own goes.** Directory Database Host asks one thing since 2026-12-29 (the address
  of any directory). [Advanced...] still has [Begin a test network of its own...], and the Linux script still takes TEST. Agreed: nobody can
  start a network from the program then.
- **L51. Should the code be private while testing?** (He, 2026-12-29.) Told: it doesn't make pilots safer, testers may ask for the source (AGPL),
  and private builds cost money. Public until he says otherwise.
- **L49. A change that only counts at one of two directories.** Shown calmly now, and named in the log. A request that waited its 7 days at one
  directory waits again at a new one (it can't know that they passed). Two changes older than a week in two places stay apart until the
  pilot changes something again. Should his game settle that by itself? 2026-12-29.
- **Q38. Nobody may have power over the pilots** (owner, 2026-12-27). Built: pilot code, directories as equals, email recovery
  by two. Rest: kick and ban in Zone Host. Then squads.
- **L42. The file of pilots only grows** (`accounts::people`): every change adds a piece, nothing is ever packed. Fine for
  many thousand pilots; pack it one day at a start.
**Arenas and packs**

- **Q1. Arena pack names.** Arena names inside zones are all lowercase
  without spaces. Should the arena builder name packs that way too?
  (2026-12-09)
- **Q2. Building over an existing pack.** If you build a new arena under an
  existing pack's name and say Yes to overwriting, the old pack's extended
  graphics are replaced too. Is that what you want? (2026-12-16, #22)
- **Q3. Chat in the arena builder.** Chat is switched off there, so
  commands like `?flags now` can't be typed. Do you want it on?
  (2026-12-16, offered)

**Base Duel bots**

- **Q4. Long rounds.** Anchors now survive so well that bots playing only
  bots finish few rounds: about 1 to 5 an hour, against about 8 in the
  league replay. Is that fine, or should rounds end sooner? (2026-12-16)
- **Q5. Speed and spacing.** Bots cross a base at about 8-9 tiles a second
  (league players about 15) and rushers fly about 3.5 tiles apart (league
  5.4). Good enough, or keep tuning? You called them a good milestone and
  said you may come back to them. (2026-12-16)

**Warzone Flagging bots**

- **Q14. The spawn area as an anti-warp area.** You said the safe/spawn area
  and about 70 tiles around it is an anti-warp area. The Warzone bots respect
  that, but nothing in your map file marks it, so human players can still
  warp and lay portals there. Should the game itself block that? (A region
  in the map could do it.) You said to revisit this later. (2026-12-23)
- **Q15. "Swinging".** What exactly do you mean by swinging when attacking a
  base? For now the bots recharge while attached to the anchor, then let go
  so his speed throws them forward. (2026-12-22)

**Hangar and look**

- **Q6. The dark nebula.** At 1920x1080 the new hangar fills the screen, so
  the nebula is mostly hidden behind the right door. Where should it go?
  (2026-12-15)
- **Q7. The space backdrop picture.** Where did the blue/purple picture
  behind the hangar come from? We need to know its licence. It is kept in
  the private art repository until then. (2026-12-01)
- **Q8. The art key's expiry date.** Builds use a GitHub key (`ART_TOKEN`)
  to add the bought art. When it runs out, that art disappears from new
  builds. What is its expiry date? (2026-12-01)

**Controls and older questions**

- **Q9. The F8 "Graphics" key.** It turns the starfield and light effects
  on and off, which was a guess at what Continuum does. Should it do
  something else? (2026-12-02)
- **Q10. The turret picture problem.** You mentioned one design problem with
  the turret graphic but the notes never say what it was. Is it still
  there, and what is it? (2026-12-03)
- **Q11. The Shark in the 1990s.** The original CD settings files have no
  Shark. Was it missing from early SubSpace, or set somewhere else?
  (2026-11-28)
- **Q12. The separate map editor.** An earlier agent's map editor (pull
  requests #1 and #2) was closed on 2026-12-05 and 12-07 without being
  merged, and "Map editor" in Engineering still says "Coming soon". Should
  it be revived, started fresh, or left for now?
- **Q13. Old pull requests #19, #23 and #24.** Everything in them is now in
  `main` by way of the LAN hand-off. May they be closed? (2026-12-22,
  widened 2026-12-23)

## C. Continuum behaviour to look up, then ask

Look these up in the reference folder first, then ask in the exact wording
in `CLAUDE.md`.

- **C1.** `?go` to the arena you're already in: ours restarts it. What does
  Continuum do? (2026-12-09)
- **C2.** Continuum's arena name limits: length, and private arenas starting
  with `#`. (2026-12-09)
- **C3.** ASSS's `AntibrickwarpDistance` setting isn't in the game. It is
  off by default in ASSS. (2026-12-08)
- **C4.** What the original `HUM` sound was for. (2026-11-28)
- **C5.** How the original treats very large `BombThrust` values (one zone
  file has 64536, which could mean -1000). (2026-11-28)
- **C6.** Our rounding was checked against `nullspace-rs`, not a real
  Continuum client. Recordings from one would settle it. (2026-11-28)

**Asked 2027-01-02, waiting for his answer.** None of it is built; none is for Killer Wasp or Sniper.

- **C25. What of the original we lack.** Rabbit, running, jackpot, speed and powerball: later, as modes in the arena builder (owner, 2027-01-02). Voice messages: later, in a branch of
  their own. Maps: shared another way, in a folder players fill. All of it and what was read: `docs/superpowers/specs/2027-01-02-c25-original-modes-design.md`. **Small settings and staff commands:** later too; he wants to
  decide first where each is edited. **Still open:** what `MaxBonus`, `MaxPenalty` and `RewardBase` do (he wants Claude to go on looking).

## F. Small fixes found and put off

**Extended graphics editor and packs**

- **F1.** Double-clicking a pack only selects it instead of opening it.
- **F2.** [Back], after closing the picture window, drops unsaved picture
  choices without asking.
- **F3.** The session log doesn't say how many zone crate copies a graphics
  save updated, or when an old pack's pictures come from its game mode.
- **F4.** The pack list reads every pack twice (only a little slower).
- **F5.** Choosing Quit or another zone with unsaved graphics, then Yes,
  goes to the hangar instead of quitting or joining. *Recheck.*
- **F6.** The arena builder doesn't count an opened pack's pictures when
  deciding if something changed. *Recheck.*

**Game modes and arenas**

- **F7.** `?recycle` restarts the flags and scores but not the game mode's
  own rounds.
- **F8.** Periodic rewards also pay for flags touched between turf rounds.
  *Recheck.*
- **F9.** The countdown's "1" stays a moment after "Round started!".
  *Recheck.*
- **F10.** All doors start closed until the first door change. *Recheck.*
- **F11.** Game mode editor: with 17 or more modes the list runs over its
  heading; a broken mode's reason is cut at 51 letters; editing a broken
  mode's description starts empty. *Recheck.*
- **F12.** Renaming a mode while a zone crate can't be written leaves the
  rename half done. *Recheck.*
- **F13.** Behind the scenes, from the arena builder review: pictures remembered by name only, warp warnings
  not logged, slow folder scans, line endings changed on rename. *Recheck.*

**Bots**

- **F14.** An anchor holding its own warp-in tile spins slowly instead of
  facing its target.
- **F15.** The game pauses for about 0.4 seconds the first time a bot of
  each ship size appears.
- **F16.** Marvin's top-speed sum leaves out gravity in our copy, and bots
  in the middle read an enemy's true energy.
- **F17.** Your "Solo" bot once exploded right after respawning (v0.0.35).
  It couldn't be reproduced and you said to leave it. If it happens again,
  send the session log.

- **F18.** Warzone bots: a rare match that never gets going (1 of 28 on
  `egfl`). See "When we come back to these bots" in `docs/WARZONE-BOTS.md`.
  (2026-12-23)
- **F19.** Warzone bots keep trying to attach where enemy antiwarp forbids
  it. (2026-12-23)
- **F20.** About one in four or five job changes of a Warzone bot comes
  within a second of the last. (2026-12-23)

- **F22.** Switching map or mode in the graphics editor drops unsaved
  picture choices without asking (from #18's review). *Recheck.*

*Recheck* = reported before later changes and not confirmed since. Check
that it still happens before fixing it.

- **F23. Two tests that fail now and then on GitHub's Windows computer** (2026-12-30): `accounts` `accidents_convict_nobody` ("New names have to wait a
  few minutes") and `headless` `a_directory_begins_on_the_server` (after 60 seconds). One each in two runs of the same build, the third run passed.
  Both depend on time; make them independent of how busy the computer is.

## L. Later ideas and planned work

- **L70. Names of unused pilots become free again** (2026-12-31). Talked through with the pilot database's design and put off by the owner ("too complicated and cumbersome right now"). The idea: free after about
  2 years without a login; only the name changes hands, never record, squad or chats.
- **L71. Statistics on a website, live** (owner, 2026-12-31). A zone sends its numbers to a web address its owner enters; the page reads its own copy. A project of its own, after the pilot database's steps.
- **L73. Small things the reviews of the pilot database found**, put off: a player whose zone hasn't taken a new database yet reads "Join again", which doesn't help; no warning when a public directory points to
  127.0.0.1; `DB` in capitals isn't understood; a computer signed out by a new password stays in the zone it is in until it leaves (step 4); entries of the record are still written by the arena itself (to the
  system's memory, not waiting for the disk).
- **L74. How big can one fight be?** (2027-01-01) Owner: as efficient as the original, which ran zones with hundreds of players on modems. An arena takes 128 now, a zone 60 by default. Worth a project: smaller position messages
  (27 bytes now, the original's 16 to 22), several in one packet, a test with 500.
- **L75. A test that trips now and then** (2027-01-01): `accidents_convict_nobody` (the old network of directories) failed once on GitHub's Windows computer, and 12 of 12 times not here under load. It goes with
  that network in step 4.
- **L76. `^` scores of somebody who has a pilot** (2027-01-01): what he plays as `^Name` while the PFRS is away doesn't count for his pilot. Scores from before he made his pilot do.
- **L77. Directories with pilots of their own** (2027-01-01): the game makes no pilots there any more; the page for it in Directory Database Host goes with step 4. Until then such a directory's zones have `^` players only.
- **L78. A PFRS set back to an older copy** (2027-01-01): passwords changed since then are the old ones again. Belongs to step 3.
- **L79. The PFRS sends its emails itself** (owner, 2027-01-01: "ok that sounds good"), without a mail account: once the
  game has a domain and a permanent server. Needs port 25 open, SPF or DKIM, and reverse DNS there; built into the
  PFRS, no Haraka. Until then an account made for it. (Proton Mail: only paid, with a domain of one's own.)
- **L80. A zone's address typed as a directory's** (2027-01-01; asked, not answered): Zone Host said "your program is
  older" when the owner typed port 7650 instead of 7700. Say: "That is a zone, not a directory. A directory's port is
  usually 7700."
- **L81. Starting anew in an emptied server folder** (2027-01-01): the owner deleted what was in the folder while the server still ran; `data` was there again (or still), so `start.sh` asked for a name
  and then refused ("There is something in this folder already"). It should end the old program first, say what to do before it asks, and offer to put the old `data` aside.
- **L82. Backup of the PFRS** (owner, 2027-01-01: put off, to be done on a branch of its own): the whole plan is in `docs/PFRS-BACKUP-PLAN.md`.
- **L83. The daily copies leave out two folders** (found 2027-01-01): `directory::copies` takes files only, so after "go back to <date>" linked email addresses, saved logins and letters that wait are
  gone. To be mended before the real start; step 1 of that plan.
- **L84. Logging in at a new PFRS with a pilot of the old one** (owner's picture, 2027-01-02; the mending is offered, not answered): he got "This directory knows this pilot only from somebody's copy ...
  Start the game once on a computer that knows him." That advice can't work any more: games keep nothing a password is proven with. Cause: at each start the game brings its own pilots' stories to every PFRS
  it finds (`pilot::bring`, `Account::refresh`), zones' copies do too, and the new one then knows the name but can't check the password. Reproduced. What helps today: the old PFRS's `data` folder, or
  [Make a pilot...] with the same name (works; it is another pilot, the old record isn't his). Offered: say that in the message, with a button to make the pilot; stories without a password don't go to a new PFRS.

- **L72. [Create headless server version...] in Pilot Database.** For a server there is the Linux download so far.

- **L1.** Online play: designed and approved 2026-12-25
  (`docs/superpowers/specs/2026-12-25-internet-play-design.md`), built in eight steps.
- **L53. Ration the route searches of the SVS bots?** (2026-12-30.) Done for the King bots only. The SVS bots still ask for a long way on
  every tick while they chase: up to 14 ms a tick with 32 of them on the SVS map, about 50 ms at worst with 8 on the King map.
  **Owner, 2026-12-30: don't touch them.** He will open a branch of its own for the SVS bots some day, if need be.
- **L3.** ASSS-style add-on modules for finished arenas (kill streak
  notices, extra announcements, flair).
- **L4.** Bots inside arena packs, and saving bot line-ups in zones with
  several arenas. (For public zones done 2026-12-25: a beacon file has each arena's bots.)
- **L5.** A welcome message setting for your own zones, and menu colours.
- **L6.** Choosing ship settings files from Zone Admin's Arena settings.
- **L7.** New game modes in the Game mode builder, such as a TF2-style
  payload mode, racing, and custom digit sheets for them.
- **L8.** Movable countdown timers.
- **L9.** Engine trails for other ships (only yours has one).
- **L10.** Hangar stations that still say "Coming soon": map editor, tileset
  editor, stats, screenshots, saving recent gameplay video,
  Export beacon.
- **L11.** Letting players other than zone admins use some bot commands. For online zones
  it is built (2026-12-25, `?bot` and [Change bots]); LAN beacons stay with the host only.
- **L12.** Sniper 1996: parts that are still approximate (prize
  distribution, some mine and shrapnel rules, special tiles). See
  `docs/SNIPER_1996.md`.
- **L13.** Mac and Linux downloads (paused 2026-12-01). The owner plans them (2026-12-24):
  build nothing that only works on Windows.
- **L14.** Reading more facts out of the Continuum program, to tie its rules
  to its messages.

- **L15.** Come back to the Warzone Flagging bots (owner, 2026-12-23: "at a
  later date"): weak spots and ideas are in `docs/WARZONE-BOTS.md`.

- **L16.** While watching another player in a LAN game, "S2CLatency" always
  reads 0 ms: each computer only knows its own delay. Comes with the lag
  limits (L19).

- **L18.** When a host takes something out of his zone, the file you once got for
  it stays in your folders. Nothing removes it. (2026-12-24)

- **L19.** Moving players with too much lag to spectator, as the original does. The
  owner wants to think it over first, more so for online play. **Ask him before
  building it.** (2026-12-24)
- **L20. `?stats` when playing alone.** It works in LAN beacons only: nothing keeps
  stats of local games yet. (2026-12-24)
- **L21. Very long records.** Mostly solved on 2026-12-25: after a session only signed
  results stay, some 15 MB a year for an arena played an hour a day. Over 90 MB (six years
  of that) no copy is kept, over 96 MB it isn't checked. Later, if ever needed: send a
  newcomer only what is new to him.
- **L22. Scrambling the record file.** Done 2026-12-26: he wants every file of game, zone and directory
  hidden as well as possible. `net::veil`; logs stay plain, and what players edit (maps, settings, packs, bots).
- **L23. Each game checks kills on bots for itself** (option 3 of Q31). Now they are the
  host's word, but for the kills everybody sees. Only if he still wants it. (2026-12-24)

- **L24. The rest of LAN play, stage 5:** long sessions on bad connections and several
  beacons at once. Not started; it would also be a good first step for online play.
  (2026-12-25)

- **L25. Old pilot names** (2026-12-25): do unused names in the pilot database ever become
  free? Until the owner says so: never. Needed by step 4 of internet play.
- **L26. Staff powers online** (2026-12-25): who may do what (moderator, super moderator,
  sysop)? Needed by step 6 of internet play, with L19 (lag).
- **L27. Zone Host, small things** from the review of step 1 (2026-12-25). None loses anything:
  1. An owner can only be taken off the list while he is in the zone; a list of owners by name
     with [Remove] would be better. (Best with accounts, step 2.)
  2. (done with accounts, 2026-12-26)
  3. "Another place" takes plain letters only and no pasting; a path with "ü" can't be typed.
     Dropping the file on the window works.
  4. A very long list of arenas is cut off on the Zone page.
  5. A newer beacon that can't start has already replaced the older one under "Zones you hosted
     before".
  6. If a zone's identity file can't be read for a moment, the zone gets a new identity.
  7. An owner may read about putting records back, which only LAN beacons can do.
- **L28. Troublemakers in a public zone** (2026-12-25), before zones are open to strangers
  (step 6): leaving and coming back gets round the three seconds between two changes of the
  bots, and floods the chat; one player going in and out all the time makes others wait at the
  door ("Too many are coming in at once"). Count both by connection.
- **L30. Zones of 500 to 1,000 players** (owner, 2026-12-25: usual in the early days). Now 128 in a
  whole zone (`room::MOST_PLAYERS`, `quic::MOST_CONNECTIONS`, Zone Host's field), my limit from LAN
  play. To do as a job of its own: count the limit per arena, not per zone; send the positions of
  far ships less often, as ASSS does (look up its rule first and raise it with the owner in the
  usual words); how the original spread people over public arenas; then a test with 1,000 simulated
  players that measures traffic and time per tick, and set the limit by that.
- **L33. His friend's connection** (2026-12-25). Choppy over playit.gg at 140 ms. Wanted: his
  friend's newest session log, or the "ping" lines in Zone Host's log after a game with the build
  of 2026-12-25. That tells whether packets get lost or come unevenly.

- **L36. Accounts, small things** (2026-12-25, from building step 2b):
  1. (Done: "Chosen pilots" for who may change an arena's bots.)
  2. A pilot signs records only with his first computer: with others his results have one
     confirmation less.
  3. A zone without a database: the first Dave there doesn't keep the name yet (approved design).
  4. If the database's clock was ahead once, requests made afterwards wait longer by that much.
  5. The game doesn't tell by itself that recovery words were set for a pilot; zones do.
  6. Behind a relay all players look like one home, so there one stranger can use up a day's recovery
     emails for everybody.
  7. Sending through Gmail wasn't tried with a real account yet: the owner's test will show.

- **L37. The server version, small things** (2026-12-25, from building step 3):
  1. A directory on a server has no window from afar: its settings are changed on the PC and the
     folder is uploaded again. Moving it back home is done by hand.
  2. A zone on a server can only be started from there once it is shut down from afar.
  3. Controlling a server from a second PC of the owner: the key would have to go there (now: copy
     `control.key` by hand).
  4. The server program isn't updated from afar.
  5. No servers with ARM processors.
  6. If the system kills the server program (out of memory, say), Linux with systemd starts it again
     within seconds. Elsewhere it may stay off until that computer restarts.

- **L38. The Mac download** (owner, 2026-12-25: "include a mac build"). Built 2026-12-26 (run
  52017774618, `subspace-eternal-v0.0.1-macos`) for both kinds of Macs; the tests of the rules, zones and pilots pass
  on a real Mac. Nobody has seen it draw: GitHub's Macs have no graphics card. Wanted: somebody with a Mac
  who starts it (`docs/MAC-START.txt`).

- **L39. Chats, small things** (2026-12-26, from building step 4a):
  1. A zone a pilot was in can claim he was there longer than he was, back to the day he made his
     pilot. His own game could confirm the time too, as it does with matches since 4c.
  2. While the pilot database is away, a private message to a pilot you never wrote to can't be sent
     (the zone's way would let its owner read it). To people in your list it waits and goes later.
  3. A computer of yours that is off for a year loses letters that waited for it; so does one with
     more than 500 waiting. Your other computers have them.
- **L40. Directories as equals, small things** (2026-12-27): a computer added to a pilot at one directory is "(unknown)" in
  the list of computers at another, as names of computers aren't swapped.
  - **Two settled ends.** If two directories can't reach each other for more than 7 days, and a pilot's password is changed
    differently at both meanwhile, each stays with its own ("the same pilots but for 1"). The rule to settle it exists
    (`Deed::Unite`, with both passwords); his game has no button for it yet.
  - One player who changes his game can make one pilot number in two groups; directories then stay different for him alone.
  - "Your pilot" doesn't say when one of the two directories for email recovery is gone for ever. (Turn it on again.)
  - Whoever runs a directory can try common channel names against the marks channels travel under. Channels were never secret
    (their names are the only key, as in the original).
  - A pilot's time played counts only what zones report to directories that still know him or did; a stranger's claim gives way
    to that of directories the owner chose.
- **L41. Windows servers without a graphics card** (2026-12-26: Directory Database Host closed at once on his friend's VM).
  A download of its own brings Mesa, which draws with the processor; tried on GitHub's Windows machine. His
  friend found it used 25% of the processor (2026-12-27): it draws once a second now while nobody touches it. Rest: two client
  tests sometimes fail on GitHub's slow Windows machine only (`two_pilots_chat_across_zones`,
  `deploy_find_join_and_shut_down`): give them more time.

- **L42. Squads, small things** (2026-12-27): lines written while you are offline are lost, as with channels; the Chats window
  doesn't list who is online of your squad; a squad of more than 500 pilots shows 500 in `?squadlist`; the button "Stats for last match" covers
  the end of the F2 box's Full view on a window 1541 wide.
- **L43. Records of all zones, small things** (2026-12-27): a zone whose matches are often denied isn't marked as a whole yet (each such match is
  red); no ranking over several zones; the `%area` names of Continuum are right, but where one part of the map ends is our reading (five equal parts);
  `%red` means the nearest enemy carrier on our radar, also our reading.

- **Q34.** Settled by building it (owner asked for the button 2026-12-27): [Delete...] on "Your pilot" takes a pilot off the
  computer with his chats, after a page that says so. In the database he stays.

- **L44. Bots that use slanted walls** (owner, 2026-12-28: "for a later idea"). Bouncing
  bombs and bullets now turn on a wall's real slope, so a shot can be banked round a
  corner on purpose, and shots pass the open half of a wall tile. The bots' own shots do
  so too, but they still plan and look around whole squares: teach them to bank shots off
  slants, to fire and see through the open half, and to expect it from players. See
  `docs/DESIGN.md`, "Walls as solid as they look". (Numbered after L43, the last one on
  the `internet-multiplayer` branch.)

- **L54. Killer Wasp, what comes next** (2026-12-30; branch `possible-game-mode-killer-wasp`): steps 2 (bots) and 3 (LAN, internet, stats, records, arena packs, built-in zone) are built; for later: bots that throw pods
  into bays, catch throws, and do what a teammate types on team chat; step 4, polish. To ask him: is Normal too easy or too hard, is the push of 45 seconds
  too fast, is the laser too strong on the open map; does he like bots filling up the ready-made zone from the start.

**Team versus** (2026-12-30; numbers left free for other branches before these)

- **L60. The league version and captains picking teams** (idea K5): rosters, `?allowsub`, burned items. Left out by agreement.
- **L61. Team versus bots and their rockets**: they seldom use them, so most are lost with the ship.
- **L65. The records window lists the copies of a Team versus arena one by one** ("versus", "versus2", ...). `?stats` and ratings count them
  as one already. Joining them in the window means joining results signed by different arenas; ask him whether he misses it.
- **L66. A Team versus map's normal start positions** (after a death) may lie outside its walls with a settings file that isn't the map's.
  The Game mode builder says so and offers "After a death: start spot". Changing the settings file by itself was not asked for.
- **L67. The built-in Team versus map**: he finds its tiles not appropriate (2026-12-31). It stays until he names or sends a map to replace it.

## Settled

- **C47. Wormholes keep their destination for `SwitchTime`** (owner, 2027-01-02: "i agree, yes"): built, in every mode but Killer Wasp and Sniper 1996; of our own arenas only King has a
  time (10 s). By the server's clock, so it is the same place for everybody. Tests `a_wormhole_keeps_its_destination_for_switch_time`, `everybody_has_the_same_clock`.
- **C46. A turn begins slowly** (owner, 2027-01-02: "Then yes, i agree"): half the rate for the first 14 ticks of a turn, in every mode but Killer Wasp and Sniper 1996. Test
  `a_turn_begins_at_half_speed`. The setting of its own that Continuum reads first has no known name, so it isn't read.
- **C35 to C45** (owner, 2027-01-02: "keep subspace/continuum behavior"): built, in every mode but Killer Wasp and Sniper 1996. Repels push three times; bad prizes add no bounty; damage
  takes upgrades without bounty too, for 1 bounty each; warping and one's own bomb leave 0 energy (alive, recharging); "(45%)" and " MAX"; antiwarp in a square (instead of L69's circle);
  flaggers' bomb delay and price; a thor's blast; waits after a portal or brick; the longer EMP; slow turning with the engines shut down. **C34: ours stays** at 3.5 px (his choice).
- **C10 to C23** (owner, 2027-01-02: "if c10-c23 are from true subspace/continuum behaviors, then yes"). Checked in Continuum's program. Built: C10 to C15, C17 to C19, C21, C23, some
  of them a little different from how they were asked (`docs/CONTINUUM_FACTS.md`). **Not true, so not built:** C16 (exactly enough energy does fire), C20 (a flag carrier pays for the
  gun level without the upgrade) and C22 (see C39). C24: mines reload by `LandmineFireDelay`, as ours do.
- **C9 corrected:** Continuum's warp does not wait for the bomb, and a try without energy costs nothing; the weapons wait half a second after a warp. So it is now.
- **C27. Sniper 1996's ships start spread out** over the middle 256 x 256 tiles (owner, 2027-01-02: "spreading over 256 tiles is good though"): built, `WarpRadiusLimit=256` in
  `sniper.conf`. Test `sniper_ships_start_spread_out`.
- **C26 to C33. Sniper 1996 as its program** (owner, 2027-01-02, later that day: "if these are from "in the 1996 program" then, we should keep those in our game"): built. The start
  places stay at his 256 tiles (C27). Tests `sniper_ships_turn_as_in_1996`, `sniper_bonuses_and_shrapnel_are_as_in_1996`.

- **C7, C8, C9. Warp and portal as the original** (owner, 2027-01-02: "Build the plan"): built the same day in every mode but Killer Wasp and Sniper 1996, which keep their own
  rules. `World::warp`, `World::fire`; tests in `world.rs`.
- **Round bomb blast, and a proximity bomb fired on top of an enemy going off at once** (owner, 2027-01-02: yes to both): built, in the same modes.

- **L62, L63, L64. Team versus: start spots, several matches at once, its rules in a window** (owner, 2026-12-31): built the same day.
  Sections 11 to 13 of its design.

- **L55. Killer Wasp's own numbers in the records and `?stats`**: built 2026-12-31, all 78 (design, section 24).

- **Q47** (2026-12-30): a thrown nugget rolls out like the original's ball, but **only teammates catch it**; an enemy knocks it away, and then nobody
  has it until it lies still. Built the same day.
- **Q46** (2026-12-30): **walls stop the laser** in Killer Wasp.

- **L69** (2026-12-31): how far an antiwarp reaches: as in Continuum, a circle, and on our radar. Built; `docs/DESIGN.md`, "How far an antiwarp reaches".
- **L68** (2026-12-31): "AntiWarp engaged by: NAME" over the game: yes. Built; `docs/DESIGN.md`, "Short messages over the game".
- **Q45** (2026-12-30): a pod lost in a gravity pit. Settled by itself: he wants no gravity pits in Killer Wasp.

- **Q51. Full energy to change arena** (asked and answered 2026-12-30): **no**: "we use our menu bar as well, and I want that to be
  seamless."

- **Q52. Picking the ship you already fly** (asked and answered 2026-12-30): **yes**, nothing happens, as in Continuum. Done.

- **Q50. Full energy to change ship or watch** (asked and answered 2026-12-30): **yes**, in every arena, as in Continuum. Done.

- **L2. King of the Hill** (crowns, 2026-12-30): **both**, its own mode and a "Crowns" switch in each arena. Built on the branch
  `legacy-mode-king-of-the-hill`; `docs/DESIGN.md`, "King of the Hill and crowns in any arena".

- **Q40, Q41. `?kick` while playing, words in macros** (2026-12-27): **yes** to both. Built the same day.

- **Q35, Q37, Q39. Backups, one official set of pilots, directories as equals** (2026-12-26 and 27): directories as equals, no
  official set, private groups allowed. Built 2026-12-27; `docs/DESIGN.md`.

- **L29. A zone behind a relay in the online list** (2026-12-25): **yes**, "Address players
  use" in Zone Host, any address or name, not one service's only. Built with step 2;
  `docs/DESIGN.md`, "Internet play".

- **Q32. Databases that split** (2026-12-26): **yes** ("I will trust you to implement all
  appropriate strategies"). Named spares take over by themselves; books that grew apart
  merge. Step 5; design in `docs/superpowers/specs/2026-12-25-internet-play-design.md`.
- **Q33. A zone owner who signs false results** (2026-12-26): **yes**, players' games
  confirm match results online, an exception from "comparing notes is for LAN only". LAN
  records and keys still never go online. Part 4c; same design.
- **Q31. What instead of the security chip?** (2026-12-24) Games compare notes: yes.
  Copies on friends' computers: yes, never online. No online time stamps, no key locked
  to a Windows account, no moving seal key. Built 2026-12-25.

- **Q30. `?stats`** (2026-12-24): **yes**, as in ASSS. Built for LAN beacons;
  `docs/DESIGN.md`, "Lasting scores in LAN games".
- **Q28. A zone that was edited** (2026-12-24): **its record goes on**, and returning
  players keep all their stats. Built.

- **Q27. Scores that come back** (2026-12-24): **yes**, as in Continuum, until the host
  resets the scores of that crate or beacon. Not built yet: in
  `docs/superpowers/specs/2026-12-24-lan-stats-design.md`, which waits for his approval.

- **Q29. Kills on bots in the lasting stats** (2026-12-24): **yes**, counted apart from
  kills on people. Built.

- **L17. `?set`, Arena settings and saving bots inside a LAN beacon** (2026-12-24):
  **not wanted**. The host locks his settings in when he builds the crate, and uses
  the bot sets live. Don't ask again.

- **F21, and F13's size limit** (2026-12-24): done with LAN downloads. Picture names
  may only point into their folder; a pack or crate may unpack to 256 MB at most.

- **Q23-Q25. Bombs, explosions and your portal on the radar** (2026-12-24): yes to
  all three. Built; `docs/DESIGN.md`, "Weapons on the radar".
- **Q26. Each zone's own radar scale** (2026-12-24): **no**. SVS's zoom everywhere,
  with the player's Radar zoom on top. Don't ask again.
- **Q22. Your team's decoys on the radar** (2026-12-24): yes, brown. Built.
- **Q21. Your team's flags on the radar** (2026-12-24): yes, they flash red and
  orange. Built.
- **Q20. Target bounty on the radar** (2026-12-24): yes. Built; `docs/DESIGN.md`,
  "Target bounty on the radar".
- **Q19. Flaggers on the radar** (2026-12-24): yes. Built; `docs/DESIGN.md`,
  "Flaggers on the radar".
- **Q17. Bounty for kills** and **Q18. wins and losses** (2026-12-24): yes, both
  as in Continuum. Built; `docs/DESIGN.md`, "Kill points".
- **Kill points** (2026-12-24): yes, as in Continuum, alone and in LAN games.
  Built; `docs/DESIGN.md`, "Kill points".
- **Q16. Lag limits online** (2026-12-23): yes, move a player with too much
  lag to spectator as the original does. Put off again on
  2026-12-24: see L19.

Move finished items here: number, date, answer. These looked open in old
notes but were already settled when this list was made; don't ask again:

- Should SVS bots use zero's SVS behaviour? No, leave them as they are.
- The Raptor Hangar font: it is the project's own and may ship.
- The spinning shield picture: leave it alone.
- NVIDIA recording in fullscreen: works.
- Bricks follow ASSS's BrickMode, and settings missing from a file are
  shown in the editor: approved and built.
- Old "<mode> - <map>" game modes: the owner knows he can delete them.
