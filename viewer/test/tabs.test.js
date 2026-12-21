// One tab per browser (src/tabs.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readClaim, startTabs, yields } from "../dist/tabs.js";

test("the last tab to start wins", () => {
  const first = { at: 1000, tab: "b" };
  const second = { at: 2000, tab: "a" };
  assert.equal(yields(first, second), true);
  assert.equal(yields(second, first), false);
});

test("two tabs starting together leave exactly one playing", () => {
  const a = { at: 1000, tab: "a" };
  const b = { at: 1000, tab: "b" };
  assert.notEqual(yields(a, b), yields(b, a));
});

test("a tab holding nothing gives way", () => {
  assert.equal(yields(null, { at: 0, tab: "a" }), true);
});

test("only a claim is read as one", () => {
  assert.deepEqual(readClaim({ at: 5, tab: "a", more: 1 }), { at: 5, tab: "a" });
  for (const data of [null, undefined, "x", {}, { at: "5", tab: "a" }, { at: 5 }]) {
    assert.equal(readClaim(data), null);
  }
});

test("a claim reaches the other tabs and not its own", async (t) => {
  // Node waits for an open channel to close; the page never closes its own.
  const Channel = globalThis.BroadcastChannel;
  t.after(() => (globalThis.BroadcastChannel = Channel));
  globalThis.BroadcastChannel = class extends Channel {
    constructor(name) {
      super(name);
      this.unref();
    }
  };
  const heard = { a: [], b: [] };
  const a = startTabs((claim) => heard.a.push(claim));
  startTabs((claim) => heard.b.push(claim));
  const mine = a();
  while (heard.b.length === 0) {
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.deepEqual(heard, { a: [], b: [mine] });
});
