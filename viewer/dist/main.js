// The viewer page (research R7): the language, a viewer key (`POST /api/key`, after the
// password screen when the live has one, FR-018), then the server's state over `/api/events`
// driving the screens and the player: `live` plays (again), `restarting` stops the read over the
// last frame until the next `live`, `ended` stops it and waits for a new live on the same link
// (FR-020). The controls and the app's look (FR-026, FR-027) around the video.
import { Ambient } from "./ambient.js";
import { COMEBACK_EVERY_MS, liveAgain, stillAsking } from "./comeback.js";
import { startControls } from "./controls.js";
import { startDebug } from "./debug.js";
import { askKey, needsPassword } from "./key.js";
import { loadTexts, pickLanguage, text } from "./lang.js";
import { fitBox, readLook } from "./look.js";
import { Player } from "./player.js";
import { screen, start, step, view } from "./screens.js";
import { keep, stored } from "./store.js";
let texts = {};
let model = start;
let player = null;
let events = null;
/** The player was started for the current run (`live` or `minimized` seen since the last stop). */
let playerRunning = false;
let settings = null;
/** A refused key is minted again after this long. */
const KEY_RETRY_MS = 2000;
/** Where the browser keeps the password this address accepted (FR-018). */
const PASSWORD_KEY = "capturax.password";
/** How long the field shakes at a wrong password. */
const SHAKE_MS = 360;
function element(id) {
    const found = document.getElementById(id);
    if (found === null) {
        throw new Error(`the page has no #${id}`);
    }
    return found;
}
/** The texts into the page: `data-text` elements' content, `data-label` elements' label,
    `data-title` elements' tooltip, `data-placeholder` fields' placeholder. */
function translate() {
    for (const node of document.querySelectorAll("[data-text]")) {
        node.textContent = text(texts, node.dataset.text ?? "");
    }
    for (const node of document.querySelectorAll("[data-label]")) {
        node.setAttribute("aria-label", text(texts, node.dataset.label ?? ""));
    }
    for (const node of document.querySelectorAll("[data-title]")) {
        node.title = text(texts, node.dataset.title ?? "");
    }
    for (const node of document.querySelectorAll("[data-placeholder]")) {
        node.placeholder = text(texts, node.dataset.placeholder ?? "");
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
/** `/api/status`: the look the app used when the live (re)started goes to the page. The answer, or
    null without one. */
async function loadStatus() {
    try {
        const response = await fetch("/api/status");
        const status = response.ok ? await response.json() : null;
        settings?.setAppLook(readLook(status));
        return status;
    }
    catch {
        // The server is gone: the page keeps what it shows.
        return null;
    }
}
/** After "Live ended": asks `/api/status` now and then, and reloads when a new live answers
    (FR-020). The old run's server may still answer `restarting` for a moment. */
let awaiting = false;
function awaitComeback() {
    if (awaiting) {
        return;
    }
    awaiting = true;
    const since = Date.now();
    const ask = async () => {
        if (!stillAsking(Date.now() - since)) {
            return;
        }
        try {
            const response = await fetch("/api/status", { cache: "no-store" });
            if (response.ok && liveAgain(await response.json())) {
                location.reload();
                return;
            }
        }
        catch {
            // No live yet: the PC does not answer.
        }
        window.setTimeout(() => void ask(), COMEBACK_EVERY_MS);
    };
    window.setTimeout(() => void ask(), COMEBACK_EVERY_MS);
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
    if (state === "password") {
        // The password changed and the key is gone: the status says whether there is still one to ask.
        disconnect();
        void connect();
        return;
    }
    feed({ kind: "state", state });
    switch (state) {
        case "live":
            void loadStatus();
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
        case "ended":
            disconnect();
            awaitComeback();
            break;
    }
}
/** Lets go of the player and the event stream. */
function disconnect() {
    playerRunning = false;
    player?.stop();
    player = null;
    events?.close();
    events = null;
}
/** A key, then the live. When the live has a password, the one kept from before is tried; without
    one, or once it is refused, the password screen asks. */
async function connect() {
    const password = needsPassword(await loadStatus()) ? stored(PASSWORD_KEY) : "";
    if (password === null) {
        lock();
        return;
    }
    for (;;) {
        const answer = await askKey(password);
        switch (answer.kind) {
            case "key":
                watch(answer.key);
                return;
            case "wrong":
                if (password !== "") {
                    keep(PASSWORD_KEY, null);
                }
                lock();
                return;
            case "gone":
                return;
            case "wait":
                await sleep(answer.ms);
        }
    }
}
function sleep(ms) {
    return new Promise((resolve) => window.setTimeout(resolve, ms));
}
/** Shows the password screen, ready to type. */
function lock() {
    feed({ kind: "state", state: "password" });
    element("password-field").focus();
}
/** **Watch**: the typed password for a key. A wrong one clears and shakes the field; while the
    server makes this address wait, **Watch** waits too and what was typed stays. */
async function unlock() {
    const field = element("password-field");
    const button = element("password-watch");
    if (button.disabled || field.value === "") {
        field.focus();
        return;
    }
    button.disabled = true;
    const password = field.value;
    const answer = await askKey(password);
    switch (answer.kind) {
        case "key":
            keep(PASSWORD_KEY, password);
            field.value = "";
            field.blur();
            feed({ kind: "unlocked" });
            watch(answer.key);
            break;
        case "wrong":
            field.value = "";
            field.focus();
            shake(field);
            break;
        case "wait":
            await sleep(answer.ms);
            break;
        case "gone":
            serverState("ended");
            break;
    }
    button.disabled = false;
}
function shake(field) {
    if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
        const steps = [0, -8, 8, -6, 6, -3, 0].map((x) => ({ transform: `translateX(${x}px)` }));
        field.animate(steps, { duration: SHAKE_MS, easing: "ease-out" });
    }
}
/** The player and the event stream on `key`. */
function watch(key) {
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
            disconnect();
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
    draw();
    const video = element("video");
    video.addEventListener("resize", fitVideo);
    video.addEventListener("loadedmetadata", fitVideo);
    window.addEventListener("resize", fitVideo);
    fitVideo();
    settings = startControls(texts, new Ambient(element("ambient"), video));
    element("password").addEventListener("submit", (event) => {
        event.preventDefault();
        void unlock();
    });
    void startDebug(video);
    await connect();
}
void main();
