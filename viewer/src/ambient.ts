// The ambient light (FR-027; the app's F9, preview extras FR-002): on each video frame the picture
// is reduced to the 32 × 18 field (2× steps, as the app's box chain), eased toward it with the
// app's time constant, blurred, then drawn smooth (glow.ts) on the 128 × 72 canvas stretched behind
// the video. The viewer's choice and intensity are kept in the browser (prefs.ts); on at first.

import {
  FIELD_HEIGHT,
  FIELD_WIDTH,
  blur,
  draw,
  due,
  ease,
  fieldFrom,
} from "./glow.js";
import { AMBIENT_KEY, INTENSITY_KEY, readAmbient, readIntensity } from "./prefs.js";
import { keep, stored } from "./store.js";

/** The reduction's sizes: the first from the video, each next one half the last. */
const CHAIN: readonly (readonly [number, number])[] = [
  [512, 288],
  [256, 144],
  [128, 72],
  [64, 36],
  [FIELD_WIDTH, FIELD_HEIGHT],
];

export class Ambient {
  on: boolean;
  /** In percent, 0–100. */
  intensity: number;
  private readonly canvas: HTMLCanvasElement;
  private readonly video: HTMLVideoElement;
  private readonly shown: CanvasRenderingContext2D | null;
  private readonly steps: { canvas: HTMLCanvasElement; context: CanvasRenderingContext2D }[] = [];
  private readonly image: ImageData | null;
  private history: Float32Array | null = null;
  private last: number | null = null;
  private running = false;

  constructor(canvas: HTMLCanvasElement, video: HTMLVideoElement) {
    this.canvas = canvas;
    this.video = video;
    this.shown = canvas.getContext("2d");
    this.image = this.shown?.createImageData(canvas.width, canvas.height) ?? null;
    CHAIN.forEach(([width, height], i) => {
      const step = document.createElement("canvas");
      step.width = width;
      step.height = height;
      // The last step is read back every frame.
      const context = step.getContext("2d", { willReadFrequently: i === CHAIN.length - 1 });
      if (context !== null) {
        context.imageSmoothingEnabled = true;
        context.imageSmoothingQuality = "high";
        this.steps.push({ canvas: step, context });
      }
    });
    this.on = readAmbient(stored(AMBIENT_KEY));
    this.intensity = readIntensity(stored(INTENSITY_KEY));
    this.apply();
  }

  /** Turns it on or off, and keeps the choice. */
  set(on: boolean): void {
    this.on = on;
    keep(AMBIENT_KEY, on ? "1" : "0");
    this.apply();
  }

  /** Sets the intensity (which turns it on), and keeps it. */
  setIntensity(percent: number): void {
    this.intensity = Math.min(100, Math.max(0, Math.round(percent)));
    keep(INTENSITY_KEY, String(this.intensity));
    if (!this.on) {
      this.set(true);
    } else {
      this.apply();
    }
  }

  private apply(): void {
    document.body.dataset.ambient = this.on ? "on" : "off";
    document.body.style.setProperty("--intensity", String(this.intensity / 100));
    if (this.on && !this.running) {
      this.running = true;
      this.last = null;
      this.next();
    }
  }

  /** Waits for the next video frame (or animation frame where frames cannot be awaited). */
  private next(): void {
    if (!this.on) {
      this.running = false;
      return;
    }
    // Older Safari has no video frame callback.
    if (typeof (this.video as Partial<HTMLVideoElement>).requestVideoFrameCallback === "function") {
      this.video.requestVideoFrameCallback((now) => this.frame(now));
    } else {
      window.requestAnimationFrame((now) => this.frame(now));
    }
  }

  private frame(now: number): void {
    // A frame is there to draw (HAVE_CURRENT_DATA).
    if (this.video.readyState >= 2 && this.steps.length === CHAIN.length && this.image !== null) {
      const when = due(this.last, now);
      if (when.kind !== "wait") {
        this.update(when.kind === "fill" ? 1 : when.factor);
        this.last = now;
      }
    }
    this.next();
  }

  private update(factor: number): void {
    let from: CanvasImageSource = this.video;
    for (const { canvas, context } of this.steps) {
      context.drawImage(from, 0, 0, canvas.width, canvas.height);
      from = canvas;
    }
    const last = this.steps[this.steps.length - 1].context;
    const field = fieldFrom(last.getImageData(0, 0, FIELD_WIDTH, FIELD_HEIGHT).data);
    if (this.history === null || factor >= 1) {
      this.history = field;
    } else {
      ease(this.history, field, factor);
    }
    const image = this.image as ImageData;
    draw(blur(this.history, FIELD_WIDTH, FIELD_HEIGHT), FIELD_WIDTH, FIELD_HEIGHT, image.width, image.height, image.data);
    this.shown?.putImageData(image, 0, 0);
  }
}
