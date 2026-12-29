// The player's tries when the stream is refused (src/player.ts), on the compiled module with an
// invented server and simulated timers. The statuses and `Retry-After` are crates/live's
// (server.rs `admit`, `answer`, `stream`).
import { test } from "node:test";
import assert from "node:assert/strict";
import { Player } from "../dist/player.js";

const settle = () => new Promise((resolve) => setImmediate(resolve));

/** A player whose fetches get `answers` in order (the last one repeats). */
function rig(answers, { hls = false } = {}) {
  let now = 0;
  let id = 0;
  const timers = new Map();
  const asked = [];
  const told = [];
  globalThis.window = {
    setTimeout: (run, ms) => (timers.set(++id, { at: now + ms, run }), id),
    clearTimeout: (timer) => timers.delete(timer),
    setInterval: () => ++id,
    clearInterval: (timer) => timers.delete(timer),
  };
  globalThis.document = { addEventListener() {} };
  // No codec is supported: a stream that is accepted tells `opened`, then `unsupported`.
  globalThis.MediaSource = class {
    static isTypeSupported() {
      return false;
    }
  };
  globalThis.fetch = async () => {
    const [status, headers = {}, body = null] = answers[Math.min(asked.length, answers.length - 1)];
    asked.push(now);
    return new Response(body, { status, headers });
  };
  const video = {
    addEventListener() {},
    canPlayType: () => (hls ? "maybe" : ""),
    play: async () => undefined,
  };
  const events = new Proxy({}, { get: (_, name) => () => told.push(name) });
  const player = new Player(video, "k", hls, events);
  /** Runs what is due within `ms`. */
  const advance = async (ms) => {
    const until = now + ms;
    await settle();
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
  return { player, video, asked, told, advance };
}

const waits = (asked) => asked.slice(1).map((at, i) => at - asked[i]);

for (const [name, refusal] of [
  ["restarting", [503]],
  ["a full server", [503, { "Retry-After": "2" }]],
  ["too many requests", [429, { "Retry-After": "2" }]],
]) {
  for (const hls of [false, true]) {
    test(`${name}: the ${hls ? "playlist" : "stream"} is asked for again until it is given, 10 of 10`, async () => {
      for (let round = 0; round < 10; round += 1) {
        const { player, video, asked, told, advance } = rig([...Array(5).fill(refusal), [200, {}, "x"]], { hls });
        player.start();
        await advance(60_000);
        assert.equal(told.filter((event) => event === "opened").length, 1);
        assert.equal(asked.length, 6);
        assert.equal(told[0], "stalled");
        assert.equal(video.src === undefined, !hls, "only an accepted playlist goes to the video");
        const least = refusal[1] === undefined ? [1000, 2000, 4000, 8000, 8000] : [2000, 2000, 4000, 8000, 8000];
        waits(asked).forEach((wait, i) => {
          assert.ok(wait >= least[i] && wait <= least[i] * 1.5, `wait ${i}: ${wait}`);
        });
      }
    });
  }
}

test("an accepted stream starts the waits again", async () => {
  const { player, asked, advance } = rig([[503], [200, {}, "x"], [503], [503]], { hls: true });
  player.start();
  await advance(2_000);
  assert.equal(asked.length, 2);
  // A later run is refused: 1 s again, not 2.
  player.start();
  await advance(1_600);
  assert.equal(asked.length, 4);
});

test("stopping ends the tries, and a start asks at once", async () => {
  const { player, asked, advance } = rig([[503]]);
  player.start();
  await advance(500);
  player.stop();
  await advance(60_000);
  assert.equal(asked.length, 1);
  player.start();
  await advance(0);
  assert.equal(asked.length, 2);
});

test("a live at its viewer limit is still asked every 5 s", async () => {
  const { player, asked, told, advance } = rig([[403, {}, '{"full":true}']]);
  player.start();
  await advance(20_000);
  assert.deepEqual(asked, [0, 5000, 10_000, 15_000, 20_000]);
  assert.equal(told[0], "full");
});

test("a refused key is the page's", async () => {
  const { player, asked, told, advance } = rig([[403]]);
  player.start();
  await advance(60_000);
  assert.equal(asked.length, 1);
  assert.deepEqual(told, ["refused"]);
});
