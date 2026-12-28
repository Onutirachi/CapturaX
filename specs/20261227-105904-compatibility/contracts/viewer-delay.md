# Contract: Playback Delay of the Viewer Page

Pure, in `viewer/src/edge.ts` (FR-016) and `viewer/src/append.ts` (FR-017). Times in seconds.

## Delay

1. The target starts at 0.3.
2. A **stall** is playback that stops for lack of data after it had begun. Not one: the first start, a seek of
   ours, a pause, a hidden page, the skip of a slow viewer, a new load. Two within 1 s are one.
3. At a stall's end: `target = min(1.5, max(target × 1.5, target + the stall's length))`.
4. Each 30 s with no stall, the target goes a step down, `lower = max(0.3, target ÷ 1.5)`, when the least data seen
   ahead in that time would have left more than the margin with it: `least − (target − lower) > margin(lower)`,
   `margin(t) = min(0.25, t − 0.15)`, as data in pieces of 0.1 s leaves less than the target at times; where the rate has no
   effect, `least − (most − lower) > 0.15`, `most` the most seen ahead. Else it stays and the 30 s count again. A stall
   restarts the count, and so does a pause, in which nothing is played. What is ahead while the page fills (rule 6) is not
   looked at: it is what the stall left. With nothing looked at in the 30 s, the target stays.
5. Thresholds follow: faster above `target + 0.15`; jump above `target + 0.7`; where the rate has no effect,
   jump above `target + 0.25`. At 0.3 these are today's numbers.
6. After a stall the page **fills**: it plays at 0.92 until the target is buffered, then at 1. Where the rate has no
   effect, 1 s after the stall it goes back once, over what was already played, to the target behind the edge, when more
   than 0.15 s is missing. The faster rate stays 1.08. The rate's lack of effect is seen at 0.92 as at 1.08.
7. A lower target is reached by the faster rate, not by a jump (where the rate has an effect).
8. A new load of the same page keeps the target and fills to it again (rule 6). Its 30 s count from its first look.
9. A slow viewer's skip leaves a hole in the buffer: at the end of the piece before it (within 0.1 s, or stopped by it),
   the page jumps to the later piece, at the target behind its end or at its start, and fills if the target is raised.
10. During a stall the page does not jump to the edge, however much arrives, but for rule 12: the stall ends first, and the
    jump lands on the raised target.
11. While the target is raised and buffered, less than `margin(target)` ahead at a look raises it a step (× 1.5, up to 1.5) and the
    page fills, with no stall: Chrome stops with about 0.1 s still ahead. Not where the rate has no effect: filling is a
    visible jump there. The 30 s of rule 4 count again.
12. A stall that goes on with 0.35 s or more ahead for 3 looks in a row gets one seek to where the playhead is: Chrome
    asks for twice as much data after each stop (0.2 s, then 0.4, 0.8, 1.6, 3), until a seek. It is no new stall. Still stopped 10 looks (2 s) later, always with as much ahead, it jumps to the target
    behind the edge, never back, and again after each 10: nothing else would end that stall while data comes.

## Appending

1. When the player is free, everything queued goes in one append, up to 1 MB; one larger piece goes alone.
2. `QuotaExceededError`, told by its name: remove what is more than 1 s behind the playhead, wait for its end,
   append the same data again.
3. A second refusal in a row, nothing more than 1 s behind to remove, or any other error: load again, as today.
4. What is kept behind is 3 s.

## Rules to test

Each line above, plus: delays varying up to 0.5 s for 3 minutes of simulated time give at most 3 stalls, none after
the first minute; a steady network gives the same actions as today's code, look by look.
