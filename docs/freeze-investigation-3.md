# Freeze investigation 3

Recurrent owner-reported freezes after prior temporary improvements. Earlier binaries no longer available; reconstruct historical versions from Git. No changes to tick rate, input handling, bot decisions or search limits in this diagnostic pass.

`freeze-diagnostics.log` schema 3: watchdog samples every 100 ms and writes stalls of at least 100 ms or a heartbeat every 10 seconds. Frame counters include completed frames >=50 ms, maximum frame duration, last tick count and last simulation duration. `active_bot` is player ID + 1 (0 means none); `longest_bot` is raw player ID. `bot_work` 1 = graph construction, 2 = Trench Wars map build, 3 = legacy reach construction; 0 = none. Radius is in pixels. Existing search counters remain. Samples are observational, not a proof of causation. Preserve log before restarting, which truncates it.

Testing: same arena, bot lineup, graphics/sound settings; record session duration and symptoms; compare a no-bot control with normal lineup, then historical commits if necessary. No main merge before extended owner testing and review.

## Finding from the owner's log (2026-12-08)

The owner's `freeze-diagnostics.log` (from the `main` build) showed a 60-second stall at ~114-173 s: every tick spent ~250 ms in `bot_inputs`, where ~13 zero route searches each hit the 100,000-expansion limit. With 25 catch-up ticks per frame, each frame took 6-7 s.

Cause: `RegionRegistry` counts every door as open, but the route search uses doors as they are now (and bricks). When doors shut off the flag room or base entrance, "connected" still passes and the search floods the whole region until the limit. Two basing checks (`NearEntranceNode` and `pathable_flag`) ran that search every tick for every basing bot.

Fixes on this branch:
- `MapCache::recent_route`: those two checks reuse each bot's last answer (25 ticks for a found route, 100 for "no route"; asked again sooner if the doors change or the bot moves more than 4 tiles), and all bots share a search budget of 50,000 expansions per tick, taking turns once it is spent. Tested with a goal shut in by doors on an open map.
- `Game::advance`: once a frame has spent 50 ms running ticks, the rest of the catch-up is dropped. Tick rate and physics are unchanged; normal ticks are far below this.
- Route cache: comparing bricks ignores their countdown, so the cache is no longer wiped every tick while any brick exists.

## Follow-up (2026-12-08)

- Owner testing on this branch: SVS and Trench, 10+ minutes active play and an hour idle with bots: no stutter or freeze; bots path normally and hold the flag room.
- The experimental `SSR_THREADED_SIM` and `SSR_THREADED_BOTS` modes were removed (owner's decision): they were off by default and not part of the fix.
- `freeze-diagnostics.log` became the session log in `logs/` (see "Session log in every build" in `docs/DESIGN.md`). Restarting no longer overwrites the previous run.
