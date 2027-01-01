# Internet test 11: your name, logging in, and the PFRS

For the owner: about thirty minutes. Parts A to E need only your PC. Part F needs your friend. It takes the place of test 10; what test 10 tried about emails is in it.

**What is new since test 10**
- The game asks for your **name** at the first start, and shows it at the top left of the hangar, on the button **Pilot:**. Click it for everything about your pilot.
- The pilot database is called **Pilot Flight Reporting System (PFRS)** now. Its program is `subspace-eternal-pfrs`.
- **No secret key on a computer any more.** You log in with your password. A box **Stay logged in on this computer** is off until you tick it.
- If the PFRS is away, everybody can still play, as `^Name`.
- Your **LAN name** is a name of its own.

**Everybody needs this build**: game, Zone Host, Directory Database Host, PFRS, and servers. **Pilots you made with test 10 stay**: log in once with name and password.

## Part A: the name

1. Unzip the download into a new folder. Start **subspace-eternal**. On a computer that never had the game, it asks **What is your name?** (Yours remembers the name from before.)
2. Look at the top left of the hangar: `Pilot: Dave`, and below it `name on this computer only`. Or, if you have a pilot from test 10, `not logged in: you are ^Dave`.
3. Open **Local VS.** The last line is **Your LAN name: Dave (change)**. Change it. The name at the top left must stay as it was.

## Part B: start the three programs (on your PC)

4. Start **subspace-eternal-pfrs**. Click **[Start the PFRS]**. If Windows asks, press **Allow access**. The pilots of test 10 are still there.
5. Start **subspace-eternal-directory-database**.
   - If it shows one question: click **[Use a PFRS, at this address...]**, type `127.0.0.1:7701`, press Enter.
   - If you ran a directory on this PC before: **[Advanced...]**, page **Pilots**, **[Turn off]**, **[Yes]**, then **[Use a PFRS, at this address...]**.
6. Click **[Start the directory]**.
7. Start **Zone Host** and your zone. On the page **Zone** its directory must be `127.0.0.1`. If it says in red **"This is another PFRS than before"**, click **[Take the new one]**.
8. For emails: in the PFRS, page **Emails**, a Gmail account made only for this: **[Gmail]**, **[Change]**, **[How do I get this?]**, and **[Send me a test email]** must say "working".

## Part C: log in

9. Click **Pilot:** at the top left. If the game knows a pilot of yours, it asks for the password: log in. Without one: **[Make a pilot...]**, type a password and your email address, **[Make this pilot]**, and then
   the code from the email.
10. Close that window. At the top left it must say **confirmed in the PFRS**, in green.
11. Join your zone. You are in under your name.
12. Close the game and start it again. No window opens by itself; the button must say **not logged in**. Click it and log in.
13. Log in with **Stay logged in on this computer** ticked. Close the game, start it: after a few seconds you must be confirmed without typing anything.

## Part D: log out, and a forgotten password

14. Click your name, open your pilot, **[Log out everywhere...]**, and confirm. The button says **not logged in**. Close and start the game: you are still not logged in, though you had ticked the box.
15. In the login window click **[A code by email...]**, and get a new password with the code. The old password must fail from then on.

## Part E: the PFRS is away

16. Log in, and go into your zone. Now shut down the PFRS. You must stay in the zone under your name, and `?go 1` and back must work.
17. Leave the zone, and join it again. You must get in, as `^` and your name, and a line in the chat says why.
18. In Zone Host, page **Zone**, beside **Players without an account**: **[Change]**, so that they can't come in. Join again: with the PFRS away you must still get in.
19. Start the PFRS again. Wait half a minute, and join: your real name is back. Set Zone Host's switch back.

## Part F: with your friend

Best is the PFRS **on his server**, beside the directory.

20. **Linux:** unpack `subspace-eternal-database-linux.tar.gz` over the older one as its `START HERE.txt` says, and let port **7701, UDP** through. The account for emails goes into `mail.txt`, as described there. **Windows:** start the PFRS
    there, and open that port in the same way as 7700.
21. He updates the directory to this build and points it to the PFRS, with the server's **public** address (not 127.0.0.1):
    - Linux, in the directory's folder: `echo "pilot database HIS.ADDRESS:7701" > data/directory/directories.txt`
    - Windows: Directory Database Host, as in step 5.
22. Take his directory in Zone Host and in the game. Both of you make a pilot and meet in your zone.
23. Fight. Watch for any jerk, above all at the moment when somebody joins or leaves. Send each other a private message, and try `?find`.

## Good to know

- **Copy the PFRS's folder now and then, while it is stopped.** Until the backup (step 3) is built, the pilots are only on that one disk: the games don't keep anything any more from which a lost PFRS could be made again.
- A private message comes to the computers where the pilot is online at that moment. One that is off then doesn't get a copy later, until chats are kept by the PFRS (step 5).

## If something is wrong

Send me the newest file from the folder `logs` of each program that was running, and the sentence the game showed. Passwords, codes and email addresses are never in those files.
