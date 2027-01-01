# Internet test 10: the pilot database, and a forgotten password

For the owner: about thirty minutes. Parts A to D need only your PC. Part E needs your friend.

**What is new since test 9**
- No pilot codes, no 12 words, no 7 days. A forgotten password is replaced with a code by email, **at once**.
- The server passes everything on faster, and nobody's joining holds up a fight.

**Everybody needs this build**: game, Zone Host, Directory Database Host, Pilot Database, and servers. **Pilots are made anew**: older ones don't show any more.

## Part A: start the three programs (on your PC)

1. Unzip the download into a new folder.
2. Start **subspace-eternal-pilot-database**. Click **[Start the pilot database]**. If Windows asks, press **Allow access**.
3. Start **subspace-eternal-directory-database**.
   - If it shows one question: click **[Use a pilot database, at this address...]**, type `127.0.0.1:7701`, press Enter.
   - If you ran a directory on this PC before: **[Advanced...]**, page **Pilots**, **[Turn off]**, **[Yes]**, then **[Use a pilot database, at this address...]**.
4. Click **[Start the directory]**.
5. Start **Zone Host** and your zone. On the page **Zone** its directory must be `127.0.0.1`.
   - If it says in red **"This is another pilot database than before"**, click **[Take the new one]**. (That happens only after the database was made anew.)

## Part B: the account that sends the emails

Use a Gmail account made only for this, not your own.

6. In Pilot Database open the page **Emails**. Click **[Gmail]**, then **[Change]** beside the address, and type it.
7. Click **[How do I get this?]** beside the password and do what it says: Google gives you a special password of 16 letters. Put it in with **[Change]**.
8. Click **[Send me a test email]**. It must say "working", and the email must be in that mailbox.

## Part C: a pilot with an email address

9. In the game: **Zones**, your zone below **Online Zones**. Then **[Your pilot...]**, **[Make a pilot...]**. Leave the email line empty for a moment: the red warning stands there. Now type your address, a name and a
   password, and click **[Make this pilot]**.
10. An email with a code comes within about a minute (look into spam, too). Type the code, click **[Link this address]**. The page must say **Email address: linked**.
11. Join your zone. You are in under your name.

## Part D: the password is forgotten

12. **[Your pilot...]**, open your pilot, **[I forgot it...]**. Type your address, **[Send me a code]**.
13. Type the code and a new password twice, **[Take the new password]**. You must have your pilot back at once.
14. On a second computer: **[Your pilot...]**, **[Name and password...]**. The old password must fail, the new one must work.
15. On that second computer do 12 and 13 again, and leave "Other computers: signed out". On the first computer the pilot is then "not on this computer any more", and after a while the game asks whether that was you.

## Part E: with your friend

Best is the database **on his server**, beside the directory.

16. **Linux:** unpack `subspace-eternal-database-linux.tar.gz` as its `START HERE.txt` says, and let port **7701, UDP** through. The account for emails goes into `mail.txt`, as described there. **Windows:** start Pilot Database
    there, and open that port in the same way as 7700.
17. He updates the directory to this build and points it to the database, with the server's **public** address (not 127.0.0.1):
    - Linux, in the directory's folder: `echo "pilot database HIS.ADDRESS:7701" > data/directory/directories.txt`
    - Windows: Directory Database Host, as in step 3.
18. Take his directory in Zone Host and in the game. Both of you make a pilot and meet in your zone.
19. Fight. Watch for any jerk, above all at the moment when somebody joins or leaves. Send each other a private message, and try `?find`.

## If something is wrong

Send me the newest file from the folder `logs` of each program that was running, and the sentence the game showed. Passwords, codes and email addresses are never in those files.
