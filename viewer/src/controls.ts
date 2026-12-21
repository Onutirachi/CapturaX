// The page's dock (FR-027), the app's left dock: Fullscreen (also a double click on the video),
// Ambient light and Volume with their slider popovers (popover.ts), and Settings (settings.ts).
// A click toggles the light or the sound; the arrows, Home and End on the button and the wheel over
// it move the value; while off the popover keeps the value, or reads "Muted" for the sound, as the
// app's. The live starts muted: the crossed speaker or the volume turns the sound on;
// no "click for sound" message. The dock and the pointer hide after 2 s without pointer movement
// (not while a popover or the settings are open, or the keyboard focus is in the dock); a move, a
// touch or a key brings them back.

import { Ambient } from "./ambient.js";
import { text, type Texts } from "./lang.js";
import { Popover, keyValue, type Clock } from "./popover.js";
import { startSettings, type Settings } from "./settings.js";

const IDLE_MS = 2000;
/** A click that follows a touch within this long is the touch's own (already handled). */
const TOUCH_CLICK_MS = 600;

/** How long a volume set by the page must hold to be one the page can set. */
const VOLUME_LOOK_MS = 300;

interface WebkitVideo extends HTMLVideoElement {
  webkitEnterFullscreen?: () => void;
}

const clock: Clock = {
  set: (run, ms) => window.setTimeout(run, ms),
  clear: (id) => window.clearTimeout(id),
};

function byId<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (found === null) {
    throw new Error(`the page has no #${id}`);
  }
  return found as T;
}

/** One dock button with a slider popover. */
interface SliderSlot {
  readonly slot: HTMLElement;
  readonly button: HTMLButtonElement;
  readonly range: HTMLInputElement;
  readonly value: HTMLElement;
  /** The value now and whether it is off (muted, light off). */
  state(): { value: number; off: boolean };
  /** A click, Enter or Space, or a touch hold. */
  toggle(): void;
  /** The user set a value (it turns the thing on). */
  set(value: number): void;
  /** False: the button only toggles (an iPhone's volume cannot be set by the page). */
  slides(): boolean;
  /** The popover's value text while off (the app's "Muted" for the sound), or null to keep the
   * value. */
  offText(): string | null;
}

function startSlot(slot: SliderSlot, popovers: Popover[], wake: () => void): Popover {
  const pop = slot.slot.querySelector<HTMLElement>(".popover");
  const popover = new Popover(
    clock,
    (open) => {
      if (pop !== null) {
        pop.hidden = !open;
      }
      wake();
    },
    () => slot.toggle(),
  );
  popovers.push(popover);
  let touchAt = -Infinity;

  slot.slot.addEventListener("pointerenter", (event) => {
    if (event.pointerType === "mouse" && slot.slides()) {
      popover.enter();
    }
  });
  slot.slot.addEventListener("pointerleave", (event) => {
    if (event.pointerType === "mouse") {
      popover.leave();
    }
  });
  slot.button.addEventListener("pointerdown", (event) => {
    if (event.pointerType !== "mouse") {
      touchAt = performance.now();
      if (slot.slides()) {
        popover.touchDown();
      }
    } else if (event.button === 2 && slot.slides()) {
      // A right press opens it, as in the app.
      popover.openNow();
    }
  });
  slot.button.addEventListener("pointerup", (event) => {
    if (event.pointerType !== "mouse") {
      touchAt = performance.now();
      if (slot.slides()) {
        popover.touchUp();
      } else {
        slot.toggle();
      }
    }
  });
  slot.button.addEventListener("pointercancel", () => popover.touchCancel());
  slot.button.addEventListener("pointerleave", (event) => {
    if (event.pointerType !== "mouse") {
      popover.touchCancel();
    }
  });
  slot.button.addEventListener("contextmenu", (event) => event.preventDefault());
  slot.button.addEventListener("click", () => {
    if (performance.now() - touchAt > TOUCH_CLICK_MS) {
      slot.toggle();
    }
  });
  slot.button.addEventListener("focus", () => {
    if (slot.button.matches(":focus-visible") && slot.slides()) {
      popover.focus();
    }
  });
  slot.button.addEventListener("blur", () => popover.blur());
  slot.button.addEventListener("keydown", (event) => {
    const value = keyValue(event.key, slot.state().value);
    if (value !== null && slot.slides()) {
      slot.set(value);
      event.preventDefault();
    }
  });
  slot.button.addEventListener(
    "wheel",
    (event) => {
      if (!slot.slides() || event.deltaY === 0) {
        return;
      }
      event.preventDefault();
      slot.set(Math.min(100, Math.max(0, slot.state().value + (event.deltaY < 0 ? 5 : -5))));
    },
    { passive: false },
  );
  slot.range.addEventListener("input", () => slot.set(Number(slot.range.value)));
  // A tap or a click outside the slot closes a popover opened by a tap.
  document.addEventListener("pointerdown", (event) => {
    if (!(event.target instanceof Node && slot.slot.contains(event.target))) {
      popover.outside();
    }
  });
  return popover;
}

/** The slider's look: its fill and value text. */
function showSlider(slot: SliderSlot): void {
  const { value, off } = slot.state();
  slot.range.value = String(value);
  slot.range.style.setProperty("--pct", `${value}%`);
  slot.range.dataset.off = String(off);
  slot.value.textContent = (off ? slot.offText() : null) ?? `${value}%`;
}

export function startControls(texts: Texts, ambient: Ambient): Settings {
  const video = byId<WebkitVideo>("video");
  const stage = byId("stage");
  const dock = byId("dock");
  const full = byId<HTMLButtonElement>("full");
  const settingsButton = byId<HTMLButtonElement>("settings-button");
  const popovers: Popover[] = [];

  const label = (button: HTMLElement, key: string): void => {
    const words = text(texts, key);
    button.setAttribute("aria-label", words);
    button.title = words;
  };
  label(settingsButton, "settings");

  // An iPhone's volume is the phone's: the page cannot set it, so the button only mutes. iOS reads
  // the set value back and undoes it a moment later, so the slider waits for the second look. The
  // live starts muted: nothing is heard of it.
  let volumeWorks = false;
  const volume = video.volume;
  const tried = volume === 0.5 ? 0.25 : 0.5;
  video.volume = tried;
  window.setTimeout(() => {
    volumeWorks = video.volume === tried;
    if (volumeWorks) {
      video.volume = volume;
    }
  }, VOLUME_LOOK_MS);

  // The idle timer: the dock and the pointer hide while the pointer is still.
  let timer: number | null = null;
  let settings: Settings | null = null;
  const busy = (): boolean =>
    (settings?.isOpen ?? false) ||
    popovers.some((p) => p.open) ||
    dock.matches(":hover") ||
    (document.activeElement instanceof HTMLElement && dock.contains(document.activeElement) && document.activeElement.matches(":focus-visible"));
  const idle = (): void => {
    timer = null;
    if (busy()) {
      timer = window.setTimeout(idle, IDLE_MS);
      return;
    }
    document.body.dataset.idle = "yes";
  };
  const wake = (): void => {
    document.body.dataset.idle = "no";
    if (timer !== null) {
      window.clearTimeout(timer);
    }
    timer = window.setTimeout(idle, IDLE_MS);
  };

  // Volume.
  const mute = byId<HTMLButtonElement>("mute");
  const sound: SliderSlot = {
    slot: byId("sound-slot"),
    button: mute,
    range: byId<HTMLInputElement>("volume"),
    value: byId("volume-text"),
    state: () => ({ value: Math.round(video.volume * 100), off: video.muted || video.volume === 0 }),
    toggle: () => {
      if (video.muted || video.volume === 0) {
        video.muted = false;
        if (video.volume === 0) {
          video.volume = 1;
        }
      } else {
        video.muted = true;
      }
    },
    set: (value) => {
      video.volume = value / 100;
      video.muted = value === 0;
    },
    slides: () => volumeWorks,
    offText: () => text(texts, "muted"),
  };
  const showSound = (): void => {
    const { off } = sound.state();
    document.body.dataset.sound = off ? "off" : "on";
    label(mute, off ? "unmute" : "mute");
    showSlider(sound);
  };
  video.addEventListener("volumechange", showSound);
  startSlot(sound, popovers, wake);
  showSound();

  // Ambient light.
  const light = byId<HTMLButtonElement>("light");
  const glow: SliderSlot = {
    slot: byId("light-slot"),
    button: light,
    range: byId<HTMLInputElement>("intensity"),
    value: byId("intensity-text"),
    state: () => ({ value: ambient.intensity, off: !ambient.on }),
    toggle: () => {
      ambient.set(!ambient.on);
      showLight();
    },
    set: (value) => {
      ambient.setIntensity(value);
      showLight();
    },
    slides: () => true,
    offText: () => null,
  };
  const showLight = (): void => {
    label(light, "ambient");
    light.setAttribute("aria-pressed", String(ambient.on));
    document.body.dataset.rays = ambient.on && ambient.intensity > 0 ? "on" : "off";
    showSlider(glow);
  };
  startSlot(glow, popovers, wake);
  showLight();

  // Fullscreen.
  const fullscreen = (): boolean => document.fullscreenElement !== null && document.fullscreenElement !== undefined;
  const toggleFullscreen = (): void => {
    if (fullscreen()) {
      void document.exitFullscreen().catch(() => undefined);
    } else if (typeof stage.requestFullscreen === "function") {
      void stage.requestFullscreen().catch(() => undefined);
    } else {
      // iPhone Safari: only the video itself goes full screen.
      video.webkitEnterFullscreen?.();
    }
  };
  const showFull = (): void => {
    const on = fullscreen();
    document.body.dataset.full = on ? "on" : "off";
    full.setAttribute("aria-pressed", String(on));
    label(full, on ? "exit-fullscreen" : "fullscreen");
  };
  full.addEventListener("click", toggleFullscreen);
  video.addEventListener("dblclick", toggleFullscreen);
  document.addEventListener("fullscreenchange", showFull);
  showFull();

  // Settings: opening them closes the popovers.
  settings = startSettings(texts, (open) => {
    if (open) {
      for (const popover of popovers) {
        popover.close();
      }
    }
    wake();
  });

  // Esc closes the popovers (the settings handle their own).
  document.addEventListener("keydown", (event) => {
    if (event.key === "Escape" && !(settings?.isOpen ?? false)) {
      for (const popover of popovers) {
        popover.close();
      }
    }
  });

  for (const kind of ["pointermove", "pointerdown", "keydown"]) {
    document.addEventListener(kind, wake);
  }
  wake();
  return settings;
}
