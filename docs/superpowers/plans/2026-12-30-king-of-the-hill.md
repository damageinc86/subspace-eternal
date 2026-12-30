# King of the Hill: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: superpowers:executing-plans. Steps use checkboxes.

**Goal:** the original King of the Hill as a mode with its 1997 zone, crowns as a switch in any
arena, bots that know about crowns, over LAN and internet, with every number recorded.

**Architecture:** `modes::king::King` watches `World`'s events after each tick and holds all crowns.
`modes::Runner` carries it as `Option<King>` beside whatever mode runs. The host runs it; members
get `king::Show`. Screen, bots and records read it, nothing in `sim` acts on it.

**Spec:** `docs/superpowers/specs/2026-12-30-king-of-the-hill-design.md`

## Global constraints
- Physics and every arena without crowns: tick for tick the same (`sim/tests/unchanged.rs`,
  `the_same_game_as_before` keep their recorded numbers).
- `sim` and `modes`: whole numbers only, no dependencies. ASSS's notice stays with ported code.
- "SVS pub (8)", Pub fighter and Duelist aren't changed.
- `cargo fmt`, `cargo clippy --workspace --tests -- -D warnings` clean before each push.

## Review focus
1. A pilot leaves and another takes his slot number at once: the new one has no crown.
2. Crowns switched on in a running flag game, or off in the middle of a round.
3. Two pilots kill each other in one tick with the last two crowns: both share the points.
4. Fewer than 3 pilots, or everybody spectating: no round, no endless messages.
5. A settings file without `[King]`, with `ExpireTime=0`, or changed during a round.

## Task 1: values and rules
`sim::settings::KingSettings { death_count, expire_time, reward_factor, adjust_time, min_bounty,
recover_kills }` as `ArenaSettings::king`; `sim::player::Player::{stay: u32, bounty_at_death: u16}`.
`modes/src/king.rs`:
```rust
pub enum Cause { Start, Recovered, Left, Deaths, Expired }
pub struct King { .. }
impl King {
  pub fn tick(&mut self, w: &mut World, name: &dyn Fn(u16)->String) -> Vec<Out>;
  pub fn restart(&mut self, w: &World) -> Vec<Out>;           // ?resetkoth
  pub fn has_crown(&self, id: u16) -> bool;
  pub fn time_left(&self, id: u16) -> Option<u32>;            // ticks
  pub fn line(&self, k: &KingSettings, id: u16) -> String;    // ?crown
  pub fn shown(&self, k: &KingSettings, id: u16) -> Show;  pub fn show(&mut self, me: u16, s: &Show);
  pub fn watch(&mut self, w: &World, me: u16);
}
pub enum Out { .., CrownsGiven{pilots}, Crown{player, on, cause}, KingWon{winners, points} }
```
- [ ] Tests with the disc's values, one for each rule of spec section 2 and each review focus line.
- [ ] Rules; `Runner::{king, set_crowns, has_crown}`; `ModeKind::King` (`kind = king`), compat.

## Task 2: the zone
`assets/{maps/king.lvl, ships/king.conf, modes/king.mode, crates/king.crate}`, library, Add Zone.
- [ ] Tests: 8 bots play rounds in the built-in zone; no flags; map is the disc's file byte for byte.

## Task 3: the screen
`Effect::{King, KingTimer}`, crown after name tags, timer (centre y 149, yellow), radar row 32, roster
marks, `?crown`, `?resetkoth`.
- [ ] Tests for the radar order, roster picture and timer text; screenshots looked at.

## Task 4: the switch
`ArenaPack::crowns` (`crowns = on` in `arena.txt`), `Start::crowns`, `ZoneCrate` key `crowns`,
`Game::set_crowns`, builder row, Zone Admin > Arena settings row, "Game mode - King" section.
- [ ] Tests: pack and crate round trips, old files read as off, live on and off.
- [ ] CI branch name; push; **first Windows build**.

## Task 5: bots
Set "King of the Hill"; `Behaviour::{KingFighter, KingDuelist}`; `bots::kingview::KingView`.
- [ ] Tests: without crowns the copies press the same keys as the originals; each choice of section 6;
  many rounds measured.

## Task 6: LAN and internet
`net::msg`: `ToClient::King(..)`, `Said` for the new `Out`s, `PROTOCOL` 21; host, wire, session.
- [ ] Tests over the real session code: crowns, times, winning, late joiner, `?resetkoth` rights.

## Task 7: records
`Number`s of spec section 7 at the end, kinds "King round", the player's own check, `?stats`,
gaps (greens, bricks, rockets, decoys, portals).
- [ ] Tests: written, read again, old book read, compared by a second game.

## Task 8: the whole
- [ ] All tests, clippy, one fresh review, docs (DESIGN, SETTINGS, PROGRESS, leftovers L2), **second build**.
