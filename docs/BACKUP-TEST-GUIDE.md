# Internet test 6: a backup for your pilots

For the owner: about twenty minutes, with your second computer. One of them is switched off on purpose.

**What is new**
- **Pilot code.** Every new pilot gets a short code such as `K7QF-29XM`. Write it down: a *new* computer asks for it beside
  the password. It stands on "Your pilot" on every computer that knows you. Pilots you made before get one when you change
  the password.
- **Anybody can copy the pilots.** A second Directory Host copies them as soon as it is pointed at the first one. Nobody
  has to allow it. Not in the copy: email addresses, and private messages that wait.
- **[Accept]** is only for one that is to *go on by itself* when the main one is gone.
- A directory's owner can't hide zones any more.

**Everybody needs this build**, Directory Host and Zone Host too. Your pilots, zones, bots and scores are kept.
**Don't go back to an older build afterwards:** it can't read the new files.

Below, **A** is the computer your directory runs on now, **B** the other one.

## Make the backup

1. On **A** start Directory Host and click **[Start the directory]**. On page **Pilots** it says "This computer: the
   main one".
2. On **A** start Zone Host and your zone. Join it with a pilot, as in the last test.
3. On **B** start Directory Host and click **[Start the directory]**. If Windows asks about the network, allow it.
4. On **B** open page **Pilots**.
   - If it says "Pilot database: here" (from an earlier test), click **[Turn off]** and **[Yes]** first.
   - Click **[Be a backup of another directory...]**, type A's address (A shows it on page Directory, "In your
     home") and press Enter. Click **[Yes]**. If B had pilots from an earlier test, it says that it puts them aside.
   After some seconds B says "a copy, with everything needed to carry on". That is all a safety copy needs. Go on only if
   B is also to take over by itself:
5. On **A**, page Pilots, a line appears: a code such as `1A2B-3C4D-5E6F`, "copies the pilots". **B shows the same
   code** at "Its code". Click **[Accept]**, then **[Yes]**.
   - If it says "Nobody answers at ...", wait half a minute and try again. If it stays, Windows on B blocks
     Directory Host.
6. After some seconds B says "a backup, with everything".

## Switch off the main one

7. Leave zone and game running. On **A** close Directory Host (**[Yes]**).
8. Wait. After about **three minutes** B says "This computer: the main one". (Your zone must run: it tells B that A is
   gone. Without any zone and with somebody looking it takes ten minutes.)
9. In the game: flying never stopped. Within another minute **Chats** works again, and a new pilot can be made.
10. Make a new pilot now, or change a password.

## Bring it back

11. On **A** start Directory Host and the directory again. It sees that B goes on, and says "a backup, with everything".
    Your new pilot is there too: **[Type...]** at "Look up a name".
12. On **B** click **[Hand over]** and **[Yes]**. A minute later A is the main one again, and B its backup.
    This is also how you will move to a rented server one day.

## If the first one never comes back

On the computer with the copy, page Pilots, **[Carry on without it...]** appears once the first one was silent for ten
minutes. Without an [Accept] from before, set "Its address" first, and give that address to zone owners and players: they
add it to their list, and it counts once they looked for the old one in vain for 30 days.

## One set of pilots for everybody

The game can be locked to **your** pilots, so that no other set can exist. For that I need one thing from you:
Directory Host writes the public number of your pilot database into its log ("this is the pilot database ..."). Send me
A's newest log from the folder `logs`, and tell me whether these are the pilots to test with from now on. The number is no
secret.

If something is off, send me the newest logs of both computers.
