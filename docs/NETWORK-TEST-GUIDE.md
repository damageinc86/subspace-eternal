# Internet test 10: one network of directories (step 1 of 5)

About ten minutes, with two directories. **Everybody needs this build:** directories first, then Zone Host, then the games.

**What is new**
- All directories belong to a **network** with a name like `3FA9-12C4`, and stand in a **line**, in the order they came.
- **Safety**: everybody sees whether anything could be lost: "2 directories, all the same", or in red "only 1 directory!".
- Two networks never get mixed up without somebody noticing.
- For now every network is a **test network**: you two can throw it away and begin anew, as often as you like.

## Update

1. Directory Host: put the new files over the old ones, start it. The Linux directory: `sh stop.sh`, unpack the new file over the folder,
   `sh start.sh`. Pilots stay.
2. Each directory that has pilots and points to no other one begins a test network by itself. Two that aren't linked yet are in two
   networks now: you see it at once.

## Look

3. **Directory Host**, page **Pilots**: *Network*, *Safety* and the line. On Linux: `cat status.txt`.
4. **The game**: **Zones**, **Directories...**: under each directory stands its network and its safety. If one belongs to another network
   than the first, it says ANOTHER ONE.

## Make one of two

5. Decide which directory stays. On the *other* one: Directory Host, **Pilots**, **[Add another directory...]**, type the address of the one that stays.
   Choose **[Put them together]** or **[Put those here aside]**. On Linux, in its folder:
   `echo "ADDRESS" > data/directory/directories.txt`
6. After a few seconds both show the same network, "2 directories, all the same", and the same line. If it says the directory belongs to another
   network and can't: it isn't alone in its own. Throw that one away first (step 9), then point it.

## Switch one off

7. Shut one of them down. The other says in red "only 1 of 2 directories is there!" (at once, or within 6 minutes if they don't talk directly).
8. Start it again: "all the same", and each has its old place in the line.

## Throw it away

9. **[Throw it away...]** beside *Network*. On Linux: `echo "new test network" > data/directory/directories.txt`. The pilots go into a folder
   `pilots-old-1`, and a new, empty network begins. Do it on every directory, then point them to one again.
10. Start your game: your own pilot is there again by itself.

**Not in this step yet:** the next in line taking over, signed fingerprints, pilot codes for everybody, locked squad chat.

If something is off, send me the newest file from the folder `logs` of each program that was running.
