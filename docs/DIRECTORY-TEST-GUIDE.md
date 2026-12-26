# Internet test 2: your own directory, and zones that show up in the game

For the owner: about fifteen minutes. Part A needs one computer; a second one is better.

**What is new:**
- A third program, **Directory Host** (`subspace-eternal-directory-host.exe`), lies beside the
  game and Zone Host. It is the list of zones.
- **Zone Host** can put your zone into directories.
- **The game** has **Online Zones**: in the hangar's **Zones** list, below your own zones.

There are no pilot accounts yet; players still choose a name themselves. That is the next part.

## Get ready

1. Download the zip and unpack it. Use the same download for all computers.
2. Copy your folder `public beacons` over from the last test, or export a beacon again (hangar,
   **Deployment**, **Export beacon**).
3. In the new Zone Host your zone is under "Zones you hosted before": settings, bots and scores
   are kept.

## Part A: at home

### Start the directory

4. Start **Directory Host**. Click **[Change]** behind "Directory's name", type a name for it,
   press Enter.
5. Click **[Start the directory]**. Windows may ask about the network: tick both boxes and press
   **Allow access**.
6. It says ONLINE, and shows its address: on this computer it is `127.0.0.1`, in your home
   something like `192.168.1.20`.

### Put your zone in it

7. Start **Zone Host**, load your zone and start it.
8. Under "Directories" click **[Add a directory...]**, type `127.0.0.1` (or the home address, if
   the directory runs on another computer) and press Enter. After a moment it says **LISTED**.
9. In Directory Host, the page **Zones** shows it too.

### Find it in the game

10. In the hangar click **Zones**, then the line **Online Zones   Directories...**. A window opens.
11. Click **Add a directory...**, type the same address and press Enter. Your zone appears with
    its players, the distance in milliseconds and its description. Click it to join.
    From now on it also stands in the **Zones** list itself, under "Online Zones", with ping and
    players: double-click it there.
12. On the second computer do the same with the "In your home" address. You only do this once:
    the game remembers the directory.

### Try this

- Change the zone's bots or let somebody join: the number of players follows within seconds.
- In Directory Host, **Zones**, press **[Hide]** beside the zone: it goes from the list, but whoever
  is inside plays on.
- Shut the zone down: it goes from the list at once. Close Directory Host: the game says "no
  answer", and people in the zone play on.

## Part B: from the internet

Two ports must be open on your router now, both of kind **UDP**: **7700** for the directory and
**7650** for the zone. [How?] in each program tells the steps. Then give a friend your internet
address; he types it at **Add a directory...**, without a port.

## Part C: with playit.gg (your address stays hidden from players)

1. Make a tunnel for the **zone**: Custom UDP, local address `127.0.0.1`, local port `7650`.
2. Before you add a directory on the internet: in Zone Host, behind "Address players use", click
   **[Change]** and type the address playit gives you, with its number after the colon. Press
   Enter. (A directory you add before that lists your home's address until then.)
3. The directory tests it, and lists only that address. If playit isn't running it says "not
   listed" and why; your real address is never listed instead.

A second tunnel for the directory (local port `7700`) hides that address as well. Then friends type
the directory's playit address with its number. In Directory Host set "Behind a relay" to yes. Then
every zone in this directory needs an "Address players use", also your own.

## What to tell me

- Did the zone show up everywhere, and could you join from the list?
- If you tried playit: did it say LISTED, and what does `?lag` say in the game?
- If something went wrong: the newest files in the `logs` folder. They begin with
  `directory-host-`, `zone-host-` and `session-`.
