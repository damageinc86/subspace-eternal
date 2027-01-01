# Internet test 1: your zone on Zone Host

For the owner: about twenty minutes. Two Windows computers. Part A stays inside your
home; part B lets somebody in from the internet.

**What is new:** a second program, **Zone Host** (`subspace-eternal-zone-host.exe`), lies
beside the game. The game makes a **public beacon file** of a zone; Zone Host serves it.
There is no list of zones and there are no accounts yet: players type your address. Those
come with the next step, Directory Host.

## Get ready

1. Download the zip and unpack it on **both** computers. Use the same download for both:
   different versions refuse each other.
2. On the computer that will host, copy these folders over from your old game folder, as
   far as you have them: `arenas`, `bots`, `conf`, `crates`, `extended graphics`,
   `library`, `maps`.

## Part A: at home

### Make the beacon file

3. Start the **game**. In the hangar click **Deployment**, then **Export beacon**, and
   click a zone. Best is a crate with several arenas.
4. If you have made bot sets of your own, it asks which of them go in. Then export. The file
   is now in the folder `public beacons`, beside the game.

### Start the zone

5. Start **Zone Host**. (If "Windows protected your PC" appears: **More info**, **Run
   anyway**.) Your beacon is in its list. Click it.
6. Click **[Change]** behind "Zone name" and "Description", type, and press Enter.
7. Click **[Start hosting on this computer]**. Windows may ask about the network: tick
   both boxes and press **Allow access**.
8. The page now says ONLINE and shows three addresses.

### Join it

9. In the game: **Zones**, **Add Zone...** beside Online Zones, **Enter a zone's address...**, and type `127.0.0.1:7650`. On the
   second computer type the address behind "In your home".
10. The second computer is asked whether it wants the zone's files. Click **[Download]**.

### Make yourself an owner

11. In Zone Host click **Players**, and **[Make owner]** beside your name.
12. Back in the game you now have **Zone Admin** (press Esc), with the bots, as in a LAN
    beacon you host. This stays so next time, on this computer.

### Bots, live

13. In Zone Host click **Bots**, choose an arena, and **[Add]** beside a bot set. The bots
    come in while people play.
14. Under "Who may change the bots while playing" click **[Change]**, so that it says
    **Everyone**. The other player now has a button **Change bots** at the top right (or he
    types `?bot`). He can add only the sets marked `[x]`, up to the number you allow.
15. **[Keep as starting bots]**: the arena starts with these bots from now on. **[Back to
    starting bots]**: undo what was changed. **[Save into beacon file]**: puts them into
    the file itself, for whoever you give it to.

### Close and come back

16. Close Zone Host with people inside. It asks first; the players read "This zone was shut
    down."
17. Start Zone Host again, load the same zone and start it. The name, the bots, the owner
    and everybody's scores are as they were.

## Part B: from the internet

Your router keeps strangers out. You must tell it to let one "port" through.

1. In Zone Host, on the Zone page, note the address behind "In your home", for example
   `192.168.1.20:7650`. The part before the colon is this computer; 7650 is the port.
2. Open your router's page in a web browser. Its address is usually on a sticker on the
   router, often `192.168.1.1` or `192.168.0.1`. The password is on the sticker too.
3. Look for **Port forwarding**. Some routers call it "Virtual server", "NAT" or
   "Applications and gaming".
4. Add a rule: outside port **7650**, inside port **7650**, protocol **UDP**, to the
   address from step 1. Save it.
5. Search the web for "what is my IP". The number shown is your internet address.
6. Give a friend that address with `:7650` behind it, for example `203.0.113.7:7650`. He
   needs the same download, and types it at **Zones**, **Add Zone...** beside Online Zones, **Enter a zone's address...**.

**No friend at hand?** Take the second computer off your Wi-Fi and connect it through
your phone's hotspot. Then it comes in from outside, too.

**It doesn't work?** Some providers share one internet address among many homes; then no
port can be opened. Tell me what the router calls its "WAN" or "Internet" address: if it
begins with `100.`, `10.` or `192.168.`, that is the reason. A rented computer (VPS) or a
later step solves it.

**Safety:** whoever has your internet address can tell roughly where you live, so give it
only to people you trust. When you are done testing, delete the rule in the router again.

## What to tell me

- Does flying against somebody from outside feel right? Which ping does he have (`?lag`)?
- What in Zone Host was unclear, or not where you looked for it?
- If something went wrong: the newest file in the `logs` folder, from **both** computers.
  Zone Host's begins with `zone-host-`.
