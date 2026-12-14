// The viewer's own choices (FR-026, FR-027): the theme, the look around the video and the ambient
// light, kept in their browser's `localStorage`. The look's choices win over the app's look until
// **Reset**; what is not chosen follows the app. Pure: the storage is read and written by the
// caller.

import type { Background, Look, Shadow } from "./look.js";

export type Theme = "auto" | "dark" | "light";

/** The viewer's look choices; a missing one follows the app (or the browser for the theme). */
export interface Prefs {
  readonly theme?: Theme;
  readonly background?: Background;
  readonly shadow?: Shadow;
  readonly watermark?: boolean;
}

/** The storage keys. */
export const LOOK_KEY = "capturax.look";
export const AMBIENT_KEY = "capturax.ambient";
export const INTENSITY_KEY = "capturax.ambient.intensity";

/** The ambient light's intensity when none is kept: the app's default. */
export const DEFAULT_INTENSITY = 100;

const THEMES: readonly string[] = ["auto", "dark", "light"];
const BACKGROUNDS: readonly string[] = ["theme", "black"];
const SHADOWS: readonly string[] = ["always", "ambient", "off"];

/** The kept choices in `raw` (the stored JSON); each value not understood is left out. */
export function readPrefs(raw: string | null): Prefs {
  let value: unknown;
  try {
    value = raw === null ? null : JSON.parse(raw);
  } catch {
    return {};
  }
  if (value === null || typeof value !== "object") {
    return {};
  }
  const kept = value as Record<string, unknown>;
  const prefs: { theme?: Theme; background?: Background; shadow?: Shadow; watermark?: boolean } = {};
  if (typeof kept.theme === "string" && THEMES.includes(kept.theme)) {
    prefs.theme = kept.theme as Theme;
  }
  if (typeof kept.background === "string" && BACKGROUNDS.includes(kept.background)) {
    prefs.background = kept.background as Background;
  }
  if (typeof kept.shadow === "string" && SHADOWS.includes(kept.shadow)) {
    prefs.shadow = kept.shadow as Shadow;
  }
  if (typeof kept.watermark === "boolean") {
    prefs.watermark = kept.watermark;
  }
  return prefs;
}

/** The text to keep for `prefs`. */
export function writePrefs(prefs: Prefs): string {
  return JSON.stringify(prefs);
}

/** The look shown: the viewer's choices over the app's. */
export function shownLook(app: Look, prefs: Prefs): Look {
  return {
    background: prefs.background ?? app.background,
    watermark: prefs.watermark ?? app.watermark,
    shadow: prefs.shadow ?? app.shadow,
  };
}

/** The theme chosen; `auto` follows the browser. */
export function shownTheme(prefs: Prefs): Theme {
  return prefs.theme ?? "auto";
}

/** The kept intensity in percent, 0–100; anything else is the default. */
export function readIntensity(raw: string | null): number {
  if (raw === null || !/^\d{1,3}$/.test(raw)) {
    return DEFAULT_INTENSITY;
  }
  return Math.min(100, Number(raw));
}

/** The kept ambient light choice: on unless kept off. */
export function readAmbient(raw: string | null): boolean {
  return raw !== "0";
}
