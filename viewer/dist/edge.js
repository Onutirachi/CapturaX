// The live edge control (research R7, FR-024; the delay's rules: the compatibility spec's
// contracts/viewer-delay.md, FR-016): pure. Every 200 ms the player asks what to do with the
// playhead: keep the target's buffer ahead of it, play at 1.08 while more than 0.15 s above the
// target is ahead, jump to the edge from 0.7 s above it or when the playhead is outside the buffer,
// and drop what is more than 10 s behind. The target is 0.3 s; each stall the player tells raises it,
// up to 1.5 s, and the page plays at 0.92 until that much is buffered. Each 30 s without a stall, and
// with data enough ahead for it, lower the target a step. Where the rate change does not take effect
// (the playhead advances at 1x while asked for another rate: probe P1b, iOS with audio), the jump
// comes from 0.25 s above the target, and a stall is followed by one jump back instead of 0.92.
/** How often the player asks, in ms. */
export const PERIOD_MS = 200;
/** The buffer kept ahead of the playhead on a steady network, in s: the lowest target. */
export const MIN_TARGET = 0.3;
/** The highest target, in s. */
export const MAX_TARGET = 1.5;
/** A stall raises the target by this factor, or by its own length when that is more; a quiet
    period lowers it by the same factor. */
export const STEP = 1.5;
/** This long without a stall lowers the target a step, in ms. */
export const QUIET_MS = 30000;
/** A stall that starts this soon after another ended is the same one, in ms. */
export const SAME_STALL_MS = 1000;
/** From this much above the target, play faster. */
export const FAST_ABOVE = 0.15;
/** From this much above the target, jump to the edge. */
export const JUMP_ABOVE = 0.7;
/** Where the rate does not take effect, jump from this much above the target. */
export const SLOW_JUMP_ABOVE = 0.25;
/** The faster rate. */
export const FAST_RATE = 1.08;
/** The rate that fills the buffer up to the target after a stall. */
export const FILL_RATE = 0.92;
/** The target goes a step down only if this much would have stayed ahead with it, in s. */
export const SPARE = 0.15;
/** What is kept behind the playhead, in s. */
export const KEEP_BEHIND = 10;
/** Ticks at another rate than 1 whose advance stayed at 1x before the rate counts as ineffective. */
export const SLOW_TICKS = 5;
/** An advance under this, at the fast rate, counts as 1x. */
const SLOW_ADVANCE = 1.04;
/** An advance above this, at the filling rate, counts as 1x. */
const FILL_ADVANCE = 0.96;
/** An advance under this is a stall, not playback: it tells nothing about the rate. */
const MOVING = 0.5;
export const fresh = {
    last: null,
    slow: 0,
    ineffective: false,
    target: MIN_TARGET,
    jumpTarget: MIN_TARGET,
    stalledAt: null,
    lastStall: null,
    quietSince: null,
    filling: false,
    least: Infinity,
    most: 0,
};
/** Playback stopped at `now` (ms) for lack of data. The player tells only that: not the first start, a
    seek of ours, a pause, a hidden page, a slow viewer's skip or a new load. */
export function stalled(edge, now) {
    return edge.stalledAt === null ? { ...edge, stalledAt: now } : edge;
}
/** Playback goes on at `now` (ms): a stall that was going on raises the target. */
export function resumed(edge, now) {
    if (edge.stalledAt === null) {
        return edge;
    }
    const last = edge.lastStall;
    const same = last !== null && edge.stalledAt - last.end <= SAME_STALL_MS;
    const before = same ? last.before : edge.target;
    const length = (same ? last.length : 0) + (now - edge.stalledAt) / 1000;
    const target = Math.min(MAX_TARGET, Math.max(before * STEP, before + length));
    return {
        ...edge,
        target,
        jumpTarget: target,
        stalledAt: null,
        lastStall: { end: now, length, before },
        quietSince: now,
        filling: true,
        least: Infinity,
        most: 0,
    };
}
/** The control for a new load of the same page: only the target and its quiet time stay. */
export function reloaded(edge) {
    return { ...fresh, target: edge.target, jumpTarget: edge.target, quietSince: edge.quietSince };
}
/** `edge` with its target a step lower when, for long enough, there was no stall and data to spare. */
function quieter(edge, now) {
    if (edge.target <= MIN_TARGET || edge.stalledAt !== null) {
        return edge;
    }
    if (edge.quietSince === null || now - edge.quietSince < QUIET_MS) {
        return edge;
    }
    const lower = Math.max(MIN_TARGET, edge.target / STEP);
    // How much nearer the edge the playhead would get. A jump lands on the target from wherever the
    // playhead is; the faster rate stops as far above the lower target as it does above this one.
    const nearer = (edge.ineffective ? edge.most : edge.target) - lower;
    const spare = !edge.filling && edge.least - nearer > SPARE;
    return { ...edge, target: spare ? lower : edge.target, quietSince: now, least: Infinity, most: 0 };
}
/** The control's state and action after `sample`. */
export function steer(before, sample) {
    const edge = quieter(before, sample.now);
    const target = edge.target;
    const ranges = sample.buffered;
    const keep = sample.rate;
    if (ranges.length === 0) {
        return { edge: { ...edge, last: null }, action: { seek: null, rate: keep, removeBefore: null } };
    }
    const ineffective = edge.ineffective || rateIneffective(edge, sample);
    const slow = ineffective ? 0 : nextSlow(edge, sample);
    const removeBefore = behind(sample);
    const range = ranges.find(([start, end]) => sample.current >= start && sample.current <= end);
    const ahead = range === undefined ? 0 : range[1] - sample.current;
    const stalling = edge.stalledAt !== null;
    const next = (seek, rate, jumpTarget = target, filling = false) => ({
        edge: {
            ...edge,
            jumpTarget,
            filling,
            least: stalling || range === undefined ? edge.least : Math.min(edge.least, ahead),
            most: stalling || range === undefined ? edge.most : Math.max(edge.most, ahead),
            last: { now: sample.now, current: seek ?? sample.current, rate },
            slow: seek === null ? slow : 0,
            ineffective,
        },
        action: { seek, rate, removeBefore },
    });
    const last = ranges[ranges.length - 1];
    const edgeAt = Math.max(last[0], last[1] - target);
    if (range === undefined) {
        return next(edgeAt, 1);
    }
    const jumpAbove = ineffective ? target + SLOW_JUMP_ABOVE : edge.jumpTarget + JUMP_ABOVE;
    if (ahead > jumpAbove) {
        return next(Math.max(range[0], range[1] - target), 1);
    }
    if (sample.paused) {
        return next(null, keep, edge.jumpTarget, edge.filling);
    }
    if (stalling) {
        return next(null, 1, edge.jumpTarget, edge.filling);
    }
    if (edge.filling && ahead < target) {
        if (!ineffective) {
            return next(null, FILL_RATE, target, true);
        }
        // What piled up during the stall may still be coming: wait for it before going back.
        if (edge.lastStall !== null && sample.now - edge.lastStall.end < SAME_STALL_MS) {
            return next(null, 1, target, true);
        }
        const back = ahead < target - FAST_ABOVE ? Math.max(range[0], range[1] - target) : null;
        return next(back, 1);
    }
    if (ineffective) {
        return next(null, 1);
    }
    if (ahead > target + FAST_ABOVE) {
        return next(null, FAST_RATE, edge.jumpTarget);
    }
    if (ahead <= target) {
        return next(null, 1);
    }
    // Between the target and the fast threshold: the faster rate as it is (no flapping).
    return next(null, Math.max(1, keep));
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
    if (edge.last === null || edge.last.rate === 1 || moved === null || sample.paused) {
        return 0;
    }
    if (moved < MOVING) {
        // A stall: it tells nothing either way.
        return edge.slow;
    }
    const at1x = edge.last.rate > 1 ? moved < SLOW_ADVANCE : moved > FILL_ADVANCE;
    return at1x ? edge.slow + 1 : 0;
}
function rateIneffective(edge, sample) {
    return nextSlow(edge, sample) >= SLOW_TICKS;
}
/** The time before which the buffer may go, when there is any to remove. */
function behind(sample) {
    const cut = sample.current - KEEP_BEHIND;
    return sample.buffered[0][0] < cut ? cut : null;
}
