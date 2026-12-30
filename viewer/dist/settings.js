// The page's settings (FR-026, FR-027): the app's centered panel with the category Video and the
// rows Theme, Video background, Video shadow, Watermark and Live look (Reset). The viewer's choices
// are kept in the browser (prefs.ts) and win over the app's look until Reset. A click on the scrim,
// the close button or Esc closes the panel; Esc closes an open theme menu first.
import { defaultLook } from "./look.js";
import { text } from "./lang.js";
import { LOOK_KEY, readPrefs, shownLook, shownTheme, writePrefs } from "./prefs.js";
import { keep, stored } from "./store.js";
function byId(id) {
    const found = document.getElementById(id);
    if (found === null) {
        throw new Error(`the page has no #${id}`);
    }
    return found;
}
/** Starts the panel; `changed` hears it open and close. */
export function startSettings(texts, changed) {
    const panel = byId("settings");
    const scrim = byId("scrim");
    const dock = byId("dock");
    const opener = byId("settings-button");
    const closer = byId("settings-close");
    const theme = byId("theme");
    const themeValue = byId("theme-value");
    const menu = byId("theme-menu");
    const background = byId("background");
    const shadow = byId("shadow");
    const watermark = byId("watermark-switch");
    const reset = byId("reset");
    let appLook = defaultLook;
    let prefs = readPrefs(stored(LOOK_KEY));
    let isOpen = false;
    const choose = (group, value) => {
        for (const option of group.querySelectorAll("[data-value]")) {
            option.setAttribute(group === menu ? "aria-selected" : "aria-checked", String(option.dataset.value === value));
        }
    };
    // The orange fill stands under the chosen segment (style.css `.segmented`), wherever the texts put it.
    const fill = (group) => {
        const chosen = group.querySelector('[aria-checked="true"]');
        if (chosen === null || chosen.offsetWidth === 0) {
            return;
        }
        group.style.setProperty("--x", `${chosen.offsetLeft}px`);
        group.style.setProperty("--y", `${chosen.offsetTop}px`);
        group.style.setProperty("--w", `${chosen.offsetWidth}px`);
        group.style.setProperty("--h", `${chosen.offsetHeight}px`);
    };
    const show = () => {
        const look = shownLook(appLook, prefs);
        const body = document.body.dataset;
        body.background = look.background;
        body.watermark = look.watermark ? "on" : "off";
        body.shadow = look.shadow;
        const chosen = shownTheme(prefs);
        if (chosen === "auto") {
            delete document.documentElement.dataset.theme;
        }
        else {
            document.documentElement.dataset.theme = chosen;
        }
        themeValue.textContent = text(texts, `theme-${chosen}`);
        choose(menu, chosen);
        choose(background, look.background);
        choose(shadow, look.shadow);
        watermark.setAttribute("aria-checked", String(look.watermark));
        fill(background);
        fill(shadow);
    };
    const save = (change) => {
        prefs = { ...prefs, ...change };
        keep(LOOK_KEY, writePrefs(prefs));
        show();
    };
    const showMenu = (open) => {
        menu.hidden = !open;
        theme.setAttribute("aria-expanded", String(open));
    };
    const setOpen = (open) => {
        if (open === isOpen) {
            return;
        }
        isOpen = open;
        panel.hidden = !open;
        scrim.hidden = !open;
        dock.inert = open;
        opener.setAttribute("aria-pressed", String(open));
        showMenu(false);
        // Shown in place, not sliding from where it was.
        for (const group of [background, shadow]) {
            group.dataset.slides = "no";
            fill(group);
        }
        changed(open);
        // Opened from the keyboard, the focus moves into the panel, and back to the dock after.
        if (open && opener.matches(":focus-visible")) {
            closer.focus({ preventScroll: true });
        }
        else if (!open && panel.contains(document.activeElement)) {
            opener.focus({ preventScroll: true });
        }
    };
    opener.addEventListener("click", () => setOpen(!isOpen));
    closer.addEventListener("click", () => setOpen(false));
    scrim.addEventListener("click", () => setOpen(false));
    document.addEventListener("keydown", (event) => {
        if (event.key !== "Escape" || !isOpen) {
            return;
        }
        if (!menu.hidden) {
            showMenu(false);
            theme.focus();
        }
        else {
            setOpen(false);
        }
        event.preventDefault();
    });
    theme.addEventListener("click", () => showMenu(menu.hidden));
    for (const option of menu.querySelectorAll("[data-value]")) {
        option.addEventListener("click", () => {
            save({ theme: option.dataset.value });
            showMenu(false);
            theme.focus();
        });
    }
    // A click anywhere else closes the menu.
    document.addEventListener("pointerdown", (event) => {
        if (!menu.hidden && !(event.target instanceof Node && (menu.contains(event.target) || theme.contains(event.target)))) {
            showMenu(false);
        }
    });
    for (const option of background.querySelectorAll("[data-value]")) {
        option.addEventListener("click", () => {
            background.dataset.slides = "yes";
            save({ background: option.dataset.value });
        });
    }
    for (const option of shadow.querySelectorAll("[data-value]")) {
        option.addEventListener("click", () => {
            shadow.dataset.slides = "yes";
            save({ shadow: option.dataset.value });
        });
    }
    watermark.addEventListener("click", () => save({ watermark: !shownLook(appLook, prefs).watermark }));
    reset.addEventListener("click", () => {
        prefs = {};
        keep(LOOK_KEY, null);
        show();
    });
    // The window's width changes the segments', and so does the font when it arrives.
    const resized = new ResizeObserver(() => {
        fill(background);
        fill(shadow);
    });
    for (const segment of document.querySelectorAll(".segmented button")) {
        resized.observe(segment);
    }
    show();
    return {
        setAppLook(look) {
            appLook = look;
            show();
        },
        open: () => setOpen(true),
        close: () => setOpen(false),
        get isOpen() {
            return isOpen;
        },
    };
}
