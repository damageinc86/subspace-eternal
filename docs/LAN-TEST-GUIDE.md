# LAN test 4: scores that come back, and your own zones

For the owner: about ten minutes for the scores, twenty more for your own zones if
you haven't tested those yet. Two Windows computers on one network.

**New in this build:** points, wins and losses come back when a player returns, until
the host resets them. **From the last build:** your own zone crates, with your folders
and files, Base Duel and several arenas. **Not yet:** the full stats and records, and
the protections against changing them.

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
