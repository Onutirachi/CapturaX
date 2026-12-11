// The viewer page (research R7): the language, a viewer key (`POST /api/key`), then the server's
// state over `/api/events` driving the screens and the player: `live` plays (again), `restarting`
// stops the read over the last frame until the next `live`, `ended` stops it for good. The
// controls and the app's look (FR-026, FR-027) around the video.
import { Ambient } from "./ambient.js";
import { startControls } from "./controls.js";
import { startDebug } from "./debug.js";
import { loadTexts, pickLanguage, text } from "./lang.js";
import { defaultLook, fitBox, readLook } from "./look.js";
import { Player } from "./player.js";
import { screen, start, step, view } from "./screens.js";
let texts = {};
let model = start;
let player = null;
let events = null;
/** The player was started for the current run (`live` or `minimized` seen since the last stop). */
let playerRunning = false;
/** A refused key is minted again after this long. */
const KEY_RETRY_MS = 2000;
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
/** The app's look on the page: the background, the watermark and the shadow (style.css). */
function showLook(look) {
    document.body.dataset.background = look.background;
    document.body.dataset.watermark = look.watermark ? "on" : "off";
    document.body.dataset.shadow = look.shadow;
}
/** The look the app used when the live (re)started, from `/api/status`. */
async function loadLook() {
    try {
        const response = await fetch("/api/status");
        showLook(readLook(response.ok ? await response.json() : null));
    }
    catch {
        // The server is gone: the page keeps what it shows.
    }
}
/** The video's box is its picture fitted in the stage, so the shadow hugs the picture. */
function fitVideo() {
    const video = element("video");
    const stage = element("stage");
    const box = fitBox(stage.clientWidth, stage.clientHeight, video.videoWidth, video.videoHeight);
    video.style.width = `${box.width}px`;
    video.style.height = `${box.height}px`;
}
/** A change from the server or the player. */
export function feed(input) {
    model = step(model, input);
    draw();
}
const STATES = ["live", "minimized", "restarting", "password", "ended"];
/** An `event: state` from the server. */
function serverState(state) {
    feed({ kind: "state", state });
    switch (state) {
        case "live":
            void loadLook();
        // falls through
        case "minimized":
            // Minimized keeps the stream (its last frame repeated): the read goes on.
            if (player !== null && !playerRunning) {
                playerRunning = true;
                player.start();
            }
            break;
        case "restarting":
            playerRunning = false;
            player?.stop();
            break;
        case "password":
        case "ended":
            playerRunning = false;
            player?.stop();
            events?.close();
            events = null;
            break;
    }
}
/**
 * Mints a key: the empty password until US3's password screen. Null when the page cannot go on
 * now (the live asks for a password, or the server is gone).
 */
async function mintKey() {
    for (;;) {
        let response;
        try {
            response = await fetch("/api/key", {
                method: "POST",
                headers: { "Content-Type": "text/plain; charset=utf-8" },
                body: "",
            });
        }
        catch {
            return null;
        }
        if (response.ok) {
            const body = await response.json().catch(() => null);
            return typeof body?.key === "string" ? body.key : null;
        }
        if (response.status === 401) {
            feed({ kind: "state", state: "password" });
            return null;
        }
        const wait = Number(response.headers.get("Retry-After") ?? "") * 1000;
        await new Promise((resolve) => window.setTimeout(resolve, wait > 0 ? wait : KEY_RETRY_MS));
    }
}
/** The key, then the player and the event stream on it. */
async function connect() {
    const key = await mintKey();
    if (key === null) {
        return;
    }
    const forceHls = new URLSearchParams(location.search).has("hls");
    player = new Player(element("video"), key, forceHls, {
        playing: () => feed({ kind: "playing" }),
        stalled: () => feed({ kind: "stalled" }),
        full: () => {
            playerRunning = false;
            feed({ kind: "full" });
        },
        unsupported: () => {
            playerRunning = false;
            feed({ kind: "unsupported" });
        },
        refused: () => {
            // The key was revoked: a new key and a new stream.
            playerRunning = false;
            events?.close();
            events = null;
            player = null;
            window.setTimeout(() => void connect(), KEY_RETRY_MS);
        },
    });
    events = new EventSource(`/api/events?k=${encodeURIComponent(key)}`);
    events.addEventListener("state", (event) => {
        const state = event.data;
        if (STATES.includes(state)) {
            serverState(state);
        }
    });
}
async function main() {
    const language = pickLanguage(navigator.languages ?? [navigator.language]);
    document.documentElement.lang = language;
    texts = await loadTexts(language);
    translate();
    showLook(defaultLook);
    draw();
    const video = element("video");
    video.addEventListener("resize", fitVideo);
    video.addEventListener("loadedmetadata", fitVideo);
    window.addEventListener("resize", fitVideo);
    fitVideo();
    startControls(texts, new Ambient(element("ambient"), video));
    void startDebug(video);
    await connect();
}
void main();
