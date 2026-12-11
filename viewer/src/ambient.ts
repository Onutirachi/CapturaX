// The ambient light (FR-027, research R7, the app's F9): a 32×18 canvas drawn from the video 10
// times a second, scaled up behind the video with a blur (style.css). The viewer's choice is kept
// in the browser's `localStorage`; off at first, as in the app.

const KEY = "capturax.ambient";
const PERIOD_MS = 100;

export class Ambient {
  private readonly canvas: HTMLCanvasElement;
  private readonly video: HTMLVideoElement;
  private readonly context: CanvasRenderingContext2D | null;
  private timer: number | null = null;
  on: boolean;

  constructor(canvas: HTMLCanvasElement, video: HTMLVideoElement) {
    this.canvas = canvas;
    this.video = video;
    this.context = canvas.getContext("2d");
    this.on = stored();
    this.apply();
  }

  /** Turns it on or off, and keeps the choice. */
  set(on: boolean): void {
    this.on = on;
    try {
      localStorage.setItem(KEY, on ? "1" : "0");
    } catch {
      // Private browsing may refuse it: the choice lasts the page.
    }
    this.apply();
  }

  private apply(): void {
    document.body.dataset.ambient = this.on ? "on" : "off";
    if (this.on && this.timer === null) {
      this.timer = window.setInterval(() => this.draw(), PERIOD_MS);
      this.draw();
    } else if (!this.on && this.timer !== null) {
      window.clearInterval(this.timer);
      this.timer = null;
    }
  }

  private draw(): void {
    // A frame is there to draw (HAVE_CURRENT_DATA).
    if (this.context === null || this.video.readyState < 2) {
      return;
    }
    this.context.drawImage(this.video, 0, 0, this.canvas.width, this.canvas.height);
  }
}

function stored(): boolean {
  try {
    return localStorage.getItem(KEY) === "1";
  } catch {
    return false;
  }
}
