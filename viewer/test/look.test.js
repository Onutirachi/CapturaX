// The look around the video (src/look.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { defaultLook, fitBox, readLook } from "../dist/look.js";

test("the status's look is read as given", () => {
  const status = { state: "live", password: false, look: { background: "black", watermark: false, shadow: "ambient" } };
  assert.deepEqual(readLook(status), { background: "black", watermark: false, shadow: "ambient" });
  assert.deepEqual(readLook({ look: { background: "theme", watermark: true, shadow: "off" } }), {
    background: "theme",
    watermark: true,
    shadow: "off",
  });
});

test("what cannot be read is the app's default", () => {
  assert.deepEqual(readLook(null), defaultLook);
  assert.deepEqual(readLook({}), defaultLook);
  assert.deepEqual(readLook({ look: "x" }), defaultLook);
  assert.deepEqual(readLook({ look: { background: "red", watermark: "yes", shadow: 3 } }), defaultLook);
});

test("the video's box fits its picture whole in the stage", () => {
  assert.deepEqual(fitBox(1600, 900, 1920, 1080), { width: 1600, height: 900 });
  // Wider stage: bars at the sides.
  assert.deepEqual(fitBox(2000, 900, 1920, 1080), { width: 1600, height: 900 });
  // Taller stage (a phone held upright): bars above and below.
  assert.deepEqual(fitBox(390, 844, 1920, 1080), { width: 390, height: 219 });
  // No picture yet: the whole stage.
  assert.deepEqual(fitBox(800, 600, 0, 0), { width: 800, height: 600 });
});
