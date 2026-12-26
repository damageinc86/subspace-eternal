# Internet play, step 4a: chats between zones

**Goal:** private chats and channels across zones, `?find`, `?usage`, `?message`, `?zone`,
`?cheater`, `?getnews`, and the Chats window the owner sketched.

**Spec:** `docs/superpowers/specs/2026-12-26-records-and-commands-design.md`

**Review focus:** a letter lost or shown twice when a line breaks; a database, zone or pilot
that lies; the other computers of a pilot; what the log and the disk may hold; the zone's
own chat unchanged for guests, bots and LAN games.

- [x] `accounts::talk`: letters locked for each computer of the reader, signed by the writer's.
- [x] `accounts::board` in `Desk`: letters that wait, channels, whereabouts, time played.
- [x] `accounts::line`: the game's side of the standing line.
- [x] `server::played` and `Clerk`: who is in the zone; stays signed and kept by the zone.
- [x] `client::chats`: store, connection, window, button, commands.
- [x] `?cheater`, `?getnews` in `server::room`; "News" in Zone Host.
- [x] 1,000 lines measured; real programs together.
- [x] Independent review: 1 critical, 15 important, all fixed; most minor ones too.
- [x] Guide.
- [x] CI on Windows and Linux; download (run 52011217965).
