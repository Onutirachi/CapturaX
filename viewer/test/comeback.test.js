// The ended page's return (src/comeback.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { COMEBACK_EVERY_MS, COMEBACK_FOR_MS, liveAgain, stillAsking } from "../dist/comeback.js";

test("a running live brings the page back", () => {
  assert.equal(liveAgain({ state: "live" }), true);
  assert.equal(liveAgain({ state: "minimized" }), true);
});

test("a restart, the old run's end or an unreadable body does not", () => {
  assert.equal(liveAgain({ state: "restarting" }), false);
  assert.equal(liveAgain({}), false);
  assert.equal(liveAgain(null), false);
  assert.equal(liveAgain("live"), false);
});

test("the page asks every 5 s for 30 minutes", () => {
  assert.equal(COMEBACK_EVERY_MS, 5000);
  assert.equal(stillAsking(0), true);
  assert.equal(stillAsking(COMEBACK_FOR_MS - 1), true);
  assert.equal(stillAsking(COMEBACK_FOR_MS), false);
});
