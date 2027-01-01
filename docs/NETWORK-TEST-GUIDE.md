# Internet test 10: one network of directories (all 5 steps)

About 25 minutes, with two directories and your friend. **Everybody needs this build:** directories first, then Zone Host, then the games.
Older builds and this one don't understand each other.

**What is new**
- All directories belong to a **network** with a name like `3FA9-12C4`, and stand in a **line**, in the order they came.
- **The first one leads:** it gives out new names. When it is gone, the next one **stands in** after 15 minutes. If it is
  back within **7 days**, it leads again; else the next one leads for good, and it comes back at the end of the line.
- **Safety**: everybody sees whether anything could be lost: "2 directories, all the same", or in red "only 1 directory!".
- Who leads is **watched by all others**. If it says two different things, or leaves things out, it is dropped by itself.
- Each directory keeps **dated copies** of the pilots.
- Every pilot has a **pilot code**, also the older ones.
- **No owner of a directory can read squad chat or channels** any more.
- For now every network is a **test network**: you two can throw it away, and say who leads, as often as you like.

## Update

1. Directory Database Host: put the new files over the old ones, start it. The Linux directory: `sh stop.sh`, unpack the new file over the folder,
   `sh start.sh`. Pilots stay.
2. **A new one** asks for one thing: the address of any directory in the network. Type it, press **[Connect]**. On Linux `start.sh` asks the same.
   Later the opening screen has that address in it already: **[Connect]**. If that directory was begun anew meanwhile, it asks once whether to join it.
   Two that run already, each in a network of its own: on the one that is to join, **[Advanced...]**, **Pilots**, **[Add another directory...]**.
3. After a few seconds both show the same network, "2 directories, all the same", and the same line. On Linux: `cat status.txt`.
   In the game: **Zones**, **Add Zone...** beside Online Zones

## The first one is gone

All of this is pressed on **your own PC**, never on the Linux computer: Directory Database Host, **[Advanced...]**, **Pilots**, below
"Only for testing". The buttons act on whoever is first in the line. After each test wait until **Safety** says "2 directories, all the same".

4. **[Short times]**: the next one stands in after 1 minute instead of 15, and leads for good after 3 minutes instead of 7 days.
5. **[Power cut]**: genesis plays dead for 2 minutes. After 1 minute your PC **stands in**: new pilots can be made. When genesis is back, it leads
   again, still number 1.
6. **[Gone for good]**: genesis plays dead for 6 minutes. After about 4 minutes your PC is **number 1**. When genesis is back, it is number 2.
   **[Let the next one lead]** on your PC puts genesis first again.
7. **[Catastrophe...]** (genesis has to be number 1): it loses all its data, as if its disk had died. Within a minute it has everything back
   from your PC. It is a new directory now: a second "genesis" stands in the line, as soon as your PC leads (about 4 minutes). The dead
   one is still listed ("not there", Safety is red) and leaves the line about 9 minutes later. (In a real network after 30 days.)
   What it had is put aside in `pilots-old-1`. **[Let the next one lead]** puts genesis first again.
8. **[Real times]** when you are done.

## Pilot codes

8. In the hangar, open your pilot. If it says *Pilot code: none yet*, press **[Get one...]**, type your password, and **write the code down**.
   The password stays the same; only a new computer asks for the code.

## Squad and channels

9. You two in one squad: `#hello` in the game, or the Squad chat in the **Chats** window. Try it with each of you using another directory first.
10. Join the same channel (`?chat=NAME`), write `;hello`, and look who is there with `?chat`.
11. The owner kicks the other one (`?squadkick=NAME`): he reads nothing more, from the very next line on.

## Copies

12. After a few minutes: Directory Database Host, **[Advanced...]**, **Pilots**, **[Copies...]** shows today's date. You needn't go back to it; if you want to try: the
    pilots of now are put aside, not deleted, and the other directory brings what is newer.

## Throw it away

13. **[Advanced...]**, **Pilots**, **[Throw this test network away...]**. On Linux: `echo "new test network" > data/directory/directories.txt`. The pilots go into a folder
    `pilots-old-1`, and a new, empty network begins. Do it on every directory, then point them to one again.
14. Start your game: your own pilot is there again by itself.

If something is off, send me the newest file from the folder `logs` of each program that was running.
