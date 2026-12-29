# Internet test 10: one network of directories (all 5 steps)

About 25 minutes, with two directories and your friend. **Everybody needs this build:** directories first, then Zone Host, then the games.
Older builds and this one don't understand each other.

**What is new**
- All directories belong to a **network** with a name like `3FA9-12C4`, and stand in a **line**, in the order they came.
- **The first one leads:** it gives out new names. When it is gone, the next one takes over; when it comes back, it goes to the end.
- **Safety**: everybody sees whether anything could be lost: "2 directories, all the same", or in red "only 1 directory!".
- Who leads is **watched by all others**. If it says two different things, or leaves things out, it is dropped by itself.
- Each directory keeps **dated copies** of the pilots.
- Every pilot has a **pilot code**, also the older ones.
- **No owner of a directory can read squad chat or channels** any more.
- For now every network is a **test network**: you two can throw it away, and say who leads, as often as you like.

## Update

1. Directory Database Host: put the new files over the old ones, start it. The Linux directory: `sh stop.sh`, unpack the new file over the folder,
   `sh start.sh`. Pilots stay.
2. Two directories that aren't linked are in two networks now. **Make one of two:** decide which one stays. On the *other* one: Directory Database Host,
   **Pilots**, **[Add another directory...]**, type the address of the one that stays, and choose **[Put them together]** or
   **[Put those here aside]**. On Linux, in its folder: `echo "ADDRESS" > data/directory/directories.txt`
3. After a few seconds both show the same network, "2 directories, all the same", and the same line. On Linux: `cat status.txt`.
   In the game: **Zones**, **Directories...**

## The next one takes over

4. On the one that leads: **Pilots**, *Next takes over*, **[After 1 minute]**. (On Linux `echo "wait 1" > data/directory/directories.txt`.)
5. Shut that one down. The other says in red that nobody leads now. For a minute no new pilot can be made there; playing, chatting and
   entering go on. Then it says **Leads: this one**, and new pilots can be made again.
6. Start the first one again. Within about a minute it stands **second**, and both are the same again.
7. **[Let this one lead]** puts it first again. (On Linux `echo "lead" > data/directory/directories.txt`.)

## Pilot codes

8. In the hangar, open your pilot. If it says *Pilot code: none yet*, press **[Get one...]**, type your password, and **write the code down**.
   The password stays the same; only a new computer asks for the code.

## Squad and channels

9. You two in one squad: `#hello` in the game, or the Squad chat in the **Chats** window. Try it with each of you using another directory first.
10. Join the same channel (`?chat=NAME`), write `;hello`, and look who is there with `?chat`.
11. The owner kicks the other one (`?squadkick=NAME`): he reads nothing more, from the very next line on.

## Copies

12. After a few minutes: Directory Database Host, **Pilots**, **[Copies...]** shows today's date. You needn't go back to it; if you want to try: the
    pilots of now are put aside, not deleted, and the other directory brings what is newer.

## Throw it away

13. **[Throw it away...]** beside *Network*. On Linux: `echo "new test network" > data/directory/directories.txt`. The pilots go into a folder
    `pilots-old-1`, and a new, empty network begins. Do it on every directory, then point them to one again.
14. Start your game: your own pilot is there again by itself.

If something is off, send me the newest file from the folder `logs` of each program that was running.
