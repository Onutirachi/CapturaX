// The growing wait after a refusal (src/retry.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { retryAfter, retryWait } from "../dist/retry.js";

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
