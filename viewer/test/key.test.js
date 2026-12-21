// The viewer key's request and answers (src/key.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { askKey, needsPassword } from "../dist/key.js";

const answers = (body, init) => async () => new Response(body, init);

test("only a status that says so needs a password", () => {
  assert.equal(needsPassword({ state: "live", password: true }), true);
  for (const status of [null, {}, { password: false }, { password: "true" }, "password"]) {
    assert.equal(needsPassword(status), false);
  }
});

test("the password goes in the body, never in the address", async () => {
  let sent;
  const answer = await askKey("çé 1", null, async (url, init) => {
    sent = { url, ...init };
    return new Response('{"key":"abc"}');
  });
  assert.deepEqual(answer, { kind: "key", key: "abc" });
  assert.equal(sent.url, "/api/key");
  assert.equal(sent.method, "POST");
  assert.equal(sent.body, "çé 1");
});

test("the key the browser has goes along", async () => {
  let sent;
  await askKey("", "a-b_c", async (url) => {
    sent = url;
    return new Response('{"key":"a-b_c"}');
  });
  assert.equal(sent, "/api/key?k=a-b_c");
});

test("each refusal has its meaning", async () => {
  assert.deepEqual(await askKey("x", null, answers(null, { status: 401 })), { kind: "wrong" });
  const wait = { status: 429, headers: { "Retry-After": "4" } };
  assert.deepEqual(await askKey("x", null, answers(null, wait)), { kind: "wait", ms: 4000 });
  assert.deepEqual(await askKey("x", null, answers(null, { status: 503 })), { kind: "wait", ms: 2000 });
  assert.deepEqual(await askKey("x", null, answers("no key")), { kind: "gone" });
  const down = async () => {
    throw new TypeError("network");
  };
  assert.deepEqual(await askKey("x", null, down), { kind: "gone" });
});

test("a password longer than the server takes is wrong without asking", async () => {
  let asked = 0;
  const post = async () => {
    asked += 1;
    return new Response(null, { status: 401 });
  };
  await askKey("a".repeat(256), null, post);
  assert.equal(asked, 1);
  assert.deepEqual(await askKey("é".repeat(129), null, post), { kind: "wrong" });
  assert.equal(asked, 1);
});
