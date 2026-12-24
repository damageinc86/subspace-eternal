# The Warzone match tester

Plays the Warzone Flagging bots against each other without the game, some ten
times faster than real time, and measures what they do. For whoever works on
the bots: is a change an improvement, or does it only look like one? Players
don't need it, and it is not in the downloads.

`crates/bots/examples/warzone_match.rs`; the bots themselves are described in
`docs/WARZONE-BOTS.md`.

## Using it

From the project's folder:

```
cargo run --release -p bots --example warzone_match -- MAP.lvl SETTINGS.conf
```

Without anything after the `--` it lists its options. The map needs bases
marked with `BM_01` / `FR_01` regions and so on. The owner's maps are not in
the repository: ask him for them. The matches so far were played with:

| Map | Settings | Extra options |
|---|---|---|
| `egfl.lvl` | `testdata/modern/redstar-sscb.conf` | `--flags 10 --drop-delay 17000`, as in his round of 2026-12-23 |
| his `redstar.lvl` | the same | `--flags 8` |

`--chat` and `--plans` print what the bots say and what the teams decide, and
`--lulls` prints who and what is where when nothing happens.

## Reading the numbers

Two numbers in a row are team 0's and team 1's.

| Line | Meaning | On `egfl`, 22 matches of 20 minutes |
|---|---|---|
| lulls | Time in stretches of over 20 s without a kill: how lively it is | 251-436 s |
| jobs changed | "Within a second" is dithering; four or more on one enemy is herding | 20-29 %; hardly ever |
| deepest attacker | How much of the corridor he still has ahead of him: how well a base is held | 36-62 % |
| defenders near an enemy | Hold, go out, give ground, or ride a teammate further in | 48-57, 17-25, 22-31, 0-2 % |
| somebody in the enemy's base | While at least half of the enemy is in ours: do they hit back? | 21-89 % |
| pilots without flags | Where they are while their team has flags at home | |
| refused | Attaches the game refused, mostly under enemy antiwarp | |

"Holding" is judged once a second here (four tiles or more is moving), and
herding and places likewise, so these differ a little from the numbers in
`docs/PROGRESS.md` up to 2026-12-23, which an earlier tool measured.

The first 50 s on Redstar's settings are always quiet: nobody may pick up a
flag yet (`EnterGameFlaggingDelay`).

## Trying an idea on one team

1. Put `crate::trial::on(freq)` in front of the new behaviour, `freq` being
   the pilot's team.
2. Play with `--trial --matches 4` or more. The teams swap sides from match to
   match, and the last line adds up the team with the idea against the other.
3. Keep the idea or drop it, and take the `trial::on` out again either way.

**Beware of luck.** With no difference between the teams at all, one had 55 %
of the flags over two matches. Four matches show a big difference, not a small
one. The same start does not give the same match twice, because routes are
searched beside the match, at their own speed.
