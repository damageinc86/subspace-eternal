# Internet play: directories as equals

**Idea by the owner, 2026-12-27; "proceed" the same day. This design waits for his yes.** It replaces "directories take
turns" (Q38) and most of `2026-12-26-keepers-design.md` (one keeper, backups, [Accept], [Hand over], 30 days).

## Why

- Nobody may have power over the pilots. A directory's owner starts it and sets technical things.
- Directories that know each other keep each other up to date, always and both ways, so losing one loses nothing.
- As in the original, a player lists several directories, sees the zones of all, and flies one pilot everywhere.
- Must work with one directory alone, and with a second that was there only once.

Goals: no main directory; no approval; one address typed on one side is enough; works behind a closed port.
Not goals: one world-wide order of everything; keeping private groups secret; stopping a changed program from existing.
It would be a failure if a directory could change a pilot, or if a pilot were lost by two groups joining.

## Approaches

1. **Taking turns** (one list, the right to write goes round): every directory must know who takes part and whether the
   others are there; with two, one that is gone stops the other; strangers in the round could stop everybody.
2. **A blockchain with voting**: strangers can put up any number of voters; needs many computers all the time.
3. **Every pilot his own story, directories swap stories** (chosen). What a pilot does is signed by himself already, so
   nobody has to be trusted to pass it on. There is no common order, so clashes need rules (below).

## The pilot's story

- A pilot is the chain of what he signed (`Signed`, each names the one before with `after`). No common book, no numbers,
  no signature of a keeper. The entries `Keep` and `Take` go.
- **Group mark** (today's book id): part of every signature, password and pilot. A pilot keeps the mark he was made with
  for ever. A directory knows several marks; for new pilots it uses one: its own, or, if it was pointed at another
  directory before it had pilots, that one's. So old pilots stay valid, and groups can join.
- With the story travel, each checked by itself: the **work** done for a new pilot; the **password data** (OPAQUE record and
  locked master key), now signed by the master key so that nobody can swap it; the mark's `passwords.key`.
  Password data from before pilot codes stays where it is, as now.
- **Waiting times** (7 days): every directory, zone and game counts from when *it* first saw the request, by its own clock.
  Who copies a pilot for the first time takes the middle one of the times the directories it reaches tell.

### Two different next steps after the same one

Only possible when he did things at two directories that couldn't reach each other, or if somebody has an old password.

1. A branch known here for 7 days is not replaced by one of the same or lower standing. (Else an old, stolen password
   could undo the change that made it useless.)
2. Otherwise the higher standing wins: recovery words, then password, then requests without a password.
3. Same standing: the branch signed on the computer that is longer on his list. For this, changes with the password are
   also signed by the computer they are made on.
4. Same computer: the smaller fingerprint.

What loses is kept in `lost.bin`. Should two directories stay with different branches, the pilot ends it with an entry
that names both ends, signed with both passwords (`Unite`); his game offers it. Longer always beats shorter if it goes
on from it, so nobody can sell an old state to a directory, zone or game that knows a newer one.

## Swapping

- A **link** is one connection, opened by whoever has the address; both use it in both directions. Lost: again after
  5 seconds, rising to 5 minutes. A new change goes to all links at once and is passed on once.
- On connecting and each 10 minutes: 256 fingerprints, one for each first byte of pilot ids; where they differ, the ids with
  their last fingerprints; then the stories that differ. A copy of 10,000 pilots that lacks nothing costs one message.
- Directories tell each other the addresses of others they reached themselves. Each keeps up to 8 links: typed ones first.
  Games and zones remember up to 8 as well, only for pilots; whose *zones* he sees the player chooses himself.
- Which build speaks what is said first; an unknown kind of entry is kept and passed on, not thrown away.

## Names

- For a new pilot the directory asks its links; free only if none of those that answer within 3 seconds has it or is just giving
  it out. Two at the same moment: the smaller pilot id. Without any link it decides alone.
- **Two pilots with one name** (groups join): **each directory and zone stays with the one it knew first.** The other keeps
  pilot, record, password and chats, but there he is shown as `Name~2` until he takes another name. His game tells him, and
  offers it. As most directories of the bigger group knew theirs first, it comes out as agreed with the owner ("who is
  known to more directories keeps the name").
  - *Changed from what he said yes to:* counting directories would let somebody start twenty of them to take a name.
- New entry `Rename`, with the password, only while the name clashes. The old name stays taken. (Free renaming is Q36.)
- **Names in bulk:** the work for a new pilot rises to about 20 seconds of a normal computer, once, while the game shows it.
  Everybody can check it, no directory judges another, and a joining group isn't held up. Pilots from before do the work the
  first time they are used with the new build; until then their directory keeps them, but others don't take them.

## Recovery by email

Today a directory's word is enough. With equals anybody could give that word, so:

- Turning it on, the pilot names the directories that may vouch (`Recovery` with their keys): the two he has known longest, or one if there is
  only one. His game sends the scrambled address to these alone; it is never swapped between directories.
- A new password by email needs the word of **both**. The 7 days, and [Stop this], stay.
- With only one directory it is as today: its owner could cheat, and the player has 7 days to stop it. The game says so, and
  offers a second one when it knows one and he types his password anyway.
- If a named directory is gone for ever, email recovery is too, until he turns it on again. The 12 words always work.

## Chats, whereabouts, time played

- A zone or game has its line to one directory, the first that answers; if it goes, to the next.
- Who is where, channel lines and letters for somebody at another directory go over the links, each once (by number).
- A letter for somebody who is away waits at the writer's directory and in the writer's game (as now). When he appears
  anywhere, it is sent. It isn't copied to all: that would show strangers who writes to whom.
- Time played: each directory signs what its zones reported; the total is the sum, at most 24 hours a day. A dishonest
  directory can puff up time played, nothing else. Records of matches come with 4c.

## What a directory's owner sees

Page **Pilots**: number of pilots; "Other directories": address, connected or not, "same pilots" or "catching up", time of the last
swap; [Add...] and [Remove] (for addresses he typed; others are marked "found"). Gone: main one, backup, [Accept],
[Not now], [Hand over], [Carry on without it...], codes, "Its address" for backups. A server without a window: `directories.txt`, one address
a line.

He can't refuse a directory that comes, and can't choose pilots. Limits on load per home stay.

## After a loss

- One directory gone: the others and all games and zones go on at once; nothing to click.
- All gone: whoever has a copy starts Directory Host with it. Every change in it proves itself, so nobody waits 30 days.
- No copy of a directory left: every game has all stories (as now), and Directory Host takes them from a game's folder. Each player's
  game brings back its own password data when it connects.

`official.txt` and the lock to one set of pilots go (Q37): private groups are allowed.

## From today's build

- An existing database becomes stories of its mark, on the first start; the old folder is kept as `pilots-before`.
- The friend's directory and copies of it have the same mark: they simply link. A copy keeps the address it copied from as its
  typed one.
- All programs need the new build. Directory Host first, then zones and games. No way back.

## What a dishonest directory still can do

Refuse service; hide news from those who know no other directory; know the emails given to it, scrambled; see who is
where; puff up time played. It can't fly a pilot, change him, take his name where he is known, or guess his password.

## Order of building

Each with tests; nothing is delivered before 1 to 7 work together.

1. Stories and their rules. Test: any order of arrival gives the same end; old passwords can't undo anything; groups join.
2. The directory on stories; old data taken over.
3. Links and swapping. Test: three directories, cut and joined at random, equal at the end.
4. Names: asking, clash, `Rename`, work.
5. Games and zones: any directory, the next if it is gone.
6. Chats, whereabouts, letters and time played over links.
7. Email by two.
8. Directory Host's page; the old backup things out; guide.
9. Real programs, independent review, build, his test.

Then kick and ban in Zone Host, squads (4b), records (4c).
