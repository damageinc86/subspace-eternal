# Internet test 7: two directories with the same pilots

About twenty minutes. You need two computers that run Directory Host: your friend's server (**A**, where the pilots are now)
and your own PC (**B**). One of them is switched off on purpose.

**What is new**
- **There is no main directory any more.** Directories that know each other have the same pilots, both ways, all the time.
  Nobody clicks [Accept], and nobody can refuse.
- One pilot works in all of them. If one directory is gone, everything goes on with the others.
- **Progress bars** wherever something takes more than a few seconds.
- A new pilot takes your computer 10 to 60 seconds, once. That stops people from grabbing names by the thousand.

**Everybody needs this build.** Pilots, zones, bots and scores are kept. **Don't go back to an older build afterwards:** it
can't read the new files. (The old folder of pilots is kept beside the new one as `pilots-before`.)

## Update, in this order

1. **A, Directory Host:** close it (**[Yes]**), put the new files over the old ones, start it, click
   **[Start the directory]**.
2. On page **Pilots** your pilots are there. If a bar "Pilots of the older version made ready..." shows, let it finish. You can go
   on meanwhile.
3. **Zone Host**, wherever a zone runs: the same way.
4. **The game**, on every computer.
5. Join your zone with your pilot. It should be as before, with nothing to type.

## Link the second directory

6. On **B** start the new Directory Host and click **[Start the directory]**. If Windows asks about the network, allow it.
7. Open page **Pilots**.
   - If it says "Pilot database: none yet": click **[Have the same pilots as another directory...]**.
   - If it says "Pilot database: here" (from an earlier test): click **[Add another directory...]**. If it asks what to do with
     the pilots that are there: **[Put them together]** keeps both, **[Put those here aside]** starts B with A's pilots only.
8. Type A's address, as in the game's list of directories, and press Enter.
9. After some seconds B says **"the same pilots"**, and shows the same names as A. On A a line for B appears by itself.

B needs no open port for having the pilots. But zones and players can only *go over* to B if B can be reached from outside, as
A can. A tries B's address by itself and tells everybody of it only if it works. If both computers are in the same home, type B's address on
A as well (**[Add another directory...]**).

## Both ways

10. In the game: **Zones**, **Online Zones**, **Add a directory...**, type B's address (on the same PC: `127.0.0.1:` and the port from
    page Directory).
11. Make a new pilot: **Your pilot...**, **[Make a pilot...]** beside *B's* address. The bar runs. Within some seconds the new name also stands
    on A, page Pilots.

## Switch the first one off

12. Leave zone and game running, and close Directory Host on **A**.
13. Flying goes on. If B can be reached (see above), zones go over to B within seconds, and **Chats** within half a minute.
    Nobody clicks anything.
14. Change the password of your new pilot (**Your pilot...**, **[Open]**, **[Change]**).
15. Start A again. Soon both say "the same pilots".

## Good to know

- **Email recovery:** with two directories a new password by email needs a code from *both*, so that no single owner can cheat.
  It must be turned on again for that ("Your pilot").
- **Two pilots with one name**, when groups of directories meet: both keep everything. Where the other one was known first, yours shows as
  `Dave~2`, and the game offers you to take another name.
- **Never copy a directory's folder to a second computer** to get a second directory: use step 7. If it happened, both say so, and you click
  **[This is the copy]** on the computer it was copied *to*.
- **All directories gone?** Directory Host, page Pilots, **[All directories are gone: go on from a copy...]**: any game's folder will do.

If something is off, send me the newest file from the folder `logs` of each program that was running.
