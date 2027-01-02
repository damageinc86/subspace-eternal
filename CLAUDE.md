# Subspace Eternal — instructions for Claude

Read `docs/DESIGN.md` first: it records every decision made with the project
owner (damageinc86). Keep it up to date when decisions change.

- The owner is not a programmer. Explain things in plain language, give
  click-by-click steps for anything they must do, and keep setup for end users
  at zero technical knowledge.
- Top priority: physics identical to the original SubSpace/Continuum. Never
  "improve" physics; match it, and back it with tests.
- Whenever you notice a SubSpace/Continuum feature or behaviour that our
  build lacks or does differently, raise it with the owner in exactly this
  form (owner, 2026-12-03), then wait for the answer:
  "I've noticed through examination of all content in our reference
  folders, that <behaviour> behaves <this way> in subspace/continuum.
  Should we replicate that behavior in our build?"
- Default to SubSpace/Continuum everywhere (owner, 2026-12-08): every
  behaviour, value and setting matches the original unless the owner has
  decided to customise that specific thing in a specific way (e.g. the ship
  settings editor's arena). A setting missing from a file takes the value
  the original uses (client settings 0; server-side ones ASSS's `def:`).
- Killer Wasp and Sniper 1996 keep physics and behaviour of their own (owner,
  2027-01-02): changes that follow the original don't reach them
  (`World::as_original`); only the network is shared.
- To settle how the original does something (owner, 2027-01-02): first
  Continuum's own program (`docs/CONTINUUM_FACTS.md`; facts only, never its
  code). Where that can't tell, the whole reference folder: nullspace, zero,
  snrrrub, ASSS and the documents, until they agree.
- Keep `sim` dependency-free and deterministic (integer math, fixed 100 Hz tick).
- Log progress at the end of each session in `docs/PROGRESS.md` (what was done,
  what is next, open questions), so the next session can pick up.
- The owner's reference source zips (ASSS by Grelminar and jowie's fork,
  Gigamon's C# SubspaceServer, SSCB/SSCC/SSCD, dotproduct) are kept on the
  owner's PC in `Documents\subspace-eternal\reference\`. In a session
  linked to that PC, read them from there (copy into the workspace) instead
  of asking the owner to upload them again. The project is AGPL-3.0-or-later:
  GPL-2.0-or-later code (ASSS, OSS) may be copied and changed, keeping its
  notices; code with no licence is read for facts only (see "Licence" in
  `docs/DESIGN.md`).
- Every build writes a verbose session log to `logs/` next to the game
  (owner, 2026-12-08; see "Session log in every build" in `docs/DESIGN.md`).
  Keep it, add events for new systems, and ask for the log when
  troubleshooting.
- Every game mode, and every add-on ticked in an arena (Crowns, for example),
  always records and saves all its statistics, in LAN and internet games
  (owner, 2026-12-30). A new mode isn't finished before its numbers are in the
  records and `?stats`.
- Every list in every menu moves with the mouse wheel (owner,
  2026-12-09): any new menu or list gets wheel scrolling from the start.
- Whatever takes longer than a few seconds shows a progress bar (owner,
  2026-12-27), the one of the Base Duel map scan: `look::widgets::progress_bar`,
  or `panel::bar` / `Pages::progress` in a window of pages.
- New graphics follow the style of Killer Wasp's upgrade station and freighter
  (owner, 2026-12-30: "exactly the style and theme" he wants throughout the
  game): lit, pre-rendered-looking metal with neon light in the team's colour.
  See "The style of our own graphics" in `docs/DESIGN.md`. Ask him before an
  existing picture is replaced.
- Leftovers (owner, 2026-12-22): every question he hasn't answered, and
  every fix or idea put off, goes in `docs/leftovers-to-be-considered.md`
  in the same session. When he says "work on leftovers", read that file,
  check what is still open, and report it to him. Its top explains how.
- Only the Windows download and the directory for Linux servers are built (owner, 2026-12-29).
  Mac and others only when he asks: a commit with "[all]" in its message builds them.
- Builds reach the owner via GitHub releases: see "Delivery routine" in
  `docs/PROGRESS.md`.

