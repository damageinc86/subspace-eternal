# One network of directories that keep each other in check

Brainstormed with the owner on 2026-12-28, approved by him the same evening ("I say yes to the plan"). It changes
`2026-12-27-equal-directories-design.md` (all equal, any number of separate groups) into one
network with one leader and automatic backups.

## Why

The pilot database must survive negligence, a corrupt operator and catastrophe, as the billing
server of today's community would not. The community is, in the owner's words, power hungry and
toxic: nothing may depend on votes, on anybody's goodwill or on who is friends with whom. The lead
is a chore for the good of all, and losing it costs nobody anything.

Not wanted: votes of owners; other websites (Discord etc.); player-to-player storage; zone hosts
as helpers (Zone Host only hosts zones).

## Agreed

1. **One leads, all others back it up** and each other. The first one is the genesis. A new
   directory points to an existing one, copies all, stays the same. No waiting period.
2. **The program has no way to start a separate network**, but for a hidden switch for tests. The
   game has the network's identity built in and takes only directories that prove they belong to
   it. Somebody who changes the program can make his own network, but only reaches players who
   type his address.
3. **The next in line stands in** when the leader is gone for about 15 minutes, and **leads for good
   after 7 days** (owner, 2026-12-29: 15 minutes could be a power cut). The line is the order of
   joining, signed and known to all (not uptime: that can be faked).
4. **Who comes back within 7 days leads again at once.** Later he goes to the end of the line, the
   genesis too. Who is caught cheating loses his place at once.
5. **Backups serve players all the time**: passwords, letters, who is where. They pass on what
   changes something. While nobody leads, only new pilots and new names wait.
6. **Signed fingerprints, every minute.** The leader signs a short sum of all it has, each naming
   the one before. The others and the games compare. Two that contradict each other are the proof
   of cheating: that directory is dropped, by every program for itself.
7. **Ignoring counts as being gone.** A backup that passed on a valid, signed request which isn't
   in the leader's sums ten minutes later treats the leader as silent.
8. **A name is final once a backup has it too**, normally within seconds. No week of waiting.
9. **Every pilot has a pilot code**; older ones get one at the next password change or entry. All
   backups must have the locked keys, or none could take over; with the code they are of no use to
   their owners.
10. **No owner of a directory reads any chat.** Private messages are locked already. Squad chat gets
    a key only members have, a new one whenever somebody leaves or is kicked. Channels are locked
    with their name.
11. **Everybody sees how it is**: "4 directories, all the same", in red "Only 1 directory left!".
12. As built: pilots sign their own changes; passwords, codes and words stay with the player; a game
    keeps only its own pilots; kicks and bans belong to the zones.

## Proposed here, to be looked at

- **No false alarm by a single one.** A directory that says "the leader is gone" could mean that it
  is cut off itself, or lie. A program follows a new leader only if it can't reach the old one
  either, or if the next *two* in the line both sign that it was gone (with two directories in all:
  the one next in line). Whoever starts ten directories is at the end of the line: they count for
  nothing here.
- **The network was split** and both halves had a leader: the older place in the line keeps the names
  given meanwhile. The other pilot of that name keeps everything and picks another name.
- **Limits:** one directory for each internet address, 50 in all. Away for 30 days: off the list.
- **Each keeps dated copies** of its own (seven days, four weeks) against a fault in our own program.
  No message can make a directory delete pilots.

## What it can't do

- All directories lost at once: zones still know who everybody is, each game has its own pilot; both
  bring that to a new one. The network's identity must then come from a kept copy, or a new build.
- Fewer than two directories is no safety; three run by different people in different places is good.
- An owner still sees who writes to whom, and when. He can join a channel whose name he knows.
- Whoever publishes the program sets its rules. Against that: the code is public, and no directory is
  made to update.

## While we test (owner, 2026-12-28)

He and his friend need full power over the network to find out how it should work: begin one, throw it away, make
any directory the leader, shorter waiting times. All of that exists for *test networks* only. What a network is stands
in its first signature (`accounts::network`), so a real one can never be turned into a test, nor get these buttons.

## In which order

Each step is a build of its own that the owner tests. Pilots, squads and records are kept.

1. (Built 2026-12-28.) One network: its identity, "point to an existing one" first, the line, the health light.
2. (Built 2026-12-29.) Leading, passing on, taking over, going to the end of the line; names final at once.
   As built: each says every 10 to 60 seconds that it is there and whom it follows. Everybody decides for himself:
   another leader counts only if the old one can't be heard either, or follows, too; who was alone or off meanwhile
   gives way; if both halves of a split had one, the one that stood before stays. "The next two sign" wasn't needed for
   that. A leader that was just started gives out no names until it met another one (or its waiting time is over).
   Away for 30 days: off the list.
   Changed 2026-12-29: standing in changes nothing in the line, so nobody can win a place by it. To lead for good needs
   7 days without a sign of life of the leader, of which the next one listened for some hours at least itself. Directories vouch
   to each other that they heard him (`far::Body::Heard`, `life.bin`), so whoever was cut off himself, or lies, is
   not followed: the takeover is held against those signs, with the times that were in force then (`Cluster::is_better`).
3. (Built 2026-12-29.) Signed fingerprints, proof of cheating, dropping; dated copies.
   As built (`desk::watch`): only who leads signs sums. Two that contradict each other are flooded, and every directory
   drops that key; with a new key it may come back at the end of the line. Who leads but leaves out for 10 minutes what
   others brought, or doesn't answer about names, counts as gone for a day (nobody else is blamed meanwhile: then the
   fault may be ours). Games don't compare the sums yet (L47).
4. (Built 2026-12-29.) A pilot code for everybody: an older pilot gets one when he enters on another computer, changes
   his password, or presses [Get one...].
5. (Built 2026-12-29.) Squad chat and channels locked. As built: every line to a squad has a key of its own, given to the computers of
   the members that are online, so there is no key to be renewed. Channels are locked by the game, not by the directory any more.

## Open

- Which directory becomes the real genesis, and when (until then: test networks).
