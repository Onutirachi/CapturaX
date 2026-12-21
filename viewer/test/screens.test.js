// The page's screens (src/screens.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { leavesVideoFullscreen, screen, start, step, view } from "../dist/screens.js";

const state = (s) => ({ kind: "state", state: s });

/** The screen after feeding `inputs` from the start. */
function after(...inputs) {
  return screen(inputs.reduce(step, start));
}

test("the page starts connecting", () => {
  assert.equal(screen(start), "connecting");
  assert.equal(after(state("live")), "connecting");
  assert.equal(after({ kind: "playing" }), "connecting");
});

test("live and frames play", () => {
  assert.equal(after(state("live"), { kind: "playing" }), "playing");
  assert.equal(after({ kind: "playing" }, state("live")), "playing");
  assert.equal(after(state("live"), { kind: "playing" }, { kind: "stalled" }), "connecting");
});

test("minimized shows over the last frame, then plays again", () => {
  const minimized = [state("live"), { kind: "playing" }, state("minimized")];
  assert.equal(after(...minimized), "minimized");
  assert.equal(after(...minimized, state("live")), "playing");
});

test("an Apply shows the spinner until frames come again", () => {
  const restarting = [state("live"), { kind: "playing" }, state("restarting")];
  assert.equal(after(...restarting), "restarting");
  // The player refetches at live: connecting until the new run's frames play.
  assert.equal(after(...restarting, state("live")), "connecting");
  assert.equal(after(...restarting, state("live"), { kind: "playing" }), "playing");
});

test("a full live shows Live full until frames play", () => {
  assert.equal(after(state("live"), { kind: "full" }), "full");
  assert.equal(after(state("live"), { kind: "full" }, state("minimized")), "full");
  assert.equal(after(state("live"), { kind: "full" }, { kind: "playing" }), "playing");
});

test("a revoked key asks for the password until a key is minted", () => {
  const locked = [state("live"), { kind: "playing" }, state("password")];
  assert.equal(after(...locked), "password");
  assert.equal(after(...locked, { kind: "playing" }, state("live")), "password");
  assert.equal(after(...locked, { kind: "unlocked" }), "connecting");
  assert.equal(after(...locked, { kind: "unlocked" }, { kind: "playing" }), "playing");
});

test("ended is final", () => {
  for (const before of [[], [state("live"), { kind: "playing" }], [state("password")], [{ kind: "full" }]]) {
    assert.equal(after(...before, state("ended")), "ended");
  }
  const ended = [state("live"), state("ended")];
  for (const input of [state("live"), state("restarting"), { kind: "playing" }, { kind: "unlocked" }, { kind: "unsupported" }]) {
    assert.equal(after(...ended, input), "ended");
  }
});

test("unsupported is final, even at the end", () => {
  const unsupported = [{ kind: "unsupported" }];
  for (const input of [state("live"), { kind: "playing" }, state("password"), { kind: "full" }]) {
    assert.equal(after(...unsupported, input), "unsupported");
  }
  assert.equal(after(...unsupported, state("ended")), "unsupported");
});

test("another tab takes the live until Watch here", () => {
  const before = [[], [state("live"), { kind: "playing" }], [{ kind: "full" }], [state("ended")], [{ kind: "unsupported" }]];
  for (const inputs of before) {
    const taken = [...inputs, { kind: "elsewhere" }];
    assert.equal(after(...taken), "elsewhere");
    for (const input of [state("live"), state("ended"), { kind: "playing" }, { kind: "unlocked" }]) {
      assert.equal(after(...taken, input), "elsewhere");
    }
    assert.deepEqual([...taken, { kind: "here" }].reduce(step, start), start);
  }
  assert.equal(after(state("live"), { kind: "playing" }, { kind: "here" }), "playing");
});

test("each screen's view", () => {
  const cases = [
    ["connecting", false, { message: null, spinner: true, video: "hidden", password: false, elsewhere: false }],
    ["connecting", true, { message: null, spinner: true, video: "last", password: false, elsewhere: false }],
    ["playing", true, { message: null, spinner: false, video: "live", password: false, elsewhere: false }],
    ["minimized", true, { message: "minimized", spinner: false, video: "last", password: false, elsewhere: false }],
    ["minimized", false, { message: "minimized", spinner: false, video: "hidden", password: false, elsewhere: false }],
    ["restarting", true, { message: null, spinner: true, video: "last", password: false, elsewhere: false }],
    ["full", true, { message: "full", spinner: false, video: "hidden", password: false, elsewhere: false }],
    ["password", true, { message: null, spinner: false, video: "hidden", password: true, elsewhere: false }],
    ["ended", true, { message: "ended", spinner: false, video: "hidden", password: false, elsewhere: false }],
    ["elsewhere", true, { message: null, spinner: false, video: "hidden", password: false, elsewhere: true }],
    ["unsupported", false, { message: "unsupported", spinner: false, video: "hidden", password: false, elsewhere: false }],
  ];
  for (const [name, frame, expected] of cases) {
    assert.deepEqual(view(name, frame), expected, `${name} ${frame}`);
  }
});

test("a frame once shown stays under the later screens", () => {
  const model = [state("live"), { kind: "playing" }, state("restarting")].reduce(step, start);
  assert.equal(model.frame, true);
  assert.equal(view(screen(model), model.frame).video, "last");
});

test("the iPhone's video fullscreen ends where the video hides, and stays over the last frame", () => {
  const screens = ["connecting", "playing", "minimized", "restarting", "full", "password", "ended", "elsewhere", "unsupported"];
  const leaves = screens.filter((s) => leavesVideoFullscreen(view(s, true)));
  assert.deepEqual(leaves, ["full", "password", "ended", "elsewhere", "unsupported"]);
  assert.equal(leavesVideoFullscreen(view("connecting", false)), true);
});
