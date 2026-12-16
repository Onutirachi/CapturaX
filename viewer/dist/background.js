// A page nobody sees or hears stops receiving the live (FR-024c): after 30 s in the background with
// the sound off, until it is seen or heard again. Saves the streamer's upload.
/** How long a page stays unseen and unheard before it stops. */
export const STOP_AFTER_MS = 30000;
export class Background {
    constructor(clock, stop, play) {
        /** The page stopped receiving and waits to be seen. */
        this.stopped = false;
        this.timer = null;
        this.clock = clock;
        this.stop = stop;
        this.play = play;
    }
    /** Something about the page changed. */
    look({ hidden, silent, floating }) {
        if (hidden && silent && !floating) {
            if (!this.stopped) {
                this.timer ?? (this.timer = this.clock.set(() => {
                    this.timer = null;
                    this.stopped = true;
                    this.stop();
                }, STOP_AFTER_MS));
            }
            return;
        }
        if (this.timer !== null) {
            this.clock.clear(this.timer);
            this.timer = null;
        }
        if (this.stopped) {
            this.stopped = false;
            this.play();
        }
    }
}
/** Watches the page and `video`. Firefox tells pages nothing about its picture-in-picture. */
export function startBackground(video, stop, play) {
    const clock = {
        set: (run, ms) => window.setTimeout(run, ms),
        clear: (id) => window.clearTimeout(id),
    };
    const background = new Background(clock, stop, play);
    const look = () => background.look({
        hidden: document.visibilityState === "hidden",
        silent: video.muted || video.volume === 0,
        floating: (document.pictureInPictureElement ?? null) !== null || video.webkitPresentationMode === "picture-in-picture",
    });
    document.addEventListener("visibilitychange", look);
    for (const kind of ["volumechange", "enterpictureinpicture", "leavepictureinpicture", "webkitpresentationmodechanged"]) {
        video.addEventListener(kind, look);
    }
    look();
    return background;
}
