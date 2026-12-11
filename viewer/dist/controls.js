// The page's controls (FR-027): mute, volume, ambient light and fullscreen (also a double click
// on the video). The live starts muted: the crossed speaker or the volume turns the sound on; no
// "click for sound" message. The controls and the pointer hide after 2.5 s without pointer
// movement; a move, a touch or a key brings them back.
import { text } from "./lang.js";
const IDLE_MS = 2500;
export function startControls(texts, ambient) {
    const video = document.getElementById("video");
    const stage = document.getElementById("stage");
    const mute = document.getElementById("mute");
    const volume = document.getElementById("volume");
    const light = document.getElementById("light");
    const full = document.getElementById("full");
    const label = (button, key) => {
        const words = text(texts, key);
        button.setAttribute("aria-label", words);
        button.title = words;
    };
    const showSound = () => {
        const silent = video.muted || video.volume === 0;
        document.body.dataset.sound = silent ? "off" : "on";
        label(mute, silent ? "unmute" : "mute");
        mute.setAttribute("aria-pressed", String(silent));
        volume.value = String(Math.round((video.muted ? 0 : video.volume) * 100));
    };
    mute.addEventListener("click", () => {
        if (video.muted || video.volume === 0) {
            video.muted = false;
            if (video.volume === 0) {
                video.volume = 1;
            }
        }
        else {
            video.muted = true;
        }
    });
    volume.addEventListener("input", () => {
        video.volume = Number(volume.value) / 100;
        video.muted = video.volume === 0;
    });
    video.addEventListener("volumechange", showSound);
    showSound();
    const showLight = () => {
        label(light, "ambient");
        light.setAttribute("aria-pressed", String(ambient.on));
    };
    light.addEventListener("click", () => {
        ambient.set(!ambient.on);
        showLight();
    });
    showLight();
    const fullscreen = () => document.fullscreenElement !== null && document.fullscreenElement !== undefined;
    const toggleFullscreen = () => {
        if (fullscreen()) {
            void document.exitFullscreen().catch(() => undefined);
        }
        else if (typeof stage.requestFullscreen === "function") {
            void stage.requestFullscreen().catch(() => undefined);
        }
        else {
            // iPhone Safari: only the video itself goes full screen.
            video.webkitEnterFullscreen?.();
        }
    };
    const showFull = () => {
        document.body.dataset.full = fullscreen() ? "on" : "off";
        label(full, fullscreen() ? "exit-fullscreen" : "fullscreen");
    };
    full.addEventListener("click", toggleFullscreen);
    video.addEventListener("dblclick", toggleFullscreen);
    document.addEventListener("fullscreenchange", showFull);
    showFull();
    let timer = null;
    const wake = () => {
        document.body.dataset.idle = "no";
        if (timer !== null) {
            window.clearTimeout(timer);
        }
        timer = window.setTimeout(() => {
            // A control with the keyboard focus keeps them.
            if (!(document.activeElement instanceof HTMLElement && document.activeElement.closest("#controls"))) {
                document.body.dataset.idle = "yes";
            }
        }, IDLE_MS);
    };
    for (const kind of ["pointermove", "pointerdown", "keydown"]) {
        document.addEventListener(kind, wake);
    }
    wake();
}
