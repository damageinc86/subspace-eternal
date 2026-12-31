# Killer Wasp online (step 3): plan

Owner, 2026-12-30, 22:20: "ok move to the next step then, playing with friends lan and internet play, with stats". Spec: sections 8 (stats window) and 11 (online) of
`docs/superpowers/specs/2026-12-29-killer-wasp-design.md`. Same road as Base Duel: `zones/src/lan/host.rs` (the arena's truth), `net/src/msg.rs` (messages), `client/src/lan/session.rs`
(a player's game), `zones/src/lan/recorder.rs` (records). One code for LAN, internet beacons and headless servers.

## Who decides what

| Thing | Decided by |
|---|---|
| Phase, seats, roles, lives, rounds, cargo, stations, freighter, pods of queens | Host (`Wasp::tick`), told to all |
| Where a ship is, whether it is hit, its shield, its death | The pilot's own computer; bots': the host |
| An attack (dash, mace, sword, laser) | The attacker's computer starts it at once and tells; everybody shows it; the victim's computer decides |
| A throw, letting go of the dock, left/right in a station | Key told to the host, host does it |

Player ids differ from computer to computer: everything with an id goes through `Session`'s map.

## Messages (PROTOCOL + 1: everybody needs the new build)

- `ToClient::ModeState(Vec<u8>)`: general, "state of the running mode"; the mode writes and reads the bytes (`Wasp::told` / `Wasp::hear`). Reliable, when something other than
  clocks and flights changed, and once a second in a round.
- `ToClient::ModeOrder(Vec<u8>)`: to one player, for his own ship: refit (role, speed, shield), let go with this speed, burn.
- `ToServer::Press(..)`: fire / left / right went down, with where the ship was.
- `ToServer::Strike(Strike)` -> `ToClient::Strike { id, .. }`: kind, time, place, direction, ticks until the next.
- `ToServer::Shield { left, by }` -> all: what a shield has left; `by` bounces back.

## Tasks

- [ ] 1 `sim`: strikes told and heard (`Sent::Strike`, `strike_remote`), shield hits told, remote ships and `refit`/`kill`/speed go out as `Sent` orders. Tests as in `remote.rs`.
- [ ] 2 `modes/wasp/net.rs`: `told`/`hear` with a round trip test; `Wasp::watch`: clocks, freighter, flights and stations run on between two states; own ship: attack, hold, home, safety.
- [ ] 3 `modes/wasp/stats.rs`: kills, queen kills, deaths, pods delivered, thrown in, upgrades, freighter distance, blocks, stations claimed; per round and match.
- [ ] 4 `net`: the messages above, with limits; fuzz/round-trip tests as the others have.
- [ ] 5 `zones/lan/host.rs` and `client/lan/session.rs`: send and take them; who joins late gets the state; who leaves mid-round is replaced as in section 2.
- [ ] 6 Whole match in a test: host with bots and two sessions, with lost and late packets; every computer agrees on lives, bays, rounds.
- [ ] 7 Arena packs and zone crates: save the mode, add it to a zone, open it to LAN. Bots chosen in Zone Admin (set "Killer Wasp bots").
- [ ] 8 Stats window (as Base Duel's), records (matches, wins; kills on bots counted apart, Q29).
- [ ] 9 Two real programs on one computer; test guide for the owner; PROGRESS, DESIGN, leftovers; build.

## Review focus

- Two who hit each other at the same time on two computers: both die or both bounce, never one alive on one screen and dead on the other.
- A queen dies while her computer hangs; a pusher leaves mid-push; the host changes arena.
- A key told late: a throw after he died, a station pick after he was put out.
- A dishonest client: strikes faster than its role allows, a strike without the role, a shield it never got: the host checks.
