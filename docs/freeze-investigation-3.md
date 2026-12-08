# Freeze investigation 3

Recurrent owner-reported freezes after prior temporary improvements. Earlier binaries no longer available; reconstruct historical versions from Git. No changes to tick rate, input handling, bot decisions or search limits in this diagnostic pass.

`freeze-diagnostics.log` schema 3: watchdog samples every 100 ms and writes stalls of at least 100 ms or a heartbeat every 10 seconds. Frame counters include completed frames >=50 ms, maximum frame duration, last tick count and last simulation duration. `active_bot` is player ID + 1 (0 means none); `longest_bot` is raw player ID. `bot_work` 1 = graph construction, 2 = Trench Wars map build, 3 = legacy reach construction; 0 = none. Radius is in pixels. Existing search counters remain. Samples are observational, not a proof of causation. Preserve log before restarting, which truncates it.

Testing: same arena, bot lineup, graphics/sound settings; record session duration and symptoms; compare a no-bot control with normal lineup, then historical commits if necessary. No main merge before extended owner testing and review.
