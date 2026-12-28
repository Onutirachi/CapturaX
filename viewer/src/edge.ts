// The live edge control (research R7, FR-024; the delay's rules: the compatibility spec's
// contracts/viewer-delay.md, FR-016): pure. Every 200 ms the player asks what to do with the
// playhead: keep the target's buffer ahead of it, play at 1.08 while more than 0.15 s above the
// target is ahead, jump to the edge from 0.7 s above it, when the playhead is outside the buffer or at
// the end of a piece with a later one after it (a slow viewer's skip), and drop what is more than 10 s
// behind. The target is 0.3 s; each stall the player tells raises it, up to 1.5 s, and the page plays
// at 0.92 until that much is buffered. A raised target goes up another step when little is left ahead,
// before a stall. Each 30 s without a stall, and with data enough ahead for it, lower it a step. A stall
// that goes on with data ahead gets a seek in place (Chrome), then jumps to the edge. Where the rate change does not take effect
// (the playhead advances at 1x while asked for another rate: probe P1b, iOS with audio), the jump comes
// from 0.25 s above the target, and a stall is followed by one jump back instead of 0.92.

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
export const QUIET_MS = 30_000;
/** The browser stops a little before or after the end of a piece of the buffer: nearer to it than this,
    in s, the playhead is at its end, and jumps to a later piece when there is one. */
export const GAP_NEAR = 0.1;
/** Playback began once the playhead moved this far from where it was put, in s. */
export const BEGUN = 0.05;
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
/** The most a raised target asks to be always left ahead, in s ([`spareAt`]). */
export const SPARE = 0.25;
/** What the data coming in pieces takes from the target at times, and the least asked for, in s. */
export const SLACK = 0.15;
/** A stall with this much ahead, in s, for [`NUDGE_LOOKS`] looks in a row gets one seek in place. Chrome
    doubles what it asks for to play again at each stop, from 0.2 s up to 3 s, until a seek
    (`AudioRendererAlgorithm::IncreasePlaybackThreshold` and `FlushBuffers`). */
export const NUDGE_AHEAD = 0.35;
export const NUDGE_LOOKS = 3;
/** Still stopped this many looks (2 s) after that seek, always with as much ahead: a jump to the target
    behind the edge, and again after as many. hls.js waits as long before it acts on a stall with data
    (`highBufferWatchdogPeriod`). */
export const STUCK_LOOKS = 10;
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

/** One look at the video. */
export interface Sample {
  /** The clock, in ms (`performance.now()`). */
  readonly now: number;
  /** The playhead, in s. */
  readonly current: number;
  /** The buffered ranges, in order, as [start, end] in s. */
  readonly buffered: ReadonlyArray<readonly [number, number]>;
  /** The playback rate set now. */
  readonly rate: number;
  /** The video is paused (nothing to steer). */
  readonly paused: boolean;
}

/** What the control remembers between looks. */
export interface Edge {
  readonly last: { readonly now: number; readonly current: number; readonly rate: number } | null;
  /** Consecutive ticks at another rate than 1 that advanced at 1x. */
  readonly slow: number;
  /** The rate change was seen not to take effect: the near jump is used from then on. */
  readonly ineffective: boolean;
  /** The buffer to keep ahead of the playhead, in s. */
  readonly target: number;
  /** The target the jump is counted from: after a step down the earlier one, until the faster rate
      has brought the playhead to the new one. */
  readonly jumpTarget: number;
  /** When the stall going on began, in ms; null while playing. */
  readonly stalledAt: number | null;
  /** Looks in a row of the stall going on with [`NUDGE_AHEAD`] ahead. */
  readonly piled: number;
  /** The last stall that ended: when, in ms, its length and the target before it, in s. */
  readonly lastStall: { readonly end: number; readonly length: number; readonly before: number } | null;
  /** Since when there is no stall, in ms: the end of the last one, the last step down, or a load's first look. */
  readonly quietSince: number | null;
  /** After a stall, or a new load or a skip with a raised target, until the target is buffered. */
  readonly filling: boolean;
  /** The least and the most seen ahead of the playhead since `quietSince`, in s. */
  readonly least: number;
  readonly most: number;
}

export const fresh: Edge = {
  last: null,
  slow: 0,
  ineffective: false,
  target: MIN_TARGET,
  jumpTarget: MIN_TARGET,
  stalledAt: null,
  piled: 0,
  lastStall: null,
  quietSince: null,
  filling: false,
  least: Infinity,
  most: 0,
};

/** The video when the browser says it waits for data. */
export interface Wait {
  /** The playhead, in s. */
  readonly current: number;
  /** Where the load, or the last seek, put the playhead, in s. */
  readonly from: number;
  readonly seeking: boolean;
  readonly paused: boolean;
  /** The page is in the background. */
  readonly hidden: boolean;
}

/** The wait is a stall: playback had begun and lacks data. Not the first start, a seek, a pause or a
    hidden page. */
export function isStall({ current, from, seeking, paused, hidden }: Wait): boolean {
  return !seeking && !paused && !hidden && current - from > BEGUN;
}

/** Playback stopped at `now` (ms) for lack of data ([`isStall`]). */
export function stalled(edge: Edge, now: number): Edge {
  return edge.stalledAt === null ? { ...edge, stalledAt: now, piled: 0 } : edge;
}

/** Playback goes on at `now` (ms): a stall that was going on raises the target. */
export function resumed(edge: Edge, now: number): Edge {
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

/** The stall going on, if any, does not count: a pause, the page hidden or a slow viewer's skip. */
export function dropped(edge: Edge): Edge {
  return edge.stalledAt === null ? edge : { ...edge, stalledAt: null };
}

/** The control for a new load of the same page: only the target stays, to be buffered again; its quiet
    time starts over, as nothing was seen meanwhile. */
export function reloaded(edge: Edge): Edge {
  return { ...fresh, target: edge.target, jumpTarget: edge.target, filling: edge.target > MIN_TARGET };
}

/** What must always be left ahead with `target`, in s: with less a raised one goes a step up, and none
    goes down to one that would leave less. Chrome stops with about 0.1 s still ahead (measured: T053b).
    A low target leaves less by itself, and could never be reached if asked for more. */
export function spareAt(target: number): number {
  return Math.min(SPARE, target - SLACK);
}

/** `edge` with its quiet time starting at `now`, and nothing seen ahead yet. */
function unseen(edge: Edge, now: number): Edge {
  return { ...edge, quietSince: now, least: Infinity, most: 0 };
}

/** `edge` with its target a step lower when, for long enough, there was no stall and data to spare. */
function quieter(edge: Edge, now: number): Edge {
  if (edge.target <= MIN_TARGET || edge.stalledAt !== null) {
    return edge;
  }
  if (edge.quietSince === null) {
    return { ...edge, quietSince: now };
  }
  if (now - edge.quietSince < QUIET_MS) {
    return edge;
  }
  const lower = Math.max(MIN_TARGET, edge.target / STEP);
  // How much nearer the edge the playhead would get. A jump lands on the target from wherever the
  // playhead is; the faster rate stops as far above the lower target as it does above this one.
  const nearer = (edge.ineffective ? edge.most : edge.target) - lower;
  // Nothing seen yet (it was filling until now) is no proof.
  const spare = !edge.filling && edge.least !== Infinity && edge.least - nearer > (edge.ineffective ? SLACK : spareAt(lower));
  return { ...edge, target: spare ? lower : edge.target, quietSince: now, least: Infinity, most: 0 };
}

/** `edge` with a raised target a step higher when little is left `ahead`: the next stall is near. */
function thinner(edge: Edge, now: number, ahead: number): Edge {
  if (edge.target <= MIN_TARGET || edge.target >= MAX_TARGET || edge.filling || ahead >= spareAt(edge.target)) {
    return edge;
  }
  const target = Math.min(MAX_TARGET, edge.target * STEP);
  return { ...edge, target, jumpTarget: target, quietSince: now, filling: true, least: Infinity, most: 0 };
}

/** What the player does now. */
export interface Action {
  /** Seek the playhead here; null to leave it. */
  readonly seek: number | null;
  /** The playback rate to set. */
  readonly rate: number;
  /** Remove the buffer before this time; null for nothing to remove. */
  readonly removeBefore: number | null;
}

/** The control's state and action after `sample`. */
export function steer(before: Edge, sample: Sample): { edge: Edge; action: Action } {
  // Paused, nothing is played: what piles up tells nothing of the network, and the quiet time starts over.
  let edge = sample.paused ? unseen(before, sample.now) : quieter(before, sample.now);
  const ranges = sample.buffered;
  const keep = sample.rate;
  if (ranges.length === 0) {
    return { edge: { ...edge, last: null }, action: { seek: null, rate: keep, removeBefore: null } };
  }
  const ineffective = edge.ineffective || rateIneffective(edge, sample);
  const slow = ineffective ? 0 : nextSlow(edge, sample);
  const removeBefore = behind(sample);
  const holds = (past: number) => ranges.find(([start, end]) => sample.current >= start && sample.current <= end + past);
  const range = holds(0) ?? holds(GAP_NEAR);
  const ahead = range === undefined ? 0 : Math.max(0, range[1] - sample.current);
  const stalling = edge.stalledAt !== null;
  const last = ranges[ranges.length - 1];
  if (!stalling && !ineffective && !sample.paused && range === last) {
    edge = thinner(edge, sample.now, ahead);
  }
  const target = edge.target;
  // While it fills, the little ahead is the stall's, not the network's now.
  const blind = stalling || sample.paused || edge.filling || range === undefined;
  const next = (
    seek: number | null,
    rate: number,
    jumpTarget = target,
    filling = false,
  ): { edge: Edge; action: Action } => ({
    edge: {
      ...edge,
      jumpTarget,
      filling,
      least: blind ? edge.least : Math.min(edge.least, ahead),
      most: blind ? edge.most : Math.max(edge.most, ahead),
      last: { now: sample.now, current: seek ?? sample.current, rate },
      slow: seek === null ? slow : 0,
      ineffective,
    },
    action: { seek, rate, removeBefore },
  });
  const edgeAt = Math.max(last[0], last[1] - target);
  const atGap = range !== undefined && range !== last && (stalling || ahead < GAP_NEAR);
  if (range === undefined || atGap) {
    const jump = next(edgeAt, 1, target, target > MIN_TARGET);
    return { ...jump, edge: dropped(jump.edge) };
  }
  if (stalling) {
    // Even with much ahead: the stall's end raises the target first, and the jump lands on that one.
    const piled = ahead >= NUDGE_AHEAD ? edge.piled + 1 : 0;
    const since = piled - NUDGE_LOOKS;
    const stuck = since > 0 && since % STUCK_LOOKS === 0;
    // Never back: with less than the target ahead, it is the seek in place again.
    const seek = stuck ? Math.max(sample.current, edgeAt) : since === 0 ? sample.current : null;
    const wait = next(seek, 1, edge.jumpTarget, edge.filling);
    return { ...wait, edge: { ...wait.edge, piled } };
  }
  const jumpAbove = ineffective ? target + SLOW_JUMP_ABOVE : edge.jumpTarget + JUMP_ABOVE;
  if (ahead > jumpAbove) {
    return next(Math.max(range[0], range[1] - target), 1);
  }
  if (sample.paused) {
    return next(null, keep, edge.jumpTarget, edge.filling);
  }
  if (edge.filling && ahead < target) {
    if (!ineffective) {
      return next(null, FILL_RATE, target, true);
    }
    // What piled up during the stall may still be coming: wait for it before going back.
    if (edge.lastStall !== null && sample.now - edge.lastStall.end < SAME_STALL_MS) {
      return next(null, 1, target, true);
    }
    if (ahead >= target - FAST_ABOVE) {
      return next(null, 1);
    }
    // Just after a new load or a skip there is nothing behind to go back over yet.
    const back = Math.max(range[0], range[1] - target);
    return sample.current - back > BEGUN ? next(back, 1) : next(null, 1, target, true);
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
function advance(edge: Edge, sample: Sample): number | null {
  if (edge.last === null || sample.now <= edge.last.now) {
    return null;
  }
  return (sample.current - edge.last.current) / ((sample.now - edge.last.now) / 1000);
}

function nextSlow(edge: Edge, sample: Sample): number {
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

function rateIneffective(edge: Edge, sample: Sample): boolean {
  return nextSlow(edge, sample) >= SLOW_TICKS;
}

/** The time before which the buffer may go, when there is any to remove. */
function behind(sample: Sample): number | null {
  const cut = sample.current - KEEP_BEHIND;
  return sample.buffered[0][0] < cut ? cut : null;
}
