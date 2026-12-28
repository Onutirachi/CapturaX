// The live edge control (src/edge.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  BEGUN,
  FAST_RATE,
  FILL_RATE,
  MAX_TARGET,
  MIN_TARGET,
  NUDGE_AHEAD,
  NUDGE_LOOKS,
  PERIOD_MS,
  QUIET_MS,
  SAME_STALL_MS,
  SLOW_TICKS,
  STUCK_LOOKS,
  dropped,
  fresh,
  isStall,
  reloaded,
  resumed,
  spareAt,
  stalled,
  steer,
} from "../dist/edge.js";

const sample = (over) => ({ now: 0, current: 5, buffered: [[0, 5.3]], rate: 1, paused: false, ...over });

test("nothing buffered changes nothing", () => {
  const { action } = steer(fresh, sample({ buffered: [] }));
  assert.deepEqual(action, { seek: null, rate: 1, removeBefore: null });
});

test("at the target the rate stays 1", () => {
  const { action } = steer(fresh, sample({ current: 5, buffered: [[0, 5.3]] }));
  assert.equal(action.seek, null);
  assert.equal(action.rate, 1);
});

test("above 0.45 s ahead it plays faster, back to 1 at the target", () => {
  let { edge, action } = steer(fresh, sample({ current: 5, buffered: [[0, 5.6]] }));
  assert.equal(action.rate, FAST_RATE);
  // Between the target and the threshold the rate is kept.
  ({ edge, action } = steer(edge, sample({ now: 200, current: 5.216, buffered: [[0, 5.6]], rate: FAST_RATE })));
  assert.equal(action.rate, FAST_RATE);
  ({ action } = steer(edge, sample({ now: 400, current: 5.432, buffered: [[0, 5.7]], rate: FAST_RATE })));
  assert.equal(action.rate, 1);
});

test("above 1 s ahead it jumps to 0.3 s from the edge", () => {
  const { action } = steer(fresh, sample({ current: 5, buffered: [[0, 6.5]] }));
  assert.equal(action.seek, 6.2);
  assert.equal(action.rate, 1);
});

test("outside the buffer it jumps to the last range's edge", () => {
  const { action } = steer(fresh, sample({ current: 2, buffered: [[3, 4], [6, 8]] }));
  assert.equal(action.seek, 7.7);
  // A range shorter than the target: its start.
  assert.equal(steer(fresh, sample({ current: 9, buffered: [[6, 6.1]] })).action.seek, 6);
});

test("more than 3 s behind is removed", () => {
  assert.equal(steer(fresh, sample({ current: 15, buffered: [[0, 15.3]] })).action.removeBefore, 12);
  assert.equal(steer(fresh, sample({ current: 3, buffered: [[0, 3.3]] })).action.removeBefore, null);
});

test("a fast rate that advances at 1x turns on the near jump", () => {
  // Asked for 1.08, the playhead advances 1 s per s with 0.6 s ahead: as on iOS with audio.
  let edge = fresh;
  let now = 0;
  let current = 5;
  let action;
  ({ edge, action } = steer(edge, sample({ now, current, buffered: [[0, current + 0.6]] })));
  assert.equal(action.rate, FAST_RATE);
  for (let i = 0; i < SLOW_TICKS; i += 1) {
    now += PERIOD_MS;
    current += PERIOD_MS / 1000;
    ({ edge, action } = steer(edge, sample({ now, current, buffered: [[0, current + 0.6]], rate: FAST_RATE })));
  }
  assert.equal(edge.ineffective, true);
  // 0.6 s ahead is above 0.3 + 0.25: the jump.
  assert.ok(Math.abs(action.seek - (current + 0.3)) < 1e-9);
  // From then on, at 1x, 0.5 s ahead is kept, 0.56 s jumps.
  ({ edge, action } = steer(edge, sample({ now: now + 200, current: 10, buffered: [[0, 10.5]] })));
  assert.equal(action.seek, null);
  assert.equal(action.rate, 1);
  ({ action } = steer(edge, sample({ now: now + 400, current: 10, buffered: [[0, 10.56]] })));
  assert.ok(Math.abs(action.seek - 10.26) < 1e-9);
});

test("a rate that takes effect, or a stall, never turns it on", () => {
  let edge = fresh;
  let now = 0;
  let current = 5;
  ({ edge } = steer(edge, sample({ now, current, buffered: [[0, current + 0.9]] })));
  for (let i = 0; i < 3 * SLOW_TICKS; i += 1) {
    now += PERIOD_MS;
    // Alternating: a tick at 1.08 and a stalled one.
    current += i % 2 === 0 ? (FAST_RATE * PERIOD_MS) / 1000 : 0;
    ({ edge } = steer(edge, sample({ now, current, buffered: [[0, current + 0.9]], rate: FAST_RATE })));
  }
  assert.equal(edge.ineffective, false);
});

test("paused keeps the rate and jumps only far behind", () => {
  assert.equal(steer(fresh, sample({ paused: true, rate: FAST_RATE, buffered: [[0, 5.8]] })).action.rate, FAST_RATE);
  assert.equal(steer(fresh, sample({ paused: true, buffered: [[0, 7]] })).action.seek, 6.7);
});

// The delay's rules (the compatibility spec's contracts/viewer-delay.md).

const near = (actual, expected) => assert.ok(Math.abs(actual - expected) < 1e-9, `${actual} is not ${expected}`);
/** `edge` after a stall from `from` to `to`, in ms. */
const stall = (edge, from, to) => resumed(stalled(edge, from), to);
/** One look with `ahead` seconds buffered from the playhead. */
const look = (edge, now, ahead, over = {}) =>
  steer(edge, sample({ now, current: 5, buffered: [[0, 5 + ahead]], ...over }));
/** An edge at `target`, its buffer filled, its quiet time starting at 0. */
const at = (target, over = {}) => ({ ...fresh, target, jumpTarget: target, quietSince: 0, ...over });

test("a stall raises the target by half, or by its length when longer, up to 1.5 s", () => {
  assert.equal(fresh.target, 0.3);
  near(stall(fresh, 1000, 1050).target, 0.45);
  near(stall(fresh, 1000, 1500).target, 0.8);
  assert.equal(stall(fresh, 1000, 9000).target, MAX_TARGET);
  assert.equal(stall(at(1.4), 1000, 1050).target, MAX_TARGET);
});

test("the end of a stall that did not begin changes nothing, nor does a second beginning", () => {
  assert.equal(resumed(fresh, 1000), fresh);
  const once = stalled(fresh, 1000);
  assert.equal(stalled(once, 1400), once);
});

test("two stalls within 1 s are one, with their lengths together", () => {
  const first = stall(fresh, 1000, 1100);
  near(first.target, 0.45);
  near(stall(first, 1100 + SAME_STALL_MS, 1150 + SAME_STALL_MS).target, 0.45);
  near(stall(first, 1500, 1900).target, 0.8);
  // Later than that, it is another.
  near(stall(first, 1101 + SAME_STALL_MS, 1150 + SAME_STALL_MS).target, 0.675);
});

test("each 30 s without a stall lower the target a step, down to 0.3 s", () => {
  let edge = at(0.675);
  ({ edge } = look(edge, QUIET_MS - PERIOD_MS, 0.7));
  near(edge.target, 0.675);
  ({ edge } = look(edge, QUIET_MS, 0.7));
  near(edge.target, 0.45);
  ({ edge } = look(edge, 2 * QUIET_MS - PERIOD_MS, 0.46));
  near(edge.target, 0.45);
  ({ edge } = look(edge, 2 * QUIET_MS, 0.46));
  near(edge.target, MIN_TARGET);
  ({ edge } = look(edge, 2 * QUIET_MS + PERIOD_MS, 0.46));
  ({ edge } = look(edge, 4 * QUIET_MS, 0.46));
  assert.ok(edge.target >= MIN_TARGET);
});

test("a stall restarts the 30 s, and none pass during one", () => {
  let edge = stall(at(0.45), 20_000, 20_050);
  near(edge.target, 0.675);
  ({ edge } = look(edge, 21_000, 0.7));
  ({ edge } = look(edge, QUIET_MS + 1000, 0.7));
  near(edge.target, 0.675);
  ({ edge } = look(edge, QUIET_MS + 20_050, 0.7));
  near(edge.target, 0.45);
  near(look(stalled(at(0.675), 1000), 2 * QUIET_MS, 0).edge.target, 0.675);
});

test("the target stays when the data came too unevenly for a lower one", () => {
  let edge = at(0.45);
  // 0.29 s left once: with 0.15 s less it would have been 0.14 s.
  ({ edge } = look(edge, 1000, 0.29));
  ({ edge } = look(edge, QUIET_MS, 0.5));
  near(edge.target, 0.45);
  // The next 30 s are judged on their own.
  ({ edge } = look(edge, QUIET_MS + 1000, 0.45));
  ({ edge } = look(edge, 2 * QUIET_MS, 0.45));
  assert.equal(edge.target, MIN_TARGET);
});

test("what must stay ahead follows the target, from 0.15 to 0.25 s", () => {
  near(spareAt(MIN_TARGET), 0.15);
  near(spareAt(0.35), 0.2);
  near(spareAt(0.45), 0.25);
  near(spareAt(MAX_TARGET), 0.25);
});

test("a raised target goes a step up when little is left ahead, before a stall", () => {
  const { edge, action } = look(at(0.45), 1000, 0.24);
  near(edge.target, 0.675);
  assert.equal(edge.filling, true);
  assert.equal(action.rate, FILL_RATE);
  assert.equal(action.seek, null);
  // Not again while it fills, nor with enough ahead, at the lowest or the highest target.
  near(look(edge, 1200, 0.2).edge.target, 0.675);
  near(look(at(0.45), 1000, 0.26).edge.target, 0.45);
  assert.equal(look(at(MIN_TARGET), 1000, 0.05).edge.target, MIN_TARGET);
  assert.equal(look(at(MAX_TARGET), 1000, 0.05).edge.target, MAX_TARGET);
  // Filling is a visible jump where the rate has no effect.
  near(look(at(0.45, { ineffective: true }), 1000, 0.24).edge.target, 0.45);
});

test("a stall that goes on with data ahead gets a seek in place, then a jump each 2 s", () => {
  let edge = stalled(at(0.45), 0);
  let seeks = [];
  const go = (looks, ahead) => {
    for (let i = 0; i < looks; i += 1) {
      const result = look(edge, 200, ahead);
      edge = result.edge;
      seeks.push(result.action.seek);
    }
  };
  go(NUDGE_LOOKS - 1, NUDGE_AHEAD + 0.01);
  // Too little in between: the looks count again.
  go(1, NUDGE_AHEAD - 0.01);
  go(NUDGE_LOOKS - 1, NUDGE_AHEAD + 0.01);
  assert.ok(seeks.every((seek) => seek === null), `${seeks}`);
  go(1, NUDGE_AHEAD + 0.01);
  near(seeks.at(-1), 5);
  assert.notEqual(edge.stalledAt, null);
  seeks = [];
  go(STUCK_LOOKS - 1, 1.2);
  assert.ok(seeks.every((seek) => seek === null), `${seeks}`);
  // Still stopped: to the target behind the edge, and the stall goes on.
  go(1, 1.2);
  near(seeks.at(-1), 5 + 1.2 - 0.45);
  assert.notEqual(edge.stalledAt, null);
  seeks = [];
  go(STUCK_LOOKS - 1, 1.2);
  assert.ok(seeks.every((seek) => seek === null), `${seeks}`);
  // Never back, with less than the target ahead.
  go(1, 0.4);
  near(seeks.at(-1), 5);
});

test("a pause restarts the 30 s: what piles up in it tells nothing of the network", () => {
  let edge = at(0.675);
  for (let now = PERIOD_MS; now <= 3 * QUIET_MS; now += PERIOD_MS) {
    ({ edge } = look(edge, now, 1.2, { paused: true }));
  }
  near(edge.target, 0.675);
  ({ edge } = look(edge, 4 * QUIET_MS - PERIOD_MS, 0.7));
  near(edge.target, 0.675);
  ({ edge } = look(edge, 4 * QUIET_MS, 0.7));
  near(edge.target, 0.45);
});

test("what is ahead while it fills does not hold the target back", () => {
  let edge = stall(fresh, 0, 500);
  near(edge.target, 0.8);
  ({ edge } = look(edge, 700, 0.05));
  ({ edge } = look(edge, 6000, 0.5));
  ({ edge } = look(edge, 10_000, 0.81));
  assert.equal(edge.filling, false);
  // Filled only now: nothing seen since, no step.
  near(look(edge, QUIET_MS + 500, 0.81).edge.target, 0.8);
  ({ edge } = look(edge, 11_000, 0.81));
  ({ edge } = look(edge, QUIET_MS + 500, 0.81));
  near(edge.target, 0.8 / 1.5);
});

test("where the rate has no effect, the most seen ahead counts: a jump takes it all", () => {
  let edge = at(0.45, { ineffective: true });
  ({ edge } = look(edge, 1000, 0.65));
  ({ edge } = look(edge, 2000, 0.4));
  ({ edge } = look(edge, QUIET_MS, 0.5));
  near(edge.target, 0.45);
  ({ edge } = look(edge, QUIET_MS + 1000, 0.5));
  ({ edge } = look(edge, QUIET_MS + 2000, 0.4));
  ({ edge } = look(edge, 2 * QUIET_MS, 0.45));
  assert.equal(edge.target, MIN_TARGET);
});

test("the thresholds follow the target", () => {
  assert.equal(look(at(1), 200, 1.1).action.rate, 1);
  assert.equal(look(at(1), 200, 1.2).action.rate, FAST_RATE);
  assert.equal(look(at(1), 200, 1.65).action.seek, null);
  near(look(at(1), 200, 1.75).action.seek, 5.75);
  const slow = at(1, { ineffective: true });
  assert.equal(look(slow, 200, 1.2).action.seek, null);
  near(look(slow, 200, 1.3).action.seek, 5.3);
});

test("after a stall it plays at 0.92 until the target is buffered, then at 1", () => {
  let { edge, action } = look(stalled(fresh, 0), 200, 0, { rate: FILL_RATE });
  assert.equal(action.rate, 1);
  edge = resumed(edge, 300);
  ({ edge, action } = look(edge, 400, 0.1));
  assert.equal(action.rate, FILL_RATE);
  ({ edge, action } = look(edge, 600, 0.59, { rate: FILL_RATE }));
  assert.equal(action.rate, FILL_RATE);
  ({ edge, action } = look(edge, 800, 0.61, { rate: FILL_RATE }));
  assert.equal(action.rate, 1);
  // Filled: less than the target ahead does not slow it again.
  ({ action } = look(edge, 1000, 0.4));
  assert.equal(action.rate, 1);
});

test("a filling rate that advances at 1x: one jump back, 1 s after the stall", () => {
  let edge = resumed(stalled(fresh, 0), 100);
  let now = 200;
  let current = 5;
  let action;
  const seeks = [];
  for (let i = 0; i < 20; i += 1) {
    ({ edge, action } = steer(edge, sample({ now, current, buffered: [[0, current + 0.1]] })));
    if (action.seek !== null) {
      seeks.push([now, current + 0.1 - action.seek]);
    }
    now += PERIOD_MS;
    current += PERIOD_MS / 1000;
  }
  assert.equal(edge.ineffective, true);
  assert.equal(action.rate, 1);
  assert.equal(seeks.length, 1);
  assert.ok(seeks[0][0] >= 100 + SAME_STALL_MS);
  near(seeks[0][1], 0.45);
});

test("the jump back waits for what piled up, and never leaves the buffer", () => {
  const edge = stall(at(0.45, { ineffective: true }), 0, 100);
  assert.equal(look(edge, 1000, 0.1).action.seek, null);
  assert.equal(look(edge, 1200, 0.6).action.seek, null);
  near(look(edge, 1200, 0.1).action.seek, 4.425);
  assert.equal(look(edge, 1200, 0.1, { buffered: [[4.9, 5.1]] }).action.seek, 4.9);
});

test("a lower target is reached by the faster rate, not by a jump", () => {
  let edge = at(1.5);
  let action;
  ({ edge } = look(edge, QUIET_MS - PERIOD_MS, 1.5));
  ({ edge, action } = look(edge, QUIET_MS, 2));
  near(edge.target, 1);
  // 2 s is above the new target's jump, not above the earlier one's.
  assert.equal(action.seek, null);
  assert.equal(action.rate, FAST_RATE);
  ({ edge, action } = look(edge, QUIET_MS + 200, 1.1, { rate: FAST_RATE }));
  assert.equal(action.rate, FAST_RATE);
  // Once there, the jump follows the new target.
  near(look(edge, QUIET_MS + 400, 1.8).action.seek, 5.8);
});

test("a new load keeps the target, buffers it again and nothing else", () => {
  let edge = reloaded({ ...stall(at(0.45, { ineffective: true }), 1000, 1050), slow: 3 });
  assert.deepEqual(edge, { ...fresh, target: 0.675, jumpTarget: 0.675, filling: true });
  assert.equal(look(edge, 1200, 0.3).action.rate, FILL_RATE);
  assert.equal(look(edge, 1200, 0.8).action.rate, 1);
  // A load that ends a stall ends it uncounted, and one at 0.3 s is as the first.
  assert.deepEqual(reloaded(stalled(fresh, 1000)), fresh);
  // The 30 s count from the load's first look, however long the page had stopped.
  ({ edge } = look(edge, 9 * QUIET_MS, 0.8));
  near(edge.target, 0.675);
  ({ edge } = look(edge, 10 * QUIET_MS - PERIOD_MS, 0.8));
  near(edge.target, 0.675);
  near(look(edge, 10 * QUIET_MS, 0.8).edge.target, 0.45);
});

test("a wait is a stall only once playback began, in sight and not paused or seeking", () => {
  const wait = { current: 5, from: 4, seeking: false, paused: false, hidden: false };
  assert.equal(isStall(wait), true);
  // The first start, or just after a seek.
  assert.equal(isStall({ ...wait, from: 5 }), false);
  assert.equal(isStall({ ...wait, from: 5 - BEGUN / 2 }), false);
  for (const not of ["seeking", "paused", "hidden"]) {
    assert.equal(isStall({ ...wait, [not]: true }), false, not);
  }
});

test("a dropped stall leaves the target, and its end changes nothing", () => {
  const edge = dropped(stalled(fresh, 1000));
  assert.deepEqual(edge, fresh);
  assert.equal(resumed(edge, 3000), edge);
  assert.equal(dropped(fresh), fresh);
});

test("a slow viewer's skip: at the end of a piece it jumps to the later one, and that is no stall", () => {
  const skip = (current, over) => sample({ current, buffered: [[0, 8.3], [11, 11.9]], ...over });
  // What is left of the earlier piece plays first.
  assert.equal(steer(fresh, skip(8.1)).action.seek, null);
  near(steer(fresh, skip(8.27)).action.seek, 11.6);
  // Stopped farther from the end than browsers were seen to.
  const { edge, action } = steer(stalled(fresh, 0), skip(8.1));
  near(action.seek, 11.6);
  assert.equal(edge.stalledAt, null);
  near(resumed(edge, 5000).target, MIN_TARGET);
  // The later piece's start when it is shorter than the target.
  assert.equal(steer(fresh, skip(8.27, { buffered: [[0, 8.3], [11, 11.1]] })).action.seek, 11);
  // With a raised target it is buffered again from there.
  assert.equal(steer(at(1), skip(8.27)).edge.filling, true);
  assert.equal(steer(fresh, skip(8.27)).edge.filling, false);
  // At the end of the last piece there is nowhere to go.
  assert.equal(steer(stalled(fresh, 0), sample({ current: 5.29 })).action.seek, null);
});

test("a playhead stopped just past the end of the buffer is at its end: the stall goes on", () => {
  const { edge, action } = steer(stalled(fresh, 0), sample({ current: 5.304 }));
  assert.equal(action.seek, null);
  assert.equal(edge.stalledAt, 0);
  near(steer(fresh, sample({ current: 8.304, buffered: [[0, 8.3], [11, 11.9]] })).action.seek, 11.6);
  // Inside a piece that begins there, it is in that one.
  assert.equal(steer(fresh, sample({ current: 8.35, buffered: [[0, 8.3], [8.34, 8.6]] })).action.seek, null);
});

test("where the rate has no effect, the jump back waits until there is something to go back over", () => {
  let edge = at(1, { ineffective: true, filling: true });
  let action;
  ({ edge, action } = look(edge, 200, 0.2, { buffered: [[5, 5.2]] }));
  assert.equal(action.seek, null);
  assert.equal(edge.filling, true);
  ({ action } = look(edge, 400, 0.2, { buffered: [[4, 5.2]] }));
  near(action.seek, 4.2);
});

test("much data at once during a stall waits for its end: the jump lands on the raised target", () => {
  let { edge, action } = look(stalled(fresh, 0), 200, 2);
  assert.equal(action.seek, null);
  edge = resumed(edge, 210);
  near(edge.target, 0.51);
  near(look(edge, 400, 2).action.seek, 6.49);
});

/** Random numbers from 0 to 1, always the same for one seed. */
function random(seed) {
  let state = seed;
  return () => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 2 ** 32;
  };
}

/** The stops (two within 1 s are one) and the last delay of a live of `seconds` in pieces of 0.1 s, each coming `delay()` seconds late and after the one before
    it; without `rateWorks` the playhead advances at 1x whatever the rate. `chrome` stops as Chrome does: with 0.1 s
    still ahead, and going on with 0.4 s more, then 0.8, 1.6 and 3, from 0.2 again after a seek. `drift` moves the looks
    against the pieces. `onLook` gets every look. */
function play({ seconds, delay, rateWorks = true, chrome = false, drift = false, onLook = () => {} }) {
  const PIECE = 0.1;
  const STEP_MS = 5;
  let edge = fresh;
  let end = 0;
  let pieces = 0;
  let next = PIECE + delay(0);
  let current = 0;
  let rate = 1;
  let stopped = false;
  const stops = [];
  let longest = 0;
  let behind = 0;
  const reserve = chrome ? 0.1 : 0;
  let asked = 0.2;
  let lookAt = 0;
  for (let now = 0; now < seconds * 1000; now += STEP_MS) {
    while (next <= now / 1000) {
      pieces += 1;
      end = pieces * PIECE;
      next = Math.max(next, end + PIECE + delay(now / 1000));
    }
    if (pieces === 0) {
      continue;
    }
    if (stopped && end - current > (chrome ? reserve + asked : 0.03)) {
      stopped = false;
      longest = Math.max(longest, now - edge.stalledAt);
      edge = resumed(edge, now);
    }
    if (!stopped) {
      current = Math.min(end, current + (STEP_MS / 1000) * (rateWorks ? rate : 1));
      if (end - current <= reserve) {
        stopped = true;
        asked = Math.min(3, asked * 2);
        edge = stalled(edge, now);
        if (edge.lastStall === null || now - edge.lastStall.end > SAME_STALL_MS) {
          stops.push(now / 1000);
        }
      }
    }
    if (now >= lookAt) {
      lookAt += PERIOD_MS + (drift ? STEP_MS : 0);
      const seen = { now, current, buffered: [[0, end]], rate, paused: false };
      const result = steer(edge, seen);
      onLook(seen, result.action);
      edge = result.edge;
      rate = result.action.rate;
      if (result.action.seek !== null) {
        current = result.action.seek;
        asked = 0.2;
      }
      behind = now / 1000 - current;
    }
  }
  return { stops, longest, behind, target: edge.target };
}

test("delays up to 0.5 s stop 3 minutes at most 3 times, never after the first (SC-007)", () => {
  for (const rateWorks of [true, false]) {
    for (let seed = 1; seed <= 10; seed += 1) {
      const next = random(seed);
      const { stops } = play({ seconds: 180, delay: () => 0.5 * next(), rateWorks });
      const which = `seed ${seed}, rate ${rateWorks}: ${stops}`;
      assert.ok(stops.length > 0 && stops.length <= 3, which);
      assert.ok(stops.every((at) => at < 60), which);
    }
  }
});

test("the same in Chrome, which stops early and asks for more each time", () => {
  for (let seed = 1; seed <= 40; seed += 1) {
    const next = random(seed);
    const { stops, longest } = play({ seconds: 180, delay: () => 0.5 * next(), chrome: true, drift: true });
    const which = `seed ${seed}: ${stops}, ${longest} ms`;
    assert.ok(stops.length <= 3 && longest < 1000, which);
    assert.ok(stops.every((at) => at < 60), which);
  }
});

test("whatever the looks see of each piece, a network steady again brings the delay back", () => {
  for (const chrome of [true, false]) {
    for (let seed = 1; seed <= 40; seed += 1) {
      const next = random(seed);
      const delay = (t) => (t < 20 ? 0.5 : 0.02) * next();
      const { target } = play({ seconds: 240, delay, chrome, drift: true });
      assert.equal(target, MIN_TARGET, `seed ${seed}, Chrome ${chrome}`);
    }
  }
});

test("a network steady again brings the delay back", () => {
  for (const rateWorks of [true, false]) {
    const next = random(1);
    const { target, behind } = play({ seconds: 180, delay: (t) => (t < 20 ? 0.5 * next() : 0.01), rateWorks });
    assert.equal(target, MIN_TARGET);
    assert.ok(behind < 0.7, `${behind} s behind`);
  }
});

/** The control before the target could move (spec 20261210-141616-direct-link), for one range. */
function before(memory, { now, current, buffered, rate }) {
  const end = buffered[0][1];
  const ahead = end - current;
  const last = memory.last;
  if (last !== undefined && last.rate === 1.08) {
    const moved = (current - last.current) / ((now - last.now) / 1000);
    memory.slow = moved < 0.5 ? memory.slow : moved < 1.04 ? memory.slow + 1 : 0;
  } else {
    memory.slow = 0;
  }
  memory.ineffective ||= memory.slow >= 5;
  let action = { seek: null, rate };
  if (ahead > (memory.ineffective ? 0.55 : 1)) {
    action = { seek: Math.max(0, end - 0.3), rate: 1 };
    memory.slow = 0;
  } else if (memory.ineffective || ahead <= 0.3) {
    action = { seek: null, rate: 1 };
  } else if (ahead > 0.45) {
    action = { seek: null, rate: 1.08 };
  }
  memory.last = { now, current: action.seek ?? current, rate: action.rate };
  return action;
}

test("on a steady network every look does what it did before the target could move", () => {
  for (const rateWorks of [true, false]) {
    const seen = new Set();
    // The first second of the live comes at once, late: the faster rate, or the jump. Then up to 20 ms late.
    for (const start of [0.2, 0.5, 0.7, 0.8, 1.5]) {
      const next = random(1);
      const memory = { slow: 0, ineffective: false };
      const { stops } = play({
        seconds: 60,
        delay: (t) => (t === 0 ? start : 0.02 * next()),
        rateWorks,
        onLook: (look, { seek, rate }) => {
          assert.deepEqual({ seek, rate }, before(memory, look), `at ${look.now} ms`);
          seen.add(seek === null ? rate : "jump");
        },
      });
      assert.deepEqual(stops, []);
    }
    assert.ok(seen.has("jump") && seen.has(1) && seen.has(FAST_RATE));
  }
});
