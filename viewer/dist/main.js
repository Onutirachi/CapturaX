// The viewer page (research R7): the language, then the screens. The player (T037) and the
// controls (T038) feed the screens through `feed`.
import { loadTexts, pickLanguage, text } from "./lang.js";
import { screen, start, step, view } from "./screens.js";
let texts = {};
let model = start;
function element(id) {
    const found = document.getElementById(id);
    if (found === null) {
        throw new Error(`the page has no #${id}`);
    }
    return found;
}
/** The texts into the page: `data-text` elements' content, `data-label` elements' label. */
function translate() {
    for (const node of document.querySelectorAll("[data-text]")) {
        node.textContent = text(texts, node.dataset.text ?? "");
    }
    for (const node of document.querySelectorAll("[data-label]")) {
        node.setAttribute("aria-label", text(texts, node.dataset.label ?? ""));
    }
}
/** Draws the current screen. */
function draw() {
    const current = screen(model);
    const shown = view(current, model.frame);
    document.body.dataset.screen = current;
    document.body.dataset.video = shown.video;
    element("video").hidden = shown.video === "hidden";
    element("spinner").hidden = !shown.spinner;
    const message = element("message");
    message.hidden = shown.message === null;
    message.textContent = shown.message === null ? "" : text(texts, shown.message);
    element("password").hidden = !shown.password;
}
/** A change from the server or the player. */
export function feed(input) {
    model = step(model, input);
    draw();
}
async function main() {
    const language = pickLanguage(navigator.languages ?? [navigator.language]);
    document.documentElement.lang = language;
    texts = await loadTexts(language);
    translate();
    draw();
}
void main();
