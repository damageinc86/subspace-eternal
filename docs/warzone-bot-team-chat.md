# Warzone V1 team chat contract

Only authenticated same-frequency chat may issue orders or tactical reports. Match complete commands case-insensitively, not arbitrary substrings. Preserve normal conversation. Use the existing radar grid resolver; reject invalid or unreachable destinations rather than guessing.

## Orders

| Command | Behavior |
|---|---|
| go to e5 | Move to grid square and hold |
| hold e5 | Move to square and stay |
| hold position | Stop advancing and hold current position |
| defend base | Fall back and hold friendly base |
| push their base | Regroup and attack enemy base |
| regroup on me | Form up on sender without committing to a push |
| get the flag | Recover a flag not held by our team |
| kill the carrier | Hunt nearest enemy flag carrier |
| focus rogue | Focus named enemy pilot, subject to tactical availability |
| protect our carrier | Escort friendly flag carrier |
| clear our carrier | Engage enemies pursuing friendly carrier |
| help me | Immediate local combat assistance |
| cover me | Sustained escort of sender |
| attach | Eligible available bots attach to sender using existing game rules; a bot addressed by name always does, unless it carries flags, and stays until told to detach |
| detach | Sender's attached bots detach and reassess local attack/defense needs |
| report in | Every addressed bot reports its current assignment |
| how is base / base status / who is at base / status | One bot answers with attackers, defenders, flags and where they hold |

## Tactical reports

| Message | Interpretation |
|---|---|
| enemy in e5 | Report contacts at square |
| base clear | Report no local contacts |
| i have the flag | Sender reports carrying; consider escort |
| going in | Sender commits to a run |
| low energy | Sender is recharging |
| im dead | Sender reports waiting for respawn |
| on my way | Sender reports en route |
| holding here | Sender reports holding current position |
| our base is e5 | Designate friendly base |
| their base is e5 | Designate enemy base |

Treat reports as timestamped observations or base nominations, not authority to overwrite actual flag ownership, carrier status, health or spawn state. Resolve base nominations to reachable scanned flagrooms and reconcile with authoritative deposited flag locations. Expire stale reports. Bots may emit reports for human teammates, but bot output must not recursively trigger orders.

## Calls the bots make themselves (2026-12-23)

"Entrance of O8: me and Drift. Middle: Rogue and Blitz." / "2 enemies at the entrance of O8! Raptor, come up." / "Too many! One corner back, stand at the middle (P7)." / "One got past us! Cobra, get him, the rest hold here." / "Pushing them back, up to the entrance (N7)." / "6 of them are in our base! Falcon and Drift, sneak into theirs at P5." / "5 enemies in our base at P5, help!" / "Cloaked Spider in our base at P5!" / "Going in now, 4 of us." / "Their base at O8 is ours, set up here." / "We lost our base at P5!" / "30 seconds and we win, hold them!" / "They're about to win, everybody in now!" Each goes with what the bots are doing; none is an order to a human.

## Addressing

Support `rogue, hold e5`, `rogue hold e5`, `@rogue hold e5`, and `hold e5, rogue`. Resolve callsigns against the current friendly roster. Without an address, the team coordinator assigns an appropriate number of available bots; `report in` requests all addressed bots. `rogue nice shot` is conversation. The target in `focus rogue` is an enemy, not the addressed friendly recipient. Reject ambiguous callsigns. Radar squares include `e5`, `c12`, `aa3` only when supported by the current map.


### Three-character callsign shorthand

In every addressing form, accept a case-insensitive exact full callsign first, otherwise a prefix of exactly three characters that uniquely identifies a pilot on the current friendly roster. Examples: `rog, hold e5`, `rog hold e5`, `@rog hold e5`, `hold e5, rog`. Do not execute an ambiguous or unknown addressed order or fall back to a team-wide order; reply with clarification when an order is recognized. Ordinary conversation such as `rog nice shot` remains conversation. Resolve identities at command receipt to stable pilot IDs, not mutable prefixes. Apply the same exact-name-first and unique three-character resolution to `focus rog` against the enemy roster separately (proposed extension). Test case variants, exact three-character full names, shared prefixes, all address forms, unknown prefixes, roster changes and ordinary conversation.

## Execution and acknowledgment

Keep flag carriers on deposit duty and preserve minimum defensive coverage during imminent attacks. Explain deferred/refused orders in team chat. Use the existing attachment eligibility and navigation systems; do not report success until the action is confirmed. Distinguish immediate help from persistent cover. Cancel or reassess assignments on death, team change, round reset, target loss, or superseding valid order. Rate-limit replies and coalesce team acknowledgments except for report in. Proposed additional commands from initial design (defend, attack, regroup, help, status, cancel) may be aliases or extensions after conflict checks.

## Acceptance tests

- Every listed command and report, case variants, and all four address forms.
- Unknown or ambiguous pilot, enemy sender, public chat, out-of-range grid, blocked destination, casual conversation, and focus target/address distinction.
- Defenders under attack refuse unsafe reassignment; available fighters attach; detach in friendly/enemy base produces appropriate local objective.
- Human flag carrier receives escort; dropped flags are recovered; stale reports cannot override actual game state.
- No bot-to-bot chat loops or reply flooding; report in returns one response per addressed bot.

This began as a specification; the commands above are read by `crates/bots/src/warzone.rs`. Overview of the bots: `docs/WARZONE-BOTS.md`.
