# Sniper 1996 (work in progress)

This is an arena-local historical gameplay profile, not a replacement client.
The normal Subspace Eternal HUD, fonts, radar, menu, sound and rendering system
remain in use. The current implementation is based on the May 1996 offline
tutorial executable; original online server settings are not known.

## Local files

The built-in zone uses `assets/ships/sniper.conf` and
`assets/modes/sniper-1996.mode`, initially with the existing SVS map.
Use these paths beside the executable to override the built-ins:

- `library/ships/sniper.conf`: your editable settings (copy the built-in
  file first). Keep `[Sniper] Enabled=1`.
- `library/maps/sniper.lvl`: original or any compatible legacy LVL.
- `shipsets/Sniper/ships.bmp`: original 320 x 640 BMP, or a four-strip
  sheet with 10 columns and 16 rows of square frames. The 20-row original
  is accepted with all five strips preserved. The file is never rewritten.
- `crates/sniper-1996.crate`: select the map by filename stem:

```ini
name = Sniper 1996
map = sniper
ships = sniper
mode = sniper-1996
bots =
```

Use the existing Zones menu to enter. Leaving the arena restores the
previously selected shipset. If the local Sniper artwork is absent, the
normal artwork remains and the client records a notice.

The historical roster is four ships. The fifth graphic is preserved, but
its historical name and settings are not verified. It is not assumed to
be a Terrier. Custom arenas may explicitly use engine slot 5 (the
`[Terrier]` section) with `EnableFifthShip=1` and their own complete
settings. No original copyrighted game art or map is distributed here.

Raw LVLs without a bitmap use the existing fallback tileset. To match the
original Sniper map artwork, a local copy may prepend its 304x128 tileset
(padded to the 304x160 Continuum convention). Special tile IDs 216–219
still use the modern map decoder's interpretations; exact original
collision sizes and special object graphics are not verified.

## Implemented in this branch (source, pending compile/runtime verification)

- Original four ship profiles and shared costs, delays and speed settings.
- Arena-local roster enforcement for both entry and ship changes.
- Dedicated deterministic 32-bit LCG state for legacy bullet damage and
  ordinary world power-up pickups. Seed defaults to 1 for repeatability;
  the original seed source and full RNG call ordering remain unknown.
- Legacy modulo bullet damage, radial bomb damage without the later
  shooter's-distance deduction, level-based proximity threshold and
  fixed fuse, shrapnel count guard, full shielding.
- Randomized SuperPower/Shields durations; no refresh while active.
  SuperPower snapshots upgrades and equipment and restores them on expiry.
  Exact inventory and energy interactions still require verification.
- Glue immobilization with existing 1000/3000 tick durations.
- Legacy BMP geometry, optional fifth slot, map loading via existing library.

## Not historical yet

Ghost (actual/displayed position, offset scale and collisions); exact
prize generation/negative prize weights; exact downgrade eligibility
and mapping; shrapnel damage; mine possession; precise afterburner,
repeller and self-bomb behavior; safe-zone time limit; scoring/bounty;
original spawn rules; exact special tiles; multiplayer parity. The
legacy preset has explicitly marked compatibility values for unresolved
settings, not claims of original settings. Some engine behaviors remain
Continuum-derived. No claim of full historical replication yet.

## Tests

```powershell
cargo test -p sim
cargo test -p client
cargo test --workspace
```

Check the Windows client with the original and a normal LVL; try ships
1–4, reject ship 5 by default, inspect all five strips in the picker,
enter/exit repeatedly, verify the ordinary shipset returns. Confirm
SVS and Trench Wars still behave normally. Compare deterministic
weapon and power-up traces to the original tutorial before declaring
historical fidelity.
