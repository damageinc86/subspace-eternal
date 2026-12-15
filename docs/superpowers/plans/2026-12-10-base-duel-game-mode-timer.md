# Base Duel HUD: Counter Timer, Round Clock, Announcements, Match Stats Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans. Steps use checkbox (`- [ ]`) syntax.

**Goal:** Base Duel shows its countdowns in the Trench Wars counter digits (yellow), a round clock under the score, big winner announcements, and match stats (button "Stats for last match", tabs Last match / This match / Last round, shown for 5 s after a match).

**Spec:** owner's messages of 2026-12-10 18:33 and 18:38 (recorded in `docs/superpowers/specs/2026-12-10-base-duel-design.md`, section "Change 2026-12-10: Base Duel HUD").

## Global Constraints
- Digits: `assets/packs/trench/0w.png`..`9w.png`, `colonw.png` (24 x 34, black see-through), tinted yellow (1.0, 0.85, 0.2), 28 px apart as the Trench pack places them.
- Countdown: two digits ("10", "05" … "01") where the big countdown number is drawn now (middle, 35 % down), Base Duel only.
- Round clock: MM:SS of the round being played, under the "Base N   a - b" line (top right), half-size digits; hidden between rounds and matches.
- Announcements (exact): "Frequency <f> Wins the round!", "Frequency <f> Wins the Match!", large, gold; the Raptor Hangar font once the owner OKs shipping it, else the current font.
- Stats: button "Stats for last match"; tabs in order Last match, This match, Last round; opens on Last match; after `MatchWon` the window opens on Last match for 5 s, then closes unless clicked in those 5 s.
- `cargo fmt`, clippy `-D warnings` (CI's is newer: `as_chunks`, `is_multiple_of`), `cargo test --workspace` green; branch `base-duel-game-mode-timer` in both CI `if:` lines.

## Review Focus
1. A countdown above 99 or a round over 99:59: digits clamp to "99" / "99:59" (test).
2. Stats auto-show while the user has the window open already: stays open, switches to Last match (test).

### Task 1: Mode side (round clock, announcement text)
- `modes::Runner::round_clock(&self) -> Option<String>` ("MM:SS", `None` unless a round is on); `Duel` counts round ticks.
- Announce texts as above; tests updated (`a_tag_at_full_speed_scores`, `five_by_two_ends_the_match`) and `round_clock_runs_only_in_rounds`.

### Task 2: Counter digits (client)
- `client/src/counter_digits.rs`: `pub fn countdown_text(n: u32) -> String`, `pub fn clock_text(ticks: u32) -> String`, `fn picture(c: char) -> Option<&'static str>`, `pub struct CounterDigits` (textures) with `draw(&self, text: &str, centre_x: f32, top: f32, scale: f32)`; main.rs draws the countdown with it for Base Duel and the round clock under the score line. Tests for the text and picture mapping.

### Task 3: Stats window changes and auto-show
- `stats_window.rs`: `LABEL = "Stats for last match"`, `TABS = ["Last match", "This match", "Last round"]`, `rows` by the new tab order; `pub fn auto_show(&mut self, now: f64)`, `pub fn update(&mut self, now: f64)`, clicks pin it. main.rs calls `auto_show` on `Out::MatchWon`. Tests.

### Task 4: Announcement font and docs
- If the owner OKs it: `assets/fonts/RaptorHangar.ttf` (+ README line), drawn gold, large. DESIGN.md and PROGRESS.md.
