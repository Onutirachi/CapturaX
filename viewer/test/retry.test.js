// The growing wait after a refusal and the updates opened again (src/retry.ts), on the compiled
// module with an invented event stream and simulated timers.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Updates, retryAfter, retryWait } from "../dist/retry.js";

test("the wait doubles from 1 s to 8 s", () => {
  assert.deepEqual([0, 1, 2, 3, 4, 50].map((n) => retryWait(n, 0, 0)), [1000, 2000, 4000, 8000, 8000, 8000]);
});

test("chance adds up to half and never goes under Retry-After", () => {
  assert.equal(retryWait(0, 2000, 0), 2000);
  assert.equal(retryWait(0, 2000, 1), 3000);
  assert.equal(retryWait(3, 2000, 1), 12_000);
  assert.equal(retryWait(1, 0, 0.5), 2500);
});

test("Retry-After is read in seconds", () => {
  const after = (value) => retryAfter(new Response(null, { headers: value === null ? {} : { "Retry-After": value } }));
  assert.equal(after("2"), 2000);
  assert.equal(after(null), 0);
  assert.equal(after("Wed, 21 Oct 2026 07:28:00 GMT"), 0);
});

const CONNECTING = 0;
const OPEN = 1;
const CLOSED = 2;

/** The updates, with probes that get `answers` in order (null: nobody answers; the last repeats). */
function rig(answers) {
  let now = 0;
  let id = 0;
  const timers = new Map();
  const seen = { sources: [], asked: [], states: [], refused: 0, aborted: 0 };
  const updates = new Updates("/api/events?k=k", {
    clock: {
      set: (run, ms) => (timers.set(++id, { at: now + ms, run }), id),
      clear: (timer) => timers.delete(timer),
    },
    open: () => {
      const listeners = {};
      const source = {
        readyState: CONNECTING,
        closed: false,
        addEventListener: (name, run) => (listeners[name] = run),
        close: () => (source.closed = true),
        fire: (name, readyState, data) => {
          source.readyState = readyState;
          listeners[name]({ data });
        },
      };
      seen.sources.push(source);
      return source;
    },
    ask: async (_, init) => {
      const answer = answers[Math.min(seen.asked.length, answers.length - 1)];
      seen.asked.push(now);
      init.signal.addEventListener("abort", () => (seen.aborted += 1));
      if (answer === null) {
        throw new TypeError("no answer");
      }
      return new Response(null, { status: answer[0], headers: answer[1] ?? {} });
    },
    random: () => 0,
    state: (state) => seen.states.push(state),
    refused: () => (seen.refused += 1),
  });
  const settle = () => new Promise((resolve) => setImmediate(resolve));
  const advance = async (ms) => {
    const until = now + ms;
    for (;;) {
      const next = [...timers].sort((a, b) => a[1].at - b[1].at)[0];
      if (next === undefined || next[1].at > until) {
        break;
      }
      timers.delete(next[0]);
      now = next[1].at;
      next[1].run();
      await settle();
    }
    now = until;
  };
  return { updates, seen, advance };
}

test("refused updates open again once accepted, and the end reaches the page, 10 of 10", async () => {
  for (let round = 0; round < 10; round += 1) {
    const full = [503, { "Retry-After": "2" }];
    const { seen, advance } = rig([full, [429, { "Retry-After": "2" }], null, [200]]);
    seen.sources[0].fire("open", OPEN);
    seen.sources[0].fire("error", CLOSED);
    await advance(60_000);
    assert.deepEqual(seen.asked, [1000, 3000, 7000, 15_000]);
    assert.equal(seen.aborted, 4, "a probe is dropped at its headers");
    assert.equal(seen.sources.length, 2);
    seen.sources[1].fire("open", OPEN);
    seen.sources[1].fire("state", OPEN, "ended");
    assert.deepEqual(seen.states, ["ended"]);
    // Accepted: the next refusal waits 1 s again.
    seen.sources[1].fire("error", CLOSED);
    await advance(1000);
    assert.equal(seen.asked.length, 5);
  }
});

test("a stream the server takes and drops at once keeps the waits growing", async () => {
  const { seen, advance } = rig([[200]]);
  for (const wait of [1000, 2000, 4000, 8000]) {
    const asked = seen.asked.length;
    seen.sources.at(-1).fire("error", CLOSED);
    await advance(wait - 1);
    assert.equal(seen.asked.length, asked);
    await advance(1);
    assert.equal(seen.asked.length, asked + 1);
  }
});

test("updates refused for the key leave it to the page, once", async () => {
  const { seen, advance } = rig([[403]]);
  seen.sources[0].fire("error", CLOSED);
  await advance(60_000);
  assert.equal(seen.refused, 1);
  assert.equal(seen.asked.length, 1);
  assert.equal(seen.sources.length, 1);
});

test("a break the browser mends by itself asks nothing", async () => {
  const { seen, advance } = rig([[200]]);
  seen.sources[0].fire("error", CONNECTING);
  await advance(60_000);
  assert.equal(seen.asked.length, 0);
  assert.equal(seen.sources.length, 1);
});

test("closing during a wait opens nothing", async () => {
  const { updates, seen, advance } = rig([[200]]);
  seen.sources[0].fire("error", CLOSED);
  updates.close();
  await advance(60_000);
  assert.equal(seen.asked.length, 0);
  assert.equal(seen.sources.length, 1);
});

test("closing during a probe opens nothing and refuses nothing", async () => {
  for (const answer of [[200], [403], [503], null]) {
    const { updates, seen, advance } = rig([answer]);
    seen.sources[0].fire("error", CLOSED);
    const waiting = advance(1000);
    updates.close();
    await waiting;
    await advance(60_000);
    assert.equal(seen.sources.length, 1);
    assert.equal(seen.refused, 0);
    assert.equal(seen.asked.length, 1);
  }
});
