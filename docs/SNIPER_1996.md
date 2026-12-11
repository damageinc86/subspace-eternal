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
- `shipsets/Sniper/prizes.bmp`: optional original resource 142, ten 16x16
  gold bonus frames (160x16 BMP). Loaded separately from the graphics pack;
  every bonus animates from its own placement time, 12 ticks per frame.
  Missing or invalid artwork falls back to the normal Eternal prize sprite.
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

Solo play uses explicitly provisional prize density (ten greens per player), a 256-tile base placement area, and a 1-in-20 negative prize chance until the original spawning algorithm is recovered. These are not historical values.

The historical roster is four ships. The fifth graphic is preserved, but
its historical name and settings are not verified. It is not assumed to
be a Terrier. Custom arenas may explicitly use engine slot 5 (the
`[Terrier]` section) with `EnableFifthShip=1` and their own complete
settings. No original copyrighted game art or map is distributed here.

Raw LVLs without a bitmap use the existing fallback tileset. To match the
original Sniper map artwork, a local copy may prepend its 304x128 tileset
(padded to the 304x160 Continuum convention). Special tile IDs 216–219
still use the modern map decoder's interpretations; exact original
collision sizes and special object graphics are not verified. The exact LOCAL.LVL record stream is recognized by length and FNV-1a; tile 152 is treated as a safe zone without rewriting map artwork or records. Other maps retain their normal tile meanings.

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
  The original restores saved current energy (0x4157b1–0x4157c6,
  0x4141ef) rather than clamping remaining energy, and never snapshots or
  grants repellers (offset 0xdc). Other inventory and device-state details
  still require verification.
- Safe-zone timeout: the executable initializes a 720000-tick timer on entering tile 152, clears it outside safety, and sends a session-teardown message on expiry. Eternal uses the same timer and returns the local player to the existing hangar; other local players become spectators. `Misc:SafetyLimit=0` disables it for custom arenas.
- Glue immobilization with existing 1000/3000 tick durations.
- Original bounty accounting: +5 for a distinct killer (0x4047cf, local
  initializer 0x41122b), +1 for positive prizes even at maximum upgrades,
  no increase for negative prizes (0x4159c9). Negative Warp, SuperPower
  and Shields are no-ops (0x4151cb). Glue immediately stops motion and
  replaces the timer rather than extending it. Offline bots share these rules.
  The unavailable original server score is approximated deliberately using
  SubSpace/Continuum-style scoring: an opponent's pre-death bounty is added
  to the killer's existing arena points; no score for self-kills or teamkills.
  Zero bounty awards zero points; the separate +5 kill bounty remains.
  This is a compatibility decision, not a recovered 1996 server rule.
- Original 16-case damage downgrade jump table and original common baseline floors, with bounty loss only when an upgrade is lost. Probability factor 8 is configurable.
- Ghost (Shift+End): independent capability, energy drain, original timer/offset RNG draw order and pixel displacement for enemy ships without X-Radar. Real hitboxes and radar stay unchanged; the original per-observer RNG interleaving remains unverified. Slot 20 of the existing prize table is reused for Ghost, with a provisional weight.
- Repel uses one outward velocity assignment at construction (0x412c2b–
  0x412de6), a strict 512-pixel square, 50-tick visual, and skips normal
  speed limiting for 150 ticks (0x406299). Repelled mines retain their type
  and lifetime. Integer normalization replaces original x87 trigonometry;
  exact rounding and frame ordering are not yet verified.
- Legacy BMP geometry, optional fifth slot, map loading via existing library.
- Original gold bonus animation (0x412b20) and conditional kill-event bonus
  placement (0x404680): moving victim, empty tile, fewer than 16 bonuses,
  800 tick lifetime. Ordinary bonuses share the cap and tile occupancy.
  Offline kill bonus IDs are chosen from configured provisional weights;
  original server selection and offline suppression frequency are unknown.

## Not historical yet

Exact Ghost collision behavior and per-observer RNG interleaving; exact
prize generation/negative prize weights; remaining damage eligibility edge cases; shrapnel damage; mine possession; precise afterburner,
repeller and self-bomb behavior; original server score (compatibility rule used);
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
