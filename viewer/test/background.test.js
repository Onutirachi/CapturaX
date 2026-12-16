// Stopping in the background (src/background.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { Background, STOP_AFTER_MS } from "../dist/background.js";

const seen = { hidden: false, silent: true, floating: false };
const unseen = { hidden: true, silent: true, floating: false };

function setup() {
  const log = [];
  let due = null;
  const clock = {
    set: (run, ms) => {
      assert.equal(ms, STOP_AFTER_MS);
      assert.equal(due, null, "one timer at a time");
      due = run;
      return 1;
    },
    clear: () => (due = null),
  };
  const page = new Background(clock, () => log.push("stop"), () => log.push("play"));
  const pass = () => {
    const run = due;
    due = null;
    run?.();
  };
  return { page, log, pass, waiting: () => due !== null };
}

test("30 s in the background without sound stop the page; in front it plays again", () => {
  const { page, log, pass } = setup();
  page.look(unseen);
  page.look(unseen);
  assert.deepEqual(log, []);
  pass();
  assert.equal(page.stopped, true);
  page.look(unseen);
  assert.deepEqual(log, ["stop"]);
  page.look(seen);
  page.look(seen);
  assert.equal(page.stopped, false);
  assert.deepEqual(log, ["stop", "play"]);
});

test("a quick look at another tab changes nothing", () => {
  const { page, log, waiting } = setup();
  page.look(unseen);
  page.look(seen);
  assert.equal(waiting(), false);
  assert.deepEqual(log, []);
});

test("a page heard, or seen in picture-in-picture, goes on", () => {
  const { page, waiting } = setup();
  page.look({ ...unseen, silent: false });
  page.look({ ...unseen, floating: true });
  assert.equal(waiting(), false);
});

test("the sound turned off in the background starts the wait, turned on ends the stop", () => {
  const { page, log, pass } = setup();
  page.look({ ...unseen, silent: false });
  page.look(unseen);
  pass();
  page.look({ ...unseen, silent: false });
  assert.deepEqual(log, ["stop", "play"]);
});
