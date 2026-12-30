// The viewer page (research R7): the language, a viewer key (`POST /api/key`, after the
// password screen when the live has one, FR-018), then the server's state over `/api/events`
// driving the screens and the player: `live` plays (again), `restarting` stops the read over the
// last frame until the next `live`, `ended` stops it and waits for a new live on the same link
// (FR-020). The controls and the app's look (FR-026, FR-027) around the video.

import { Ambient } from "./ambient.js";
import { startBackground, type Background } from "./background.js";
import { COMEBACK_EVERY_MS, liveAgain, stillAsking } from "./comeback.js";
import { startControls } from "./controls.js";
import { startDebug } from "./debug.js";
import { askKey, needsPassword } from "./key.js";
import { loadTexts, pickLanguage, text, type Texts } from "./lang.js";
import { fitBox, readLook } from "./look.js";
import { Player } from "./player.js";
import { Updates } from "./retry.js";
import {
  leavesVideoFullscreen,
  screen,
  start,
  step,
  view,
  type Input,
  type Model,
  type ServerState,
} from "./screens.js";
import type { Settings } from "./settings.js";
import { keep, stored } from "./store.js";
import { startTabs, yields, type Claim } from "./tabs.js";

let texts: Texts = {};
let model: Model = start;
let player: Player | null = null;
let events: Updates | null = null;
/** The player was started for the current run (`live` or `minimized` seen since the last stop). */
let playerRunning = false;
/** Stops the player while nobody sees or hears the page (FR-024c); the event stream stays, so the page
    is still a viewer. */
let background: Background | null = null;
let settings: Settings | null = null;
/** This tab's hold on the live (FR-028a); null before it watches, at the password and once taken. */
let claim: Claim | null = null;
let claimLive: () => Claim = () => ({ at: 0, tab: "" });
/** Grows when another tab takes the live: what was waiting for an answer then gives up. */
let turn = 0;

/** A refused key is minted again after this long. */
const KEY_RETRY_MS = 2000;

/** Where the browser keeps the password this address accepted (FR-018). */
const PASSWORD_KEY = "capturax.password";

/** Where the browser keeps its viewer key: its tabs are one viewer (FR-028a). */
const VIEWER_KEY = "capturax.key";

/** How long the field shakes at a wrong password. */
const SHAKE_MS = 360;

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (found === null) {
    throw new Error(`the page has no #${id}`);
  }
  return found as T;
}

/** The texts into the page: `data-text` elements' content, `data-label` elements' label,
    `data-title` elements' tooltip, `data-placeholder` fields' placeholder. */
function translate(): void {
  for (const node of document.querySelectorAll<HTMLElement>("[data-text]")) {
    node.textContent = text(texts, node.dataset.text ?? "");
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-label]")) {
    node.setAttribute("aria-label", text(texts, node.dataset.label ?? ""));
  }
  for (const node of document.querySelectorAll<HTMLElement>("[data-title]")) {
    node.title = text(texts, node.dataset.title ?? "");
  }
  for (const node of document.querySelectorAll<HTMLInputElement>("[data-placeholder]")) {
    node.placeholder = text(texts, node.dataset.placeholder ?? "");
  }
}

/** The iPhone's video fullscreen (Safari only). */
interface WebkitVideo extends HTMLVideoElement {
  readonly webkitDisplayingFullscreen?: boolean;
  webkitExitFullscreen?: () => void;
}

/** Draws the current screen. */
function draw(): void {
  const current = screen(model);
  const shown = view(current, model.frame);
  document.body.dataset.screen = current;
  document.body.dataset.video = shown.video;
  const video = element<WebkitVideo>("video");
  if (leavesVideoFullscreen(shown) && video.webkitDisplayingFullscreen === true) {
    video.webkitExitFullscreen?.();
  }
  video.hidden = shown.video === "hidden";
  element("spinner").hidden = !shown.spinner;
  const message = element("message");
  message.hidden = shown.message === null;
  message.textContent = shown.message === null ? "" : text(texts, shown.message);
  element("password").hidden = !shown.password;
  element("elsewhere").hidden = !shown.elsewhere;
}

/** `/api/status`: the look the app used when the live (re)started goes to the page. The answer, or
    null without one. */
async function loadStatus(): Promise<unknown> {
  try {
    const response = await fetch("/api/status");
    const status: unknown = response.ok ? await response.json() : null;
    settings?.setAppLook(readLook(status));
    return status;
  } catch {
    // The server is gone: the page keeps what it shows.
    return null;
  }
}

/** After "Live ended": asks `/api/status` now and then, and reloads when a new live answers
    (FR-020). The old run's server may still answer `restarting` for a moment. */
let awaiting = false;
function awaitComeback(): void {
  if (awaiting) {
    return;
  }
  awaiting = true;
  const since = Date.now();
  const mine = turn;
  const ask = async (): Promise<void> => {
    if (mine !== turn || !stillAsking(Date.now() - since)) {
      return;
    }
    try {
      const response = await fetch("/api/status", { cache: "no-store" });
      if (response.ok && liveAgain(await response.json()) && mine === turn) {
        location.reload();
        return;
      }
    } catch {
      // No live yet: the PC does not answer.
    }
    window.setTimeout(() => void ask(), COMEBACK_EVERY_MS);
  };
  window.setTimeout(() => void ask(), COMEBACK_EVERY_MS);
}

/** The video's box is its picture fitted in the stage, so the shadow hugs the picture. */
function fitVideo(): void {
  const video = element<HTMLVideoElement>("video");
  const stage = element("stage");
  const box = fitBox(stage.clientWidth, stage.clientHeight, video.videoWidth, video.videoHeight);
  video.style.width = `${box.width}px`;
  video.style.height = `${box.height}px`;
}

/** A change from the server or the player. */
export function feed(input: Input): void {
  model = step(model, input);
  draw();
}

const STATES: readonly string[] = ["live", "minimized", "restarting", "password", "ended"];

/** An `event: state` from the server. */
function serverState(state: ServerState): void {
  if (state === "password") {
    // The password changed and the key is gone: the status says whether there is still one to ask.
    disconnect();
    void connectOrEnd();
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
        if (background?.stopped !== true) {
          player.start();
        }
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
function disconnect(): void {
  playerRunning = false;
  player?.stop();
  player = null;
  events?.close();
  events = null;
}

/** Another tab of this browser started to watch: this one lets go of the live (FR-028a), unless it
    started later, or is still on its way to the live or at the password. */
function taken(theirs: Claim): void {
  if ((claim === null && !awaiting) || !yields(claim, theirs)) {
    return;
  }
  claim = null;
  turn += 1;
  awaiting = false;
  disconnect();
  feed({ kind: "elsewhere" });
}

/** **Watch here**: this tab takes the live back. */
async function watchHere(): Promise<void> {
  feed({ kind: "here" });
  await connectOrEnd();
}

/** `connect`, or the ended state when nobody answers: the live ended meanwhile. */
async function connectOrEnd(): Promise<void> {
  if (!(await connect())) {
    serverState("ended");
  }
}

/** A key, then the live. When the live has a password, the one kept from before is tried; without
    one, or once it is refused, the password screen asks. False when nobody answers. */
async function connect(): Promise<boolean> {
  const mine = turn;
  const password = needsPassword(await loadStatus()) ? stored(PASSWORD_KEY) : "";
  if (mine !== turn) {
    return true;
  }
  if (password === null) {
    lock();
    return true;
  }
  for (;;) {
    const answer = await askKey(password, stored(VIEWER_KEY));
    if (mine !== turn) {
      return true;
    }
    switch (answer.kind) {
      case "key":
        watch(answer.key);
        return true;
      case "wrong":
        if (password !== "") {
          keep(PASSWORD_KEY, null);
        }
        lock();
        return true;
      case "gone":
        return false;
      case "wait":
        await sleep(answer.ms);
        if (mine !== turn) {
          return true;
        }
    }
  }
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

/** Shows the password screen, ready to type. */
function lock(): void {
  claim = null;
  feed({ kind: "state", state: "password" });
  element("password-field").focus();
}

/** **Watch**: the typed password for a key. A wrong one clears and shakes the field; while the
    server makes this address wait, **Watch** waits too and what was typed stays. */
async function unlock(): Promise<void> {
  const field = element<HTMLInputElement>("password-field");
  const button = element<HTMLButtonElement>("password-watch");
  if (button.disabled || field.value === "") {
    field.focus();
    return;
  }
  button.disabled = true;
  const password = field.value;
  const answer = await askKey(password, stored(VIEWER_KEY));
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

function shake(field: HTMLElement): void {
  if (!window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
    const steps = [0, -8, 8, -6, 6, -3, 0].map((x) => ({ transform: `translateX(${x}px)` }));
    field.animate(steps, { duration: SHAKE_MS, easing: "ease-out" });
  }
}

/** The player and the event stream on `key`. */
function watch(key: string): void {
  keep(VIEWER_KEY, key);
  const forceHls = new URLSearchParams(location.search).has("hls");
  /** The key was revoked: a new key and a new stream. */
  const refused = (): void => {
    disconnect();
    const mine = turn;
    window.setTimeout(() => {
      if (mine === turn) {
        void connectOrEnd();
      }
    }, KEY_RETRY_MS);
  };
  player = new Player(element<HTMLVideoElement>("video"), key, forceHls, {
    opened: () => {
      // Only now does the tab that was playing let go: the count never drops between the two.
      claim ??= claimLive();
    },
    playing: () => feed({ kind: "playing" }),
    stalled: () => feed({ kind: "stalled" }),
    full: () => feed({ kind: "full" }),
    unsupported: () => {
      playerRunning = false;
      feed({ kind: "unsupported" });
    },
    refused,
  });
  events = new Updates(`/api/events?k=${encodeURIComponent(key)}`, {
    clock: {
      set: (run, ms) => window.setTimeout(run, ms),
      clear: (id) => window.clearTimeout(id),
    },
    open: (url) => new EventSource(url),
    ask: (url, init) => fetch(url, init),
    random: () => Math.random(),
    state: (state) => {
      if (STATES.includes(state)) {
        serverState(state as ServerState);
      }
    },
    refused,
  });
}

async function main(): Promise<void> {
  const language = pickLanguage(navigator.languages ?? [navigator.language]);
  document.documentElement.lang = language;
  texts = await loadTexts(language);
  translate();
  draw();
  const video = element<HTMLVideoElement>("video");
  video.addEventListener("resize", fitVideo);
  video.addEventListener("loadedmetadata", fitVideo);
  window.addEventListener("resize", fitVideo);
  fitVideo();
  settings = startControls(texts, new Ambient(element<HTMLCanvasElement>("ambient"), video));
  background = startBackground(
    video,
    () => {
      if (playerRunning) {
        player?.release();
        feed({ kind: "stalled" });
      }
    },
    () => {
      if (playerRunning) {
        player?.start();
      }
    },
  );
  element("password").addEventListener("submit", (event) => {
    event.preventDefault();
    void unlock();
  });
  element("watch-here").addEventListener("click", () => void watchHere());
  claimLive = startTabs(taken);
  void startDebug(video, () => player?.target ?? null);
  await connect();
}

void main();
