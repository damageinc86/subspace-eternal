# Killer Wasp: try it with friends, or alone

**Everybody needs this same download.** Older builds can't join it, and it can't join zones that run an older build (network version 23).
**Your directory server and Zone Host programs need the new download too**, or they refuse the longer records.

## With friends

1. Unzip the download into a new folder on every computer and start `subspace-eternal.exe`.
2. **You (the host):** in the hangar click **Deployment**, then **Deploy LAN beacon**, then **Killer Wasp**.
3. Press **Esc**, click **Local VS.**, click your zone's line and enter it.
4. **Friends in your house:** **Local VS.**, then the zone's line. **Friends elsewhere:** as with every other zone of yours: export the
   beacon and run it in Zone Host (`ZONE-HOST-TEST-GUIDE.md`), or list it online; they join from there.
5. Ten bots come in, one every three seconds. When a friend comes before the match, a bot makes room for him; when he leaves, one comes back. Without bots:
   Zone Admin, Bots, **Recall all**.
6. Anybody types `.startkw`. The role window opens on every screen; each clicks a role. (Clicking a role of the other team moves you there.)
7. Play. After the match the stats show for five seconds; the button **Stats for last match** (left of the energy bar) opens them any time, with
   the tabs Last match, This match and Last round, each with five pages: Overview, Victories, Fights, Pods and stations, Roles and freighter.
   **Click a pilot** for everything about him, beside his team and the enemy. **Records** keeps it all: click a match, then a pilot in it. `?stats` tells your sums.

**Coming into a match that is on:** he watches first. He types `.join` (or presses F11), and the window shows who is a person ("taken") and who is a bot. He
clicks a bot: the bot is gone and he is in the hive **at once**, as a worker, or as the queen just outside her first pod. Clicking outside the window closes it.

Worth trying: two queens dash at each other; one dashes into the other's shield; a friend joins in the middle of a round; the queen's player
leaves in the middle of a round (another one must take over); throw a pod to a friend; block a friend at the freighter.

To make a zone of your own with it: Arena builder, game mode **Killer Wasp** (it brings its map and settings along), save the arena pack, then put it
into a zone as usual.

## Alone, in the Game mode builder

1. Unzip the download into a new folder and start `subspace-eternal.exe`.
2. **Engineering > Game mode builder**.
3. Game modes: click **Killer Wasp**. Settings folders: **Built-in**, then **Killer Wasp**. Map folders: **Built-in**, then **killer-wasp**.
4. The scan shows what it found on the map. Click **[ Yes ]** to fly it.
5. In the window on the left, under **Bots**: click **Skill** for Easy, Normal or Hard, then **[ Add bots ]**. (Without bots you are alone, to try things.)
6. Type `.startkw` and press Enter. The window with the roles opens: click one, for example a Worker of Orange.
7. As soon as you have picked, the bots take the other places. If you want to be queen, click her place before a bot has it. Guitar, sword clang, the window fades. You are in your hive, the doors are closed. After 10 seconds they open.

## What to do in the round

| Do this | You should see |
|---|---|
| Worker: hold **Shift** (afterburner) while thrusting | You turn much tighter; your top speed stays the same and no energy is used |
| Worker: fly over a yellow pod | You hold it in front of your nose |
| Fly with it into one of the outlined squares in your hive (an enemy's square takes it too, but it counts for them) | The square is full, `Cargo 01/12` on top |
| Worker with a pod: press **Ctrl** | You throw it: it rolls out and bounces off walls. If it lands in one of the enemy's empty squares, it counts for them |
| Throw it at a teammate (`.kw friend`) | A worker with free hands catches it and flies on with it |
| Throw it at an enemy (`.kw enemy`) | It bounces off him and goes dim. Nobody can take it until it lies still, then any worker of either team can |
| Fly through the brown molasses | You slow down |
| Worker: fly into the orange ring at the freighter | You are locked in and push it towards your finish line |
| Press **Ctrl** there | You are let go; nothing is fired |
| Queen, before the round | The first of the three pods over your hive lights up; it opens a few seconds before the hive's doors do, and you fly out |
| Queen: die | After your explosion your screen waits at the next pod; it opens when your time is up |
| Queen: touch a station | It turns your colour |
| Queen: **Ctrl** | The deadly dash, then 0.3 seconds of pause. If the dash kills somebody, there is no pause: she can dash again at once |
| Worker with a pod: fly into the middle of your station | It shuts round you. Tap **left** or **right** at once for the power on that side (**Ctrl** settles it); its sign blazes, it opens, and you come out changed |

Three ways to win a round: fill 12 bays, freighter over your line (about 45 seconds of pushing), or kill the enemy queen three times. Three rounds win.

## Words that save time when you are alone

Type them during a round:

| Word | What it does |
|---|---|
| `.kw queen` / `.kw worker` | You are the queen / a worker at once |
| `.kw sword`, `.kw mace`, `.kw laser`, `.kw speed`, `.kw shield` | You have it at once |
| `.kw claim` | All stations are yours |
| `.kw pod` | You carry a pod |
| `.kw enemy`, `.kw friend` | An enemy worker, or one of your team, stands in front of you |
| `.kw block` | He docks at the freighter. Dock first yourself, then type it: he heats up and explodes after 4.6 seconds |
| `.kw clear` | He is gone |
| `.kw die` | You die at once: as queen, to see your next pod |

**To see the blocker saved:** you can't shoot yourself while you push. Dock, type `.kw block`, and press **F11** (spectate) while he is red: he cools
down and pushes. (When nobody flies for 10 seconds, the match ends by itself; F11 again brings you back.)

## Your own map

Paint it in DCME, with these regions (capital letters, spaces and `_` don't matter): `freighter track` (a line of tiles, without gaps),
`freq0 finish line`, `freq1 finish line`, `freq0 base`, `freq1 base`, `freq0_cb_01` ... , `freq1_cb_01` ... (4 to 20 each), `cargo field 1` ...,
`station 1 laser & mace`, `station 2 mace & sword` ... Close the hive's openings with **door tiles** (162 to 169 in the tileset): the mode opens and closes them.
Every area may have any size and shape; the game's pictures follow it. Only a station has one size: one rectangle,
8 wide and 4 high (lying; the first name is the left side) or 4 wide and 8 high (standing; the first name is the upper side). Names: `laser`, `mace`, `sword`,
`speed`, `shield`. Give every station its own number and region. Two halves (`station 1 laser` + `station 1 mace`) still work. Around the track leave room for the freighter, 5 tiles wide and 20 long with its docks.
An angled track is tiles placed corner to corner: one across and one up (or down) each time gives 45 degrees. Other slopes mix straight and corner steps.
Put the map in a folder inside `maps`, choose it in the Game mode builder: what is missing is listed in red.

## Numbers you can change

Save the mode in the Game mode builder (**Save mode as...**), then open its file in the folder `library\modes` next to the game with Notepad:

- `dashes in a row = 1`, `dash pause = 0`, `dash rest = 30` (hundredths of a second), `dash again after a kill = 1` (0: never, as in Killer Queen Black)
- `molasses speed = 35` (percent of the top speed)
- `laser through walls = 0` (1: it crosses the whole map)

In your own map, regions called `molasses 1`, `molasses 2` ... are molasses.

## Something odd?

Send me the newest file from the `logs` folder: every dock, pod, upgrade and round is in it.
