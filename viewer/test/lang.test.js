// The language pick and the texts (src/lang.ts), on the compiled module.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { loadTexts, pickLanguage, text } from "../dist/lang.js";

test("Portuguese of any region is pt-BR", () => {
  for (const tag of ["pt-BR", "pt", "pt-PT", "PT-br", "pt_BR"]) {
    assert.equal(pickLanguage([tag]), "pt-BR", tag);
  }
});

test("English and anything else is en", () => {
  for (const list of [["en-US"], ["en"], ["fr-FR"], ["es", "de"], []]) {
    assert.equal(pickLanguage(list), "en", list.join(","));
  }
});

test("the first known language of the list wins", () => {
  assert.equal(pickLanguage(["fr", "pt-BR", "en"]), "pt-BR");
  assert.equal(pickLanguage(["de", "en-GB", "pt-BR"]), "en");
  assert.equal(pickLanguage(["ptx", "en"]), "en");
});

test("both files have the same keys, every value a text", () => {
  const read = (name) => JSON.parse(readFileSync(new URL(`../lang/${name}.json`, import.meta.url), "utf8"));
  const en = read("en");
  const pt = read("pt-BR");
  assert.deepEqual(Object.keys(pt).sort(), Object.keys(en).sort());
  for (const texts of [en, pt]) {
    for (const [key, value] of Object.entries(texts)) {
      assert.equal(typeof value, "string", key);
      assert.ok(value.length > 0, key);
    }
  }
});

test("the texts are loaded from /lang/<language>.json", async () => {
  const asked = [];
  const get = async (url) => {
    asked.push(url);
    return new Response(JSON.stringify({ ended: "Transmissão encerrada", count: 3 }));
  };
  const texts = await loadTexts("pt-BR", get);
  assert.deepEqual(asked, ["/lang/pt-BR.json"]);
  assert.equal(text(texts, "ended"), "Transmissão encerrada");
  // A value that is not a text is left out; a missing key reads as itself.
  assert.equal(text(texts, "count"), "count");
  assert.equal(text(texts, "watch"), "watch");
  assert.equal(text(texts, "toString"), "toString");
});

test("texts that cannot be loaded are empty", async () => {
  const answers = [
    async () => new Response("nope", { status: 404 }),
    async () => new Response("{not json"),
    async () => new Response("[1, 2]"),
    async () => new Response("null"),
    async () => {
      throw new TypeError("network");
    },
  ];
  for (const get of answers) {
    assert.deepEqual(await loadTexts("en", get), {});
  }
});

test("every text the page and its scripts use is in the files", () => {
  const en = JSON.parse(readFileSync(new URL("../lang/en.json", import.meta.url), "utf8"));
  const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
  const used = [...html.matchAll(/data-(?:text|label|title)="([^"]+)"/g)].map((m) => m[1]);
  // The scripts' own: the dock's labels and the theme's names.
  used.push("mute", "unmute", "muted", "ambient", "fullscreen", "exit-fullscreen", "settings");
  used.push("theme-auto", "theme-dark", "theme-light");
  for (const key of used) {
    assert.ok(key in en, key);
  }
});
