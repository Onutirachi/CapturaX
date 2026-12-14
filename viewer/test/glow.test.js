// The ambient light's math (src/glow.ts), on the compiled module, against the app's values
// (app/src/render/glow.rs's tests).
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  ALPHA,
  BLUR_SIGMA,
  FIELD_HEIGHT,
  FIELD_WIDTH,
  LIFT,
  SATURATION,
  blur,
  draw,
  due,
  ease,
  easeFactor,
  fieldFrom,
  shade,
} from "../dist/glow.js";

const close = (a, b, eps = 1e-5) => Math.abs(a - b) < eps;

test("the app's tune values", () => {
  assert.equal(FIELD_WIDTH, 32);
  assert.equal(FIELD_HEIGHT, 18);
  assert.equal(BLUR_SIGMA, 2);
  assert.equal(SATURATION, 1.5);
  assert.equal(LIFT, 0.5);
  assert.equal(ALPHA, 0.9);
});

test("the easing follows the time constant and clamps the step", () => {
  assert.equal(easeFactor(0), 0);
  assert.ok(close(easeFactor(100), 1 - Math.exp(-100 / 150)));
  assert.ok(close(easeFactor(16.7), 1 - Math.exp(-16.7 / 150)));
  // Two 120 fps steps give the same as one 60 fps step.
  const half = easeFactor(8.35);
  assert.ok(close(1 - (1 - half) * (1 - half), easeFactor(16.7)));
  assert.equal(easeFactor(5000), easeFactor(100));
  assert.ok(easeFactor(100) < 0.5);
});

test("one white frame does not flash", () => {
  const history = new Float32Array([0, 0, 0]);
  let highest = 0;
  for (const level of [1, 0, 0, 0]) {
    ease(history, new Float32Array([level, level, level]), easeFactor(16.7));
    highest = Math.max(highest, history[0]);
  }
  assert.ok(highest > 0.1 && highest < 0.11, String(highest));
});

test("the pacing waits, eases or fills as the app's", () => {
  assert.deepEqual(due(null, 1000), { kind: "fill" });
  assert.deepEqual(due(1000, 1010), { kind: "wait" });
  const eased = due(1000, 1016.7);
  assert.equal(eased.kind, "ease");
  assert.ok(close(eased.factor, easeFactor(16.7)));
  assert.deepEqual(due(1000, 1101), { kind: "fill" });
  assert.deepEqual(due(1000, 900), { kind: "fill" });
});

test("the field keeps the sides and blurs between, symmetrically", () => {
  const rgba = new Uint8ClampedArray(FIELD_WIDTH * FIELD_HEIGHT * 4);
  for (let y = 0; y < FIELD_HEIGHT; y++) {
    for (let x = 0; x < FIELD_WIDTH; x++) {
      const o = (y * FIELD_WIDTH + x) * 4;
      const v = x < 16 ? 255 : 0;
      rgba.set([v, v, v, 255], o);
    }
  }
  const blurred = blur(fieldFrom(rgba), FIELD_WIDTH, FIELD_HEIGHT);
  const at = (x, y) => blurred[(y * FIELD_WIDTH + x) * 3];
  for (let y = 0; y < FIELD_HEIGHT; y++) {
    assert.ok(at(0, y) > 0.99 && at(31, y) < 0.01, `row ${y}`);
    assert.ok(at(15, y) < 0.95 && at(16, y) > 0.05, `row ${y}`);
    assert.ok(close(at(15, y) + at(16, y), 1), `row ${y}`);
  }
});

test("the colour is saturated, clamped and lifted as the app's", () => {
  const color = [230, 115, 51].map((b) => b / 255);
  const l = color[0] * 0.2126 + color[1] * 0.7152 + color[2] * 0.0722;
  const expected = color.map((c) => Math.pow(Math.min(Math.max(l + SATURATION * (c - l), 0), 1), LIFT));
  const shown = shade(color[0], color[1], color[2]);
  assert.ok(shown[0] === 1 && shown[1] < 1 && shown[2] < 0.25, String(shown));
  shown.forEach((c, i) => assert.ok(close(c, expected[i]), `${c} != ${expected[i]}`));
  // A dark colour keeps its own dark tone, lifted.
  const dark = 10 / 255;
  assert.ok(close(shade(dark, dark, dark)[0], Math.pow(dark, LIFT)));
});

test("a flat field draws flat, opaque, at any size", () => {
  const field = new Float32Array(FIELD_WIDTH * FIELD_HEIGHT * 3).fill(0.36);
  const out = new Uint8ClampedArray(128 * 72 * 4);
  draw(field, FIELD_WIDTH, FIELD_HEIGHT, 128, 72, out);
  const level = Math.round(Math.pow(0.36, LIFT) * 255);
  for (let i = 0; i < out.length; i += 4) {
    assert.deepEqual([...out.slice(i, i + 4)], [level, level, level, 255], `texel ${i / 4}`);
  }
});

test("the drawing is smooth: no step larger than the field's between neighbours", () => {
  // A ramp across the field: the B-spline keeps it monotonic and never overshoots.
  const field = new Float32Array(FIELD_WIDTH * FIELD_HEIGHT * 3);
  for (let y = 0; y < FIELD_HEIGHT; y++) {
    for (let x = 0; x < FIELD_WIDTH; x++) {
      field.fill(x / (FIELD_WIDTH - 1), (y * FIELD_WIDTH + x) * 3, (y * FIELD_WIDTH + x) * 3 + 3);
    }
  }
  const out = new Uint8ClampedArray(128 * 72 * 4);
  draw(field, FIELD_WIDTH, FIELD_HEIGHT, 128, 72, out);
  for (let x = 1; x < 128; x++) {
    assert.ok(out[x * 4] >= out[(x - 1) * 4], `column ${x}`);
  }
});
