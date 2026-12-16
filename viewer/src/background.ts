// A page nobody sees or hears stops receiving the live (FR-024c): after 30 s in the background with
// the sound off, until it is seen or heard again. Saves the streamer's upload.

import type { Clock } from "./popover.js";

/** How long a page stays unseen and unheard before it stops. */
export const STOP_AFTER_MS = 30_000;

/** What the page knows about who watches it. */
export interface Attention {
  /** The tab is in the background (or its window minimized or covered). */
  readonly hidden: boolean;
  /** The sound is off. */
  readonly silent: boolean;
  /** The video is in picture-in-picture: seen with its tab in the background. */
  readonly floating: boolean;
}

export class Background {
  /** The page stopped receiving and waits to be seen. */
  stopped = false;
  private timer: number | null = null;
  private readonly clock: Clock;
  private readonly stop: () => void;
  private readonly play: () => void;

  constructor(clock: Clock, stop: () => void, play: () => void) {
    this.clock = clock;
    this.stop = stop;
    this.play = play;
  }

  /** Something about the page changed. */
  look({ hidden, silent, floating }: Attention): void {
    if (hidden && silent && !floating) {
      if (!this.stopped) {
        this.timer ??= this.clock.set(() => {
          this.timer = null;
          this.stopped = true;
          this.stop();
        }, STOP_AFTER_MS);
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

interface WebkitVideo extends HTMLVideoElement {
  readonly webkitPresentationMode?: string;
}

/** Watches the page and `video`. Firefox tells pages nothing about its picture-in-picture. */
export function startBackground(video: WebkitVideo, stop: () => void, play: () => void): Background {
  const clock: Clock = {
    set: (run, ms) => window.setTimeout(run, ms),
    clear: (id) => window.clearTimeout(id),
  };
  const background = new Background(clock, stop, play);
  const look = (): void =>
    background.look({
      hidden: document.visibilityState === "hidden",
      silent: video.muted || video.volume === 0,
      floating:
        (document.pictureInPictureElement ?? null) !== null || video.webkitPresentationMode === "picture-in-picture",
    });
  document.addEventListener("visibilitychange", look);
  for (const kind of ["volumechange", "enterpictureinpicture", "leavepictureinpicture", "webkitpresentationmodechanged"]) {
    video.addEventListener(kind, look);
  }
  look();
  return background;
}
