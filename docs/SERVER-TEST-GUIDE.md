# Internet test 4: your zone on a server

For the owner. Part A takes about twenty minutes with your second computer. Part B is for the day
you rent a server; you don't need one now.

**What is new:**
- **[Create headless server version...]** in Zone Host (and in Directory Host): makes a folder that
  runs your zone on another computer, without a window.
- **[Connect to my server]** in Zone Host: control that zone from your PC as if it ran here.
- **Chosen pilots** (page Bots): only the pilots you name may change an arena's bots.

Everybody needs this build: older ones can't join. Your zone, bots, scores and pilots are kept.
**Unzip the whole download**, with its new folder "server files".

## Part A: with your second computer (Windows)

### Move the zone there

1. On your PC start **Zone Host** and choose your zone. If "Address players use" isn't empty, note it
   down.
2. Click **[Create headless server version...]**, then **[Windows]**. If the zone runs, it is shut
   down for that: it runs in one place at a time.
3. A folder opens. Copy all of it to the second computer (USB stick or shared folder).
4. On the second computer open the folder and double-click **start.cmd**. Windows may warn ("Windows
   protected your PC": **More info**, **Run anyway**) and asks for permission: **Yes**.
5. It ends with "It runs, and starts by itself with this computer." There is no window of the zone;
   that is right. The file `status.txt` says how it is.
6. You need that computer's address in your home: press the Windows key there, type `cmd`, Enter,
   type `ipconfig`, Enter. It is behind "IPv4 Address", for example 192.168.1.23.

### Control it from your PC

7. In Zone Host your zone now says "This zone lives on a server". Click **[Change]** behind "The
   server's address", type the address, Enter, and click **[Connect to my server]**.
8. Try what you like: **Bots** (add some, **[Keep as starting bots]**), **Players**, **Log**.
9. Change the zone's name, then **[Start it again]**. After a few seconds you are connected again.
10. In the game join the zone (Local VS., "Enter an address...": the second computer's address).
11. Close Zone Host. The zone runs on. Start Zone Host again: it is under "Zones on your server".
12. Restart the second computer. After a minute or two connect again: it started by itself.

### Bring it home

13. Connected, click **[Bring this zone home...]**, **[Yes]**. After a few seconds it is on your PC
    again, with everything that happened there. The second computer doesn't run it any more.
14. If you noted an "Address players use" in step 1, look whether it is right again.
15. On the second computer double-click **stop.cmd** and delete the folder.

**Tell me:** did each step do what it says? Where did you have to think?

### Chosen pilots, if you like

Your directory needs its pilot database (as in the last test). Zone Host, **Bots**, "Who may change
the bots while playing": **[Change]** until it says "Chosen pilots", **[Choose a pilot...]**, type a
pilot's name. He can add the sets marked x; others can't, also not a guest with the same name.

## Part B: a rented server (later)

**What to rent:** a "VPS" with **Ubuntu** Linux on an ordinary processor (x86, not ARM). The smallest
one, with 1 GB of memory, is enough for a start; take one near most of your players. You get an
address (such as 203.0.113.7), the name `root` and a password.

1. Zone Host: **[Create headless server version...]**, **[Linux]**.
2. Install **WinSCP** (winscp.net, free). Start it: "File protocol" SFTP, "Host name" the address,
   user `root` and the password. **Login**.
3. Left is your PC, right the server. Drag the folder from left to right.
4. On your PC press the Windows key, type `cmd`, Enter. Type `ssh root@` and the address, Enter. The
   first time answer `yes`. Type the password: nothing shows while you type.
5. Type `cd ` and the folder's name (for example `cd warzone-night-linux`), Enter.
   Then `sh start.sh`, Enter. It ends with "It runs, and starts by itself with this computer."
6. Zone Host: type the server's address, **[Connect to my server]**. If that doesn't work, look on the
   provider's website for a firewall and let your zone's port (usually 7650), kind **UDP**, through.
7. "Address players use" must be empty. In your directory the zone now shows the server's address, so
   nobody sees yours.

**A directory on a server** goes the same way from Directory Host. Its address is then the server's
address. There is no window for it from afar yet: to change its settings, change them in Directory
Host, make the folder again and copy it over the old one. The pilots on the server stay.

## Good to know

- **A newer version of the game:** connect; if the versions don't fit, Zone Host says so. Make the
  folder again, stop the zone there (`stop.cmd`, or `sh stop.sh`), copy the new folder over the old
  one, start it. Records, settings and bots there stay.
- **Never delete the folder "data"** on the server: that is your zone.
- **Give the folder to nobody.** It holds your zone's key. The key that lets you control the zone
  isn't in it: that one stays on your PC, in `%APPDATA%\Subspace Eternal`. Without that folder you
  can't control the server, so copy it to another disk now and then.
- **After [Shut down this zone]** it stays off until that computer restarts or you run the start file
  there.
- **If something goes wrong:** send me `status.txt` and the newest file in `logs`, both in the folder
  on the server, and Zone Host's own newest log.
