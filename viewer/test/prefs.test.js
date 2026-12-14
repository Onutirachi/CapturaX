// The viewer's own choices (src/prefs.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  DEFAULT_INTENSITY,
  readAmbient,
  readIntensity,
  readPrefs,
  shownLook,
  shownTheme,
  writePrefs,
} from "../dist/prefs.js";

const app = { background: "black", watermark: false, shadow: "ambient" };

test("nothing kept follows the app and the browser", () => {
  assert.deepEqual(readPrefs(null), {});
  assert.deepEqual(shownLook(app, {}), app);
  assert.equal(shownTheme({}), "auto");
});

test("the viewer's choices win over the app's look, one by one", () => {
  assert.deepEqual(shownLook(app, { background: "theme" }), { background: "theme", watermark: false, shadow: "ambient" });
  assert.deepEqual(shownLook(app, { watermark: true, shadow: "off" }), { background: "black", watermark: true, shadow: "off" });
  assert.equal(shownTheme({ theme: "light" }), "light");
});

test("what is kept is read back", () => {
  const prefs = { theme: "dark", background: "theme", shadow: "always", watermark: false };
  assert.deepEqual(readPrefs(writePrefs(prefs)), prefs);
});

test("what cannot be read is left out", () => {
  assert.deepEqual(readPrefs("{not json"), {});
  assert.deepEqual(readPrefs("3"), {});
  assert.deepEqual(readPrefs("null"), {});
  assert.deepEqual(
    readPrefs(JSON.stringify({ theme: "blue", background: "red", shadow: 1, watermark: "yes", extra: true })),
    {},
  );
  assert.deepEqual(readPrefs(JSON.stringify({ theme: "light", shadow: "nope" })), { theme: "light" });
});

test("the ambient light is on and at full intensity unless kept otherwise", () => {
  assert.equal(readAmbient(null), true);
  assert.equal(readAmbient("0"), false);
  assert.equal(readAmbient("1"), true);
  assert.equal(DEFAULT_INTENSITY, 100);
  assert.equal(readIntensity(null), 100);
  assert.equal(readIntensity("40"), 40);
  assert.equal(readIntensity("0"), 0);
  assert.equal(readIntensity("250"), 100);
  assert.equal(readIntensity("-5"), 100);
  assert.equal(readIntensity("4.5"), 100);
  assert.equal(readIntensity(""), 100);
});
