// The dock's slider popover timing (src/popover.ts), on the compiled module with a fake clock.
import { test } from "node:test";
import assert from "node:assert/strict";
import { CLOSE_AFTER_MS, HOLD_MS, OPEN_AFTER_MS, Popover, keyValue } from "../dist/popover.js";

/** A clock moved by hand. */
function fakeClock() {
  let now = 0;
  let next = 1;
  const timers = new Map();
  return {
    set(run, ms) {
      const id = next++;
      timers.set(id, { at: now + ms, run });
      return id;
    },
    clear(id) {
      timers.delete(id);
    },
    advance(ms) {
      const until = now + ms;
      for (;;) {
        const due = [...timers.entries()].filter(([, t]) => t.at <= until).sort((a, b) => a[1].at - b[1].at)[0];
        if (due === undefined) {
          break;
        }
        timers.delete(due[0]);
        now = due[1].at;
        due[1].run();
      }
      now = until;
    },
  };
}

function rig() {
  const clock = fakeClock();
  const seen = [];
  let toggles = 0;
  const popover = new Popover(clock, (open) => seen.push(open), () => toggles++);
  return { clock, popover, seen, toggles: () => toggles };
}

test("resting on the button opens it after 300 ms", () => {
  const { clock, popover, seen } = rig();
  popover.enter();
  clock.advance(OPEN_AFTER_MS - 1);
  assert.equal(popover.open, false);
  clock.advance(1);
  assert.equal(popover.open, true);
  assert.deepEqual(seen, [true]);
});

test("passing over the button does not open it", () => {
  const { clock, popover, seen } = rig();
  popover.enter();
  clock.advance(200);
  popover.leave();
  clock.advance(1000);
  assert.equal(popover.open, false);
  assert.deepEqual(seen, []);
});

test("it closes 400 ms after the pointer leaves, and stays if it comes back", () => {
  const { clock, popover } = rig();
  popover.enter();
  clock.advance(OPEN_AFTER_MS);
  popover.leave();
  clock.advance(CLOSE_AFTER_MS - 1);
  assert.equal(popover.open, true);
  // Back on the popover in time: it stays.
  popover.enter();
  clock.advance(1000);
  assert.equal(popover.open, true);
  popover.leave();
  clock.advance(CLOSE_AFTER_MS);
  assert.equal(popover.open, false);
});

test("a tap opens it until a tap outside", () => {
  const { clock, popover, toggles } = rig();
  popover.touchDown();
  clock.advance(100);
  popover.touchUp();
  assert.equal(popover.open, true);
  assert.equal(toggles(), 0);
  popover.leave();
  clock.advance(5000);
  assert.equal(popover.open, true);
  popover.outside();
  assert.equal(popover.open, false);
});

test("a 500 ms hold toggles without opening it", () => {
  const { clock, popover, toggles } = rig();
  popover.touchDown();
  clock.advance(HOLD_MS - 1);
  assert.equal(toggles(), 0);
  clock.advance(1);
  assert.equal(toggles(), 1);
  popover.touchUp();
  assert.equal(popover.open, false);
  // A cancelled touch is neither.
  popover.touchDown();
  clock.advance(100);
  popover.touchCancel();
  clock.advance(1000);
  assert.equal(toggles(), 1);
  assert.equal(popover.open, false);
});

test("a click outside does not close one opened by the mouse", () => {
  const { clock, popover } = rig();
  popover.enter();
  clock.advance(OPEN_AFTER_MS);
  popover.outside();
  assert.equal(popover.open, true);
});

test("the keyboard focus opens it and its leaving closes it", () => {
  const { popover } = rig();
  popover.focus();
  assert.equal(popover.open, true);
  popover.blur();
  assert.equal(popover.open, false);
});

test("closing stops a pending opening", () => {
  const { clock, popover } = rig();
  popover.enter();
  popover.close();
  clock.advance(1000);
  assert.equal(popover.open, false);
});

test("the keys move the value", () => {
  assert.equal(keyValue("ArrowRight", 50), 55);
  assert.equal(keyValue("ArrowUp", 98), 100);
  assert.equal(keyValue("ArrowLeft", 3), 0);
  assert.equal(keyValue("ArrowDown", 50), 45);
  assert.equal(keyValue("Home", 50), 0);
  assert.equal(keyValue("End", 50), 100);
  assert.equal(keyValue("Enter", 50), null);
});
