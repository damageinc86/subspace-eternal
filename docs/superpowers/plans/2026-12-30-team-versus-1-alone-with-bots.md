# Team versus, part 1: alone with bots. Implementation plan

> **For agentic workers:** built in the session that wrote it (superpowers:executing-plans). Steps use checkboxes.

**Goal:** `?next` in a built-in zone starts a 4 v 4 with bots, played to the end by the approved rules; first build for the owner.

**Architecture:** The rules are `modes::versus` (seats, lives, clock), fed by `modes::matchmaking` (queue, teams). The mode never
makes bots: it says which seats want one, and `zones::versus_bots` moves the line-up's bots in and out of the arena.

**Tech stack:** Rust workspace; `modes` and `sim` stay whole-number and deterministic.

**Spec:** `docs/superpowers/specs/2026-12-30-team-versus-design.md`

## Global constraints

- Arenas without this mode behave exactly as before; flight and weapons are untouched.
- The SVS bots and set stay as they are. Nothing of other branches is brought in.
- Gigamon's server is GPLv2 only: facts, no code, no files.
- Values: 4 a team, 3 lives, 1800 s, 300 s overtime, 2 points ahead, ready 15 s, countdown 5 s, result looked at after 2 s,
  return 30 s, out 3 times, ship change 60 s and twice, bots after 20 s.
- LAN and internet are part 2: there `?next` says so and nothing else happens.

## Review focus

- Last pilots of both teams die within 2 s: a draw, not a win for the earlier check. (Task 2)
- `?requestsub`, then death on the last life while a substitute waits: the substitute is told, nobody sits in a dead seat. (Task 2)
- Taking the same ship again to refill items: refused. (Task 2)
- A map with walls at the start spot, or a file without `[Spawn]` areas: the match doesn't begin and says why. (Task 2, 4)
- `MaxPerTeam` smaller than the mode's teams: bots come in all the same. (Task 5)

## Tasks

- [ ] **1. Death greens and energy beside ships.** `sim::settings`: `death_prize_weights: Option<[u8; 28]>` (`Prize:UseDeathPrizeWeights`,
  `[DPrizeWeight]`, whose extra line `NullPrize` weighs "no green"), `see_energy`, `spec_see_energy: SeeEnergy {None, All, Team, Spec}`
  (names or ASSS's numbers). `sim::prize::death_prize_id`. Tests: only listed prizes come; switched off: the very same ids as before.
  `Game::energy_shown(id) -> Option<(u32, EnergyLevel)>`, drawn left of the ship.
- [ ] **2. Rules.** `modes/src/matchmaking.rs`: `Queue<K>::{add, remove, place, make}`. `modes/src/versus.rs`: `VersusRules`, `Versus::{command,
  tick, take_ship, bot_seats, bot_came, board, view}`; `modes/src/versus_stats.rs`. `ModeKind::TeamVersus(VersusRules)`, `kind = team versus`.
  `Out::Tell { player, text }`, `Out::MatchDrawn`. Tests: one for each numbered rule of sections 2 to 4 of the spec, and the review focus.
- [ ] **3. In the game.** `Game::{change_ship, toggle_spectate}` and `=freq` ask the mode; `?` commands reach it; score, lives and clock under the energy
  bar; stats window with this mode's columns.
- [ ] **4. Map, settings, mode, zone.** `scripts/make_versus_map.py` -> `assets/maps/versus.lvl` with regions `tv0_1..`, `tv1_1..`;
  `assets/ships/versus.conf`, `assets/modes/team-versus.mode`, `assets/crates/versus.crate`; library, arena lists, compat.
  Test: starts are clear of walls and joined.
- [ ] **5. Bots.** `bots/src/versus.rs`, `Behaviour::VersusFighter`, set "Team versus"; `zones/src/versus_bots.rs`. Tests: eight bots play a match
  to the end; SVS trees unchanged.
- [ ] **6. Check and deliver.** fmt, clippy, all tests, screenshots of the real game, docs, `ci.yml`, test guide, review of the whole.
