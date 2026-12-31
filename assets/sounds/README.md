# Sounds (built in)

The Continuum sound set: 76 files (`.wa2` = plain 8-bit mono WAV, mostly
22 050 Hz; `arena-enter.wav`). Taken from zubspace
(https://github.com/pkieltyka/zubspace, `assets/sound`), which ships the
complete Continuum `sound` folder. Chosen by the owner on 2026-11-28 over
the 33-file `originals_snd` set (now in `../sound-packs/originals`).

What each is for (from zubspace and plushmonkey's C nullspace):
engine `thrust`, reverse thrust `rev`; low-energy `alarm`; ship hits wall
`bounce`; guns `gun1-4`; bombs `bomb1-4`, EMP bombs `ebomb1-4`, mines
`mine1-4`; explosions `explode0` (bullet), `explode1` (ship), `explode2`
(bomb), `ebombex` (EMP bomb); `repel`, `decoy`, `burst`, `thor`; rocket
`rocket1` (start) and `rocket2` (sustain); brick `wall`; `warp` (warp item,
portal), `warppnt` (portal placed); toggles `multion`, `multioff`,
`stealth`, `cloak`, `xradar`, `antiwarp`, `off`; `prize`; `flag`; powerball
`goal`, `ballbnc`, `catch`, `throw`; chat sounds `bong1-26`; `victory`,
`victoryl` (music); `hum` (not used by either reference); `arena-enter`.

Our own, for Killer Wasp, played by an emulated AdLib chip as in a DOS game of 1994
(`scripts/make_wasp_opl_sounds.py`, `scripts/make_round_start_opl.py`):
`kwstart` (heavy guitar, then a sword clang), `kwsword`, `kwmace`,
`kwdash` (the queen's dash), `kwlaser`, `kwround` (a round is won),
`kwgo` (a round begins), `kwbell` (a match ends),
`kwgate`, `kwpick`, `kwforge` (an upgrade station: shut, left or right, done),
`kwrumble` (the freighter on its rails, a loop).
