# Login without a computer key, the name plate, and the PFRS (2027-01-01)

Owner's words: "ditch the entire computer secret key that a game can read and can be copied to
another computer". Approved the same day, parts 1 and 2; the backup database follows as step 3.

## Part 1: names
- The first start asks for a name: no internet, password or directory. It fills in both names:
  the **online name** and the **LAN name**. Afterwards changing one never changes the other.
- **Plate** at the top of the hangar (moved 200 pixels right from the corner the same day), in the style of the bar's buttons, two lines:
  `Pilot: Dave` and one of: `name on this computer only` (amber), `confirmed in the PFRS` (green),
  `PFRS away: you may be ^Dave` (amber), `not logged in: you are ^Dave` (amber). A click opens the
  pilot window.
- Local VS. list: `Your LAN name: Dave  (change)`. LAN scores keep their own key (it is good for
  nothing online), and stay with the host.
- `^` players: let in by default. The owner's switch is ignored while the zone can't reach the PFRS.
- The pilot database is the **Pilot Flight Reporting System** (PFRS where space is short);
  program `subspace-eternal-pfrs`. Folders of the old name keep working.

## Part 2: login
- **Hand**: a signing key made from the master seed, which only the password opens (OPAQUE). It is in
  memory only. In the pilot's story it stands where computers' keys stood, so squads, records
  and letters are signed as before, and the PFRS can't sign for anybody.
- **Session**: after the password, a registration or a code by email the PFRS gives the game a random token
  (it keeps its hash). Without a live session a hand gets nothing from the PFRS: no ticket, no
  line, no change. In memory only. Ends after 7 days unseen.
- **Stay logged in** (box, off by default): a file with a one-time secret and the hand, locked with a
  share only the PFRS has. Each use replaces the secret. An old secret shown again: the PFRS
  cancels that login and its sessions. 90 days unseen ends it.
- **Another password**: a new master, so a new hand; all other sessions and saved logins end.
  **[Log out everywhere]** ends all of them, this game's too. Who is in a zone stays there.
- Zones: a ticket, or `^Name`. No 30 days' memory any more. Who is inside stays, also from arena to
  arena on the same connection. PFRS away: `^Name`, and he is told why.
- No list of computers. Another email address needs the codes from both addresses, always.
- Guests keep a number on their computer for their `^` scores. A new pilot made there takes it over as
  his number; the file is then replaced, and nobody can log in with it.
- Pilots of earlier builds: name and password as before, once.

## Known, for later
- A letter comes to every computer where the pilot is online just then, and to no other. Chats kept by the
  PFRS are step 5.
- Directories with pilots of their own (no tickets) keep the old way inside until step 4 takes them
  out; the game no longer makes or enters pilots there.
