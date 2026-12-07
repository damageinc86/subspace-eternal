# SVS performance investigation

Do not merge or push to main. Owner playtesting and independent review are required.

## Windows reproduction

Build with `cargo build --release -p client` only if the package name matches Cargo.toml; otherwise use `cargo build --release --bins`. From the repository root in PowerShell:

```powershell
$env:SSR_PERF_TRACE = '1'
& .\target\release\subspace-reborn.exe 2> svs-perf.log
```

If the game hangs, force close it and retain the log. Repeat with `$env:SSR_NO_SOUND = '1'` before launch, then remove both environment variables when done (`Remove-Item Env:SSR_PERF_TRACE, Env:SSR_NO_SOUND`). Compare with tracing disabled because synchronous stderr logging itself can affect timing. Test identical zone and bot lineup, lighting on/off, and vsync on/off in separate runs. Record duration, settings, bot count, and whether sound continues during freeze. Aim for at least 30 minutes per final verification run.

## Reading the trace

- begin without simulation_done: inspect bot management, AI/pathfinding and world step.
- simulation_done without effects_begin: inspect mode output and HUD updates.
- effects_begin without audio_effects_done: inspect effects, sound dispatch and engine loops.
- audio_effects_done without present_begin: inspect rendering and UI.
- present_begin without present_done: inspect GPU submission, swap and window event processing.

Markers are hypotheses, not proof. The trace does not cover all code before simulation or identify which individual audio call or bot search stalled. Existing simulation uses a fixed 100 Hz tick and 25-tick catch-up cap; preserve semantics until evidence warrants a change.

## Acceptance

Windows and Linux CI checks pass; compare release builds with identical settings; no hangs or forced exits during repeated extended SVS sessions; acceptable frame-time consistency and audio continuity; independent agent reviews diff after owner playtest. No automatic merge.
