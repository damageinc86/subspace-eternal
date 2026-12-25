# LAN test 3: your own zones

For the owner: about twenty minutes, two Windows computers on one network.

**New in this build:** you can deploy your own zone crates. Whoever joins gets
your folders and files, exactly as you have them, and can open them in the
builders. Base Duel, zones with several arenas and your extended graphics work
between computers. **Not yet:** Arena settings and `?set` in a beacon, and
moving players with too much lag to spectator.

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
