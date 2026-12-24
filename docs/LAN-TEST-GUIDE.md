# LAN test 2: the whole game

For the owner: about twenty minutes, two Windows computers on one network.

**New in this build:** everything that happens in SVS and Trench Wars when you
play alone now happens between computers: hits and deaths, greens, doors,
bricks, mines, riding on teammates, flags, the Trench Wars rounds, and bots,
also the host's own bot sets. **Not yet:** your own crates, Base Duel, several
arenas, Arena settings, and moving players with too much lag to spectator.

## Get ready

1. Download the zip and unpack it on **both** computers. Use the same download
   for both: different versions refuse each other, last test's too.

## Get in

2. On the first computer (the host): **Deployment**, **Deploy LAN beacon**,
   then **SVS**.
3. If Windows asks about the network again (the game has a new file name),
   press **Allow access** (Windows 11: **Allow**), with both boxes ticked if
   it shows any.
4. Press Esc, click **Local VS.**, then the **SVS** line.
5. On the second computer: **Local VS.**, then the **SVS** line.

## Try this in SVS

You are on different teams.

- Shoot each other: bullets, bombs, mines, repels, bursts. Does a hit you see
  on your own ship feel fair? Does a kill show on both screens?
- Watch the roster: a kill gives the killer the other's bounty in points, the
  same on both screens.
- After a death: does the ship blow up, go away, and come back on the other
  screen?
- Take a green the other one sees. It should go away on both screens.
- Watch the doors together: open and closed at the same moment?
- Riding: type `=0` on both computers to be on one team. Collect greens until
  your bounty is 12, wait for full energy, choose the other player on the
  roster with Page Up / Page Down, and press **F7**. F7 again lets go.
- Press the spectate key and watch the other one play.

## Then Trench Wars

6. On the host: Esc to the hangar, **Deployment**, **Deploy LAN beacon**,
   **Trench Wars**. Both of you enter it through **Local VS.**
7. After 40 seconds the first round starts and sends everybody to the start.
   The clock at the top, the arrows beside it and "Round started!" should be
   the same on both computers.
8. Fly into the flag room and take the flag for your team.
9. Say `!help` to a bot in a private message.
10. If you can, let the second computer leave and come back in the middle of a
    round. The clock, flags and scores should be right at once.
11. Type `?lag` on both computers and note what it says.

## Bots, as the host

12. In a beacon you deployed: Esc, **Options**, **Settings**, then **Zone Admin** at
    the bottom of the list. Under **Bot settings** choose a kind of bot, for
    example **Zero bot solo**.
13. Choose a set with `<` and `>`, click **[Load]**, then **[Deploy]**. The bots
    should come in on both screens. Try **[Recall]**, and renaming a bot.
14. SVS takes six players and bots on a team; more wait until there is room.

## If the second computer can't get in

On the host: Start menu, type **Allow an app through Windows Firewall**, open
it, press **Change settings**, find **subspace-eternal**, tick both **Private**
and **Public** beside it, press OK, and try again.

## Send back

What you saw, and the newest file from the `logs` folder of **both**
computers. The host's file also holds what the beacon did.
