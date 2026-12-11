// The viewer page (research R7): the language, then the screens. The player (T037) and the
// controls (T038) feed the screens through `feed`.

import { loadTexts, pickLanguage, text, type Texts } from "./lang.js";
import { screen, start, step, view, type Input, type Model } from "./screens.js";

let texts: Texts = {};
let model: Model = start;

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (found === null) {
    throw new Error(`the page has no #${id}`);
  }
  return found as T;
}

/** The texts into the page: `data-text` elements' content, `data-label` elements' label. */
function translate(): void {
  for (const node of document.querySelectorAll<HTMLElement>("[data-text]")) {
    node.textContent = text(texts, node.dataset.text ?? "");
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-label]")) {
    node.setAttribute("aria-label", text(texts, node.dataset.label ?? ""));
  }
}

/** Draws the current screen. */
function draw(): void {
  const current = screen(model);
  const shown = view(current, model.frame);
  document.body.dataset.screen = current;
  document.body.dataset.video = shown.video;
  element<HTMLVideoElement>("video").hidden = shown.video === "hidden";
  element("spinner").hidden = !shown.spinner;
  const message = element("message");
  message.hidden = shown.message === null;
  message.textContent = shown.message === null ? "" : text(texts, shown.message);
  element("password").hidden = !shown.password;
}

/** A change from the server or the player. */
export function feed(input: Input): void {
  model = step(model, input);
  draw();
}

async function main(): Promise<void> {
  const language = pickLanguage(navigator.languages ?? [navigator.language]);
  document.documentElement.lang = language;
  texts = await loadTexts(language);
  translate();
  draw();
}

void main();
