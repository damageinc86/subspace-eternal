# Internet test 3: pilots of your own

For the owner: about twenty minutes. A second computer, or a friend, makes it better.

**What is new:**
- **A pilot of your own:** name and password. In every zone of your directory the name is yours,
  with your record, on every computer of yours.
- **Directory Host** keeps the pilots (page **Pilots**) and can send recovery emails (**Emails**).
- **Without a pilot** people can still play, with `^` before the name and without an owner's rights.

Everybody needs this build: older ones can't join. Your zone, its bots and its scores are kept.

## Part A: at home

### Turn the pilot database on

1. Start **Directory Host**. Open the page **Pilots** and click **[Keep pilots here]**. It names a
   folder: copy that to another disk now and then, and never give it to anybody.
2. Page **Directory**: **[Start the directory]**.
3. Start **Zone Host** and your zone. It must be in your directory (as in the last test). After a
   moment the Zone page says "Pilots with an account: 0 known".

### Make your pilot

4. In the game click **Zones** and double-click your zone below "Online Zones". The game asks about
   a pilot: click **[Your pilot...]**.
5. Choose your name. Type a password twice, at least 10 letters; several words are best. Or click
   **[Make one for me]** and write it down. Click **[Make this pilot]**.
6. **Close**, and join your zone again: you are in under your name, without `^`. Your scores from the
   last tests on this computer are still there.
7. If you were an owner of your zone in the game, you still are. If not: Zone Host, **Players**,
   **[Make owner]**.

### Your second computer

8. There: **Zones**, **Add Zone...** beside Online Zones, **Your pilot...**, **[Name and password...]**. You are the
   same pilot now, with the same record.
9. On the first computer open **Your pilot...** and your name: both computers are listed. Click
   **[Remove...]** behind the second. It isn't let into the zone as you any more.

### Try to steal it

10. Let somebody join without a pilot under your name: he is `^` and your name.
11. On a computer that knows your pilot, open him and click **[I forgot it...]**. Choose another
    password. It says it counts in 7 days. Then click **[Stop this...]** and type your real password:
    it is over.

Typing **?password** in the game opens the same window.

## Part B: recovery emails (if you like)

12. Make a new Google account only for this. In Directory Host, page **Emails**, click **[Gmail]**, type
    the address, and click **[How do I get this?]** for the password.
13. **[Send me a test email]**. If it arrives, players can add an email address to their pilots.

## Part C: with your friend

As in the last test: ports 7700 (directory) and 7650 (zone), both UDP, or playit.gg for both. With
playit.gg say **yes** at "Behind a relay" in Directory Host, and fill in "Address players use" in Zone
Host. He adds your directory in the game, and makes his own pilot.

## Tell me

- What confused you, or what you had to read twice.
- Anything that looked wrong. Send the newest file from the `logs` folder of the program it happened
  in. Passwords, codes and email addresses are never in there.

**Not in this build:** `?find`, `?usage`, squads and messages between zones (step 4), and rebuilding a
lost database from the zones' copies (step 5). So keep the copy from point 1.
