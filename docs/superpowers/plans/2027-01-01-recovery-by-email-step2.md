# Step 2: a pilot back by email at once — what was built

**Spec:** `docs/superpowers/specs/2026-12-31-pilot-database-and-tickets-design.md`, section 4, and "Email" in Part 2. The owner's word of 2027-01-01: an email address is taken down, a small mail
sender inside the database sends the code, everything about the 12 words goes, and nothing on the network may cause even a slight hitch.

**Rules**
- New step `Reset { master, device, keep }`, signed by this computer, the new password and the pilot database (`Vouch`). Counts at once.
- `Renew` that removes a computer longer on the list than the one it is made on needs the database's signature too, if an address is linked. Without an address the password is enough.
- `Vouch` once set can't be changed without the signature of the one in it: unlinking isn't offered.
- An address is linked when its code came back (`Say::Email`, `Say::Linked`). The password signs the request. Another address: also a code to the old one, except on the computer that is first in the list.
- The answer to "send me a code" is the same whether name and address fit or not.
- Gone: pilot codes, 12 words, `Ask`, `Count`, `Stop`, `Recovery`, files of builds before `SPEAKS` 13. Network version 26, messages about pilots 13.
- Arenas: `Roll::receive` looks at who comes on a thread of its own; arenas only `try_lock`; bans are written by a thread; what comes in between two ticks goes on within 1 ms (`Room::pass_on`).

**Review focus**
1. Somebody who only has the password, or only a stolen computer, or only the mailbox: what can he do?
2. The mail server refuses, or is slow: does the player learn anything he shouldn't, and is he stuck?
3. A code is asked for twice, or the connection breaks between code and new password.
4. An arena with many players while somebody joins, is banned, or the disk is slow: nobody waits, and nobody is let in twice or wrongly.
5. What `pass_on` changes in the order or time in which an arena hears things, LAN included.
