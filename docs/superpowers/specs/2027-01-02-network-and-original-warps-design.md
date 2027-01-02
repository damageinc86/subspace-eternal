# Bots that explode unhit, the network, and warping as the original

Approved by the owner on 2027-01-02 ("Build the plan").

## What was measured

Three minutes of Trench Wars with bots, the computer that runs the zone against
a player's screen (in `client/src/lan/session.rs`, no delay, loss or jitter):

- On the zone's computer practically every death had its hit in the same tick.
- On the player's screen 27 of 152 deaths (18%) had none. The word of the death
  comes in the tick in which the player's own copy of the shot would hit. A dead
  ship is hit by nothing, so the shot flew on through the explosion.
- On a simulated line of 2 Mbit with the record's copy being sent, a death took
  5.3 s (median) instead of 23 ms, a position or a shot 0.65 s.
- 16 bots: 1000 packets and 68 kB in ten seconds, each position in its own
  packet; 77 packets and 36 kB with all of them in one.

## What is built

1. **The death says which shot did it** (whose, what, when fired, where it went
   off). A player's game ends its own copy of that shot there. If the shot comes
   after the death, it ends as it arrives. For players' deaths too. The zone's own
   world ends no shot on a player's word.
2. **The network.** Files and record copies go on a stream of their own, behind
   everything else. The bots' positions of a moment go in one message. A ship's
   energy and items go only to those who may see them. Positions that could not
   leave in time are dropped for newer ones.
3. **C7 to C9 of the leftovers**, as C nullspace (`ShipController.cpp`), in every
   mode but Killer Wasp, for bots too.

## Approaches

- Deaths: (a) *the death names its shot* (picked); (b) hold the death back until
  our own copy hits: later still, and a shot that misses here never hits; (c) the
  zone tells every hit: many more messages for what nobody complained of.
- Transfers: (a) *a stream of their own, lower priority, little of it under way*
  (picked); (b) a second connection: another handshake, port and identity to
  check; (c) smaller pieces on the same stream: still in order before the death.

## Not built

Players' positions are not held back to go together: that would add delay.
