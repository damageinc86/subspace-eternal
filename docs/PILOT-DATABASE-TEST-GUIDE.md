# Internet test 9: the pilot database, and tickets

For the owner: about twenty minutes. Parts A to C need only your PC. Part D needs your friend.

**What is new**
- **Pilot Database** is a program of its own. It knows the pilots; directories only list zones.
- To enter a zone, the game gets a **ticket** for it: for you, this computer and this zone, good for 5 minutes. You notice nothing of it.

**Everybody needs this build**: game, Zone Host, Directory Database Host, and servers.

**Not in this build yet:** pilot codes and the 7-day wait are still there. They go in the next step.

**Pilots begin anew** in the new database. Your old test pilots stay where they are, in the old directory.

## Part A: start the three programs (on your PC)

1. Unzip the download into a new folder.
2. Start **subspace-eternal-pilot-database**. Click **[Start the pilot database]**. If Windows asks, press **Allow access**. It says
   **RUNNING**. Below stands its address: on this computer it is `127.0.0.1:7701`.
3. Start **subspace-eternal-directory-database**.
   - If it shows one question: click **[Use a pilot database, at this address...]**, type `127.0.0.1:7701`, press Enter.
   - If you ran a directory on this PC before: click **[Advanced...]**, page **Pilots**, **[Turn off]**, **[Yes]**, then **[Use a pilot database, at this
     address...]**. The old pilots stay on the disk.
4. Click **[Start the directory]**.
5. Start **Zone Host** and your zone. On the page **Zone** its directory must be `127.0.0.1`. (If not: **[Add a directory...]**.) After some seconds it says
   "Pilots with an account: 0 known".
   - If it says in red **"This is another pilot database than before"**, click **[Take the new one]**.

## Part B: a new pilot, and in

6. In the game: **Zones**, and double-click your zone below **Online Zones**. (If it isn't there: **Add Zone...**, and add the directory `127.0.0.1`.)
7. Make a pilot: **[Your pilot...]**, a name, a password of at least 10 letters. Close it, and join the zone again. You are in under your name.
8. Look at **Pilot Database**: it says 1 pilot and 1 online. Look through its pages: **your name must be nowhere**.
9. Type `?go 2` (or another arena of your zone) and come back. That must work as always.

## Part C: the database is off

10. In Pilot Database click **[Shut down the pilot database]**, **[Yes]**.
11. Fly on. Change the arena again. Leave the zone and join it again. **All of that must still work**, as you were there before. (Joining may take up to 8 seconds.)
12. On a second computer, or with a second Windows user, a pilot who was *never* in that zone must be refused, with a sentence that says why. If you have none, skip this.
13. Start the database again. Within a minute Zone Host shows the pilots line without red.

## Part D: with your friend

Best is the database **on his server**, beside the directory: both can be reached from everywhere then.

14. **Your friend**, Linux: unpack `subspace-eternal-database-linux.tar.gz` as its `START HERE.txt` says, and let port **7701, UDP** through. Windows: start
    Pilot Database there, and open that port in the same way as 7700.
15. He updates the directory to this build and points it to the database, with the server's **public** address (not 127.0.0.1, or players are sent to their own PCs):
    - Linux, in the directory's folder: `echo "pilot database HIS.ADDRESS:7701" > data/directory/directories.txt`
    - Windows: Directory Database Host, as in step 3.
16. Take his directory in Zone Host and in the game. Both of you make a pilot and meet in your zone.
17. Send each other a private message, and try `?find` with the other's name.

## If something is wrong

Send me the newest file from the folder `logs` of each program that was running, and the sentence the game showed.
