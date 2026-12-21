// The viewer's own choices (FR-026, FR-027): the theme, the look around the video and the ambient
// light, kept in their browser's `localStorage`. The look's choices win over the app's look until
// **Reset**; what is not chosen follows the app. Pure: the storage is read and written by the
// caller.
/** The storage keys. */
export const LOOK_KEY = "capturax.look";
export const AMBIENT_KEY = "capturax.ambient";
export const INTENSITY_KEY = "capturax.ambient.intensity";
/** The ambient light's intensity when none is kept: the app's default. */
export const DEFAULT_INTENSITY = 100;
const THEMES = ["auto", "dark", "light"];
const BACKGROUNDS = ["theme", "black"];
const SHADOWS = ["always", "ambient", "off"];
/** The kept choices in `raw` (the stored JSON); each value not understood is left out. */
export function readPrefs(raw) {
    let value;
    try {
        value = raw === null ? null : JSON.parse(raw);
    }
    catch {
        return {};
    }
    if (value === null || typeof value !== "object") {
        return {};
    }
    const kept = value;
    const prefs = {};
    if (typeof kept.theme === "string" && THEMES.includes(kept.theme)) {
        prefs.theme = kept.theme;
    }
    if (typeof kept.background === "string" && BACKGROUNDS.includes(kept.background)) {
        prefs.background = kept.background;
    }
    if (typeof kept.shadow === "string" && SHADOWS.includes(kept.shadow)) {
        prefs.shadow = kept.shadow;
    }
    if (typeof kept.watermark === "boolean") {
        prefs.watermark = kept.watermark;
    }
    return prefs;
}
/** The text to keep for `prefs`. */
export function writePrefs(prefs) {
    return JSON.stringify(prefs);
}
/** The look shown: the viewer's choices over the app's. */
export function shownLook(app, prefs) {
    return {
        background: prefs.background ?? app.background,
        watermark: prefs.watermark ?? app.watermark,
        shadow: prefs.shadow ?? app.shadow,
    };
}
/** The theme chosen; `auto` follows the browser. */
export function shownTheme(prefs) {
    return prefs.theme ?? "auto";
}
/** The kept intensity in percent, 0–100; anything else is the default. */
export function readIntensity(raw) {
    if (raw === null || !/^\d{1,3}$/.test(raw)) {
        return DEFAULT_INTENSITY;
    }
    return Math.min(100, Number(raw));
}
/** The kept ambient light choice: on unless kept off. */
export function readAmbient(raw) {
    return raw !== "0";
}
