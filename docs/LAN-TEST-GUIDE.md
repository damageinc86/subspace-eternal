# LAN test 1: two ships

For the owner: about ten minutes, two Windows computers on one network.

**In this build:** built-in zones only (SVS and Trench Wars), ships that see
each other fly, names, teams and chat. **Not yet:** hitting each other (your
shots show only on your own screen), greens, flags, bots, your own crates.
All doors stay open.

## Get ready

1. Download the zip and unpack it on **both** computers. Use the same download
   for both: different versions refuse each other.

## On the first computer (the host)

2. Start the game. Click **Deployment**, then **Deploy LAN beacon**, then
   **SVS**.
3. Type your player name and press **OK**, then **OK** on the note about
   Windows.
4. If Windows asks about the network, press **Allow access** (Windows 11:
   **Allow**). If it shows boxes for Private and Public networks, tick both.
   If the game vanished behind that window, click it on the
   taskbar.
5. The list of deployed beacons shows SVS and an address such as
   `192.168.1.20:7650`. Leave the game running.
6. Press Esc, click **Local VS.** at the bottom, then the **SVS** line. You're
   in.

## On the second computer

7. Start the game and click **Local VS.** SVS should appear within a few
   seconds, with the host's name. Click it and type a name.
8. If it doesn't appear, click **Enter an address...** and type the address
   from step 5.

## Try this

- Find each other (names are on the roster, dots on the radar) and fly side by
  side. Is the other ship smooth? Does it ever jump?
- Bounce off walls, change ship, press the spectate key and come back.
- Say something to each other. `'text` goes to your team only.
- Type `?lag` on both computers and note what it says.
- Open menus on one computer: the other must keep flying.
- On the host: Deployment, **Currently deployed LAN beacons**,
  **[Shutdown LAN beacon]**, Yes. The other computer should be back in the
  hangar with a message.

## If the second computer can't get in

On the host: Start menu, type **Allow an app through Windows Firewall**, open
it, press **Change settings**, find **subspace-eternal**, tick both **Private**
and **Public** beside it, press OK, and try again.

## Send back

What you saw, and the newest file from the `logs` folder of **both**
computers.
