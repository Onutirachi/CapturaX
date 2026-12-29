// What goes into the SourceBuffer (src/append.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { JOIN_MAX, freeBefore, takeJoined } from "../dist/append.js";

const full = new DOMException("full", "QuotaExceededError");
const refusal = (over) => ({ error: full, again: false, current: 5, start: 2, ...over });

test("an empty queue gives nothing", () => {
  assert.equal(takeJoined([]), null);
});

test("one piece goes as it is", () => {
  const piece = new Uint8Array([1, 2]);
  const queue = [piece];
  assert.equal(takeJoined(queue), piece);
  assert.equal(queue.length, 0);
});

test("everything queued goes in one append, in order", () => {
  const queue = [new Uint8Array([1, 2]), new Uint8Array([3]), new Uint8Array([4, 5])];
  assert.deepEqual(takeJoined(queue), new Uint8Array([1, 2, 3, 4, 5]));
  assert.equal(queue.length, 0);
});

test("an append joins up to 1 MB and leaves the rest queued", () => {
  const queue = [new Uint8Array(JOIN_MAX - 10), new Uint8Array(10), new Uint8Array(1)];
  assert.equal(takeJoined(queue).length, JOIN_MAX);
  assert.equal(queue.length, 1);
  assert.equal(takeJoined(queue).length, 1);
  assert.equal(takeJoined(queue), null);
});

test("a piece over 1 MB goes alone", () => {
  const large = new Uint8Array(JOIN_MAX + 1);
  const queue = [new Uint8Array(1), large, new Uint8Array(1)];
  assert.equal(takeJoined(queue).length, 1);
  assert.equal(takeJoined(queue), large);
  assert.equal(takeJoined(queue).length, 1);
});

test("a full buffer is freed of what is more than 1 s behind", () => {
  assert.equal(freeBefore(refusal()), 4);
});

test("a second refusal in a row loads again", () => {
  assert.equal(freeBefore(refusal({ again: true })), null);
});

test("any other error loads again", () => {
  assert.equal(freeBefore(refusal({ error: new DOMException("closed", "InvalidStateError") })), null);
  assert.equal(freeBefore(refusal({ error: undefined })), null);
});

test("a full buffer with nothing older than 1 s loads again", () => {
  assert.equal(freeBefore(refusal({ start: 4 })), null);
  assert.equal(freeBefore(refusal({ current: 0.5, start: 0 })), null);
  assert.equal(freeBefore(refusal({ start: null })), null);
});
