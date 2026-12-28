// The delay measurement aid's pure parts (src/debug.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { bestOffset, clockText, delayText } from "../dist/debug.js";

test("the offset comes from the shortest round trip, at its middle", () => {
  const trips = [
    { sent: 1000, received: 1100, pc: 6000 },
    // 20 ms round trip: the PC's 5530 at the page's 1030.
    { sent: 1020, received: 1040, pc: 5530 },
    { sent: 1200, received: 1260, pc: 5800 },
  ];
  assert.equal(bestOffset(trips), 4500);
  assert.equal(bestOffset([]), null);
});

test("the delay's line shows the target, but with the browser's own HLS", () => {
  assert.equal(delayText(0.312, 0.45, 1), "ahead 0.31 s  target 0.45 s  rate 1.00");
  assert.equal(delayText(2, null, 1), "ahead 2.00 s  rate 1.00");
});

test("the clock reads hours to milliseconds", () => {
  const ms = new Date(2026, 11, 11, 9, 5, 7, 42).getTime();
  assert.equal(clockText(ms), "09:05:07.042");
});
