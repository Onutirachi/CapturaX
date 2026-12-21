// The live edge control (research R7, FR-024): pure. Every 200 ms the player asks what to do with
// the playhead: keep 0.3 s of buffer ahead of it, play at 1.08 while more than 0.45 s is ahead,
// jump to the edge above 1 s or when the playhead is outside the buffer, and drop what is more
// than 10 s behind. Where the rate change does not take effect (the playhead advances at 1x while
// asked for 1.08: probe P1b, iOS with audio), the jump comes from 0.25 s above the target.
/** How often the player asks, in ms. */
export const PERIOD_MS = 200;
/** The buffer kept ahead of the playhead, in s. */
export const TARGET = 0.3;
/** Above this much ahead, play faster. */
export const FAST_ABOVE = 0.45;
/** Above this much ahead, jump to the edge. */
export const JUMP_ABOVE = 1;
/** Where the rate does not take effect, jump from this much above the target. */
export const SLOW_JUMP_ABOVE = 0.25;
/** The faster rate. */
export const FAST_RATE = 1.08;
/** What is kept behind the playhead, in s. */
export const KEEP_BEHIND = 10;
/** Ticks at the fast rate whose advance stayed at 1x before the rate counts as ineffective. */
export const SLOW_TICKS = 5;
/** An advance under this, at the fast rate, counts as 1x. */
const SLOW_ADVANCE = 1.04;
/** An advance under this is a stall, not playback: it tells nothing about the rate. */
const MOVING = 0.5;
export const fresh = { last: null, slow: 0, ineffective: false };
/** The control's state and action after `sample`. */
export function steer(edge, sample) {
    const ranges = sample.buffered;
    const keep = sample.rate;
    if (ranges.length === 0) {
        return { edge: { ...edge, last: null }, action: { seek: null, rate: keep, removeBefore: null } };
    }
    const ineffective = edge.ineffective || rateIneffective(edge, sample);
    const slow = ineffective ? 0 : nextSlow(edge, sample);
    const removeBefore = behind(sample);
    const next = (seek, rate) => ({
        edge: {
            last: { now: sample.now, current: seek ?? sample.current, rate },
            slow: seek === null ? slow : 0,
            ineffective,
        },
        action: { seek, rate, removeBefore },
    });
    const range = ranges.find(([start, end]) => sample.current >= start && sample.current <= end);
    const last = ranges[ranges.length - 1];
    const edgeAt = Math.max(last[0], last[1] - TARGET);
    if (range === undefined) {
        return next(edgeAt, 1);
    }
    const ahead = range[1] - sample.current;
    const jumpAbove = ineffective ? TARGET + SLOW_JUMP_ABOVE : JUMP_ABOVE;
    if (ahead > jumpAbove) {
        return next(Math.max(range[0], range[1] - TARGET), 1);
    }
    if (sample.paused) {
        return next(null, keep);
    }
    if (ineffective) {
        return next(null, 1);
    }
    if (ahead > FAST_ABOVE) {
        return next(null, FAST_RATE);
    }
    if (ahead <= TARGET) {
        return next(null, 1);
    }
    // Between the target and the fast threshold: the rate as it is (no flapping).
    return next(null, keep);
}
/** The playhead's advance per second of clock since the last look; null when unknown. */
function advance(edge, sample) {
    if (edge.last === null || sample.now <= edge.last.now) {
        return null;
    }
    return (sample.current - edge.last.current) / ((sample.now - edge.last.now) / 1000);
}
function nextSlow(edge, sample) {
    const moved = advance(edge, sample);
    if (edge.last === null || edge.last.rate !== FAST_RATE || moved === null || sample.paused) {
        return 0;
    }
    if (moved < MOVING) {
        // A stall: it tells nothing either way.
        return edge.slow;
    }
    return moved < SLOW_ADVANCE ? edge.slow + 1 : 0;
}
function rateIneffective(edge, sample) {
    return nextSlow(edge, sample) >= SLOW_TICKS;
}
/** The time before which the buffer may go, when there is any to remove. */
function behind(sample) {
    const cut = sample.current - KEEP_BEHIND;
    return sample.buffered[0][0] < cut ? cut : null;
}
