# LAN test 9: small records, your own copies, and records that come back

For the owner: about twenty minutes. Two Windows computers on one network. The rest of
the guide is from the last builds, for what you haven't tested yet.

**New in this build:** every match can be counted again from what happened in it;
impossible numbers are marked **ODD**; the players' games tell each other how far each
host's record goes; and every player's game keeps a copy of the record, which he can
look at in his hangar and from which a lost one can be put back. What happens is written
down and signed every ten seconds, and at once when somebody leaves.

**New since test 8:** when you leave, and when the beacon closes, the records shrink to
the results: everybody's totals and the final table of every match. The files stay small.
Matches from test 8 that somebody signed keep their story; that is meant to be so.

## Get ready

1. Download the zip and unpack it on **both** computers. Use the same download
   for both: different versions refuse each other.
2. On the host, bring your own things into the new folder. From your old game
   folder copy these folders, as far as you have them: `arenas`, `conf`,
   `crates`, `extended graphics`, `library`, `maps`.
   Leave the second computer's folder as it is, empty of zones.

## Deploy your zone

3. On the host: **Deployment**, **Deploy LAN beacon**. Your crates are at the
   top of the list. Click one, best one with a Base Duel arena.
4. Press Esc, click **Local VS.**, and enter it yourself.
5. On the second computer: **Local VS.**, then the zone's line. You see
   "Downloading zone" for a moment, or not at all when it is quick.

## Look at your own copy

- With both players inside, open **Records** on the second computer. Click any pilot: you
  see his history in this beacon. With several arenas, **[Arena: all]** steps through them.
  Kill somebody: the numbers change within about a second.
- Kill the host once more and leave to the hangar at once. On the second computer open
  **Data Terminal**, **Pilot records**. There is a line with the zone and "your copy from
  Dave" (the host's name). Click it: everything up to that last kill is there, for every
  player, also when the host's computer is off.

## The details go, the results stay

- In the beacon, after a match, open **Records**, **[Matches]** and click it. Under the
  table stands what happened, one by one.
- Leave, and look at the same match in the hangar (**Pilot records**, your copy). The table
  is the same; instead of the story it says that this is shown only until the session ends.
- Shut the beacon down and deploy the zone again. Scores, matches and the "Signed" column
  are as they were, and nobody sees a line that begins with "Records:".

## Lose the records and get them back

You need two players inside, and at least one finished match.

- Shut the beacon down and close the game on the host. Press the Windows key and R
  together, type `%APPDATA%\Subspace Eternal` and press Enter. Move the folder
  `scores` to your desktop, so it is gone from there.
- Start the game, deploy the same zone, and let the **second computer** join. He is told
  that the old record is gone. After about five seconds the host sees a new line under
  **Deployment**, **Currently deployed LAN beacons**: "... has 1 lost match", with
  **[Put back records]**. Click it, read the question, click **[Yes]**.
- A window says that the copy is here. Shut the beacon down and deploy the zone again.
  The old scores and matches are back, for both of you.
- The second player is told once that the host put a copy back. That is as it should be.

## Try to cheat

You need two players inside, and one whole match: a Base Duel, a turf round or a flag
game. (In other zones both leave once: the visit is the match.)

- Type `?records`, click **[Matches]**. The column **Signed** should say **all**. Click
  the match: it says who signed it. A match you play alone as the host says **-**.
- Click **[Check]**: your computer checks the whole record. It should say "Everything is
  as it was written."
- Now cheat. Shut the beacon down and close the game on the host. Press the Windows key
  and R together, type `%APPDATA%\Subspace Eternal\scores` and press Enter. Copy the
  whole folder somewhere safe first. Open the newest file that ends in `.chain` with
  Notepad, find `kills=` or `kills-bots=`, change the number behind it, and save.
- Start the game, deploy the zone, go in with both. The host is told on deploying. The
  other player is told in the chat within about five seconds, and the match says
  **ALTERED**.
- Shut down, close the game, and put your safe copy back. Then play another match, shut
  down, and put that older copy back once more: the other player is told that something
  is missing.
- In normal play (no cheating, nothing lost or put back) nobody should ever see a line
  that begins with "Records:". If you do,
  please send me both logs: that is what I most need to know.

## The records

Do this in any zone with bots, once both of you are inside:

- Kill each other a few times, and some bots. Type `?records`, or click **Records** at
  the top, under **Game mode details**. It brings itself up to date every few seconds.
- Kills on people and kills on bots should stand in separate columns.
- Click a pilot: weapons, ships, flags, games, whom he beat most. **[Back]** or Esc.
- Click **[Matches]**, then a match. A Base Duel, a turf round or a flag game stands
  there when it is over. In other zones one visit stands there when everybody has left.
- **[This season]** and **[All time]**: after **[Reset scores]** (see below) this season
  is empty, and all time still has everything.
- Type `?stats`: your stats in the chat. `?stats forever` and `?stats game` for the
  other periods. For somebody else, tick him in the list of players and type `/?stats`,
  or type `:his name:?stats`. Esc shows more lines of the chat.
- Type `?scorereset`, then `?stats`: begun anew. `?stats forever` still has it all.
- Shut the beacon down. In the hangar: **Data Terminal**, **Pilot records**, then the
  zone. Only zones hosted on that computer are there.

## Scores come back

Do this in any zone, once both of you are inside:

- Kill each other a few times. Note both players' points (F2 shows wins and losses).
- The second computer leaves to the hangar and comes back: same score.
- On the host: shut the beacon down, close the game, start it again, deploy the same
  zone, and both go in: same scores.
- Change something in the zone (a setting, the map, a picture), save, deploy again:
  same scores.
- On the host: **Deployment**, **Currently deployed LAN beacons**, **[Reset scores]**,
  **Yes**. Both should be told, and everybody starts at nothing.
- Without a beacon: **Storage Depot**, **Reset zone scores**.

## Check the files

6. The chat on the second computer says how many files came.
7. Look into the game folder on the second computer. It should have the same
   `arenas`, `conf`, `crates`, `extended graphics`, `library` and `maps` as the
   host, for this zone.
8. On the second computer go to the hangar and open the arena in the **Arena
   builder**, and look at its settings and game mode. The zone is in **Storage
   Depot**, not on Local Zones.

## Play it

9. In a Base Duel arena: one player on freq 0, one on freq 1 (`=0`, `=1`), then
   type `.startbd` on either computer. Countdown, base number, score and clock
   should be the same on both. Win a round by touching the other's warp-in
   tile, and one by a kill. After the match compare the stats window.
10. With several arenas: open **Arenas** in the menu, or type `?go` and an
    arena's name. The list shows how many are in each.
11. Bring in your bots: **Options**, **Zone Admin**, as in the last test.

## Your own files stay yours

12. On the second computer, change something in one of the files that came, for
    example a setting in the zone's `.conf`, and save it.
13. On the host, shut the beacon down, change the same file differently, save it,
    and deploy the zone again.
14. Join again from the second computer. Its own file must be as you left it. The
    host's new one is beside it, in a folder with the host's name, such as
    `conf\pub (Dave)`. The chat says so.

## If the second computer can't get in

On the host: Start menu, type **Allow an app through Windows Firewall**, open
it, press **Change settings**, find **subspace-eternal**, tick both **Private**
and **Public** beside it, press OK, and try again.

## Send back

What you saw, and the newest file from the `logs` folder of **both**
computers. The host's file also holds what the beacon did.
