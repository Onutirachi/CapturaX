// The live edge control (src/edge.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { FAST_RATE, PERIOD_MS, SLOW_TICKS, fresh, steer } from "../dist/edge.js";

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

test("more than 10 s behind is removed", () => {
  assert.equal(steer(fresh, sample({ current: 15, buffered: [[0, 15.3]] })).action.removeBefore, 5);
  assert.equal(steer(fresh, sample({ current: 9, buffered: [[0, 9.3]] })).action.removeBefore, null);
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
