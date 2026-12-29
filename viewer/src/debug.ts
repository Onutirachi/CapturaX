// The delay measurement aid (research R18, quickstart SC-004): with `?debug` in the page's address
// and only when the app runs with `CAPTURAX_LIVE_DEBUG=1` (`/api/time` answers), an overlay shows
// the PC's time synced over `/api/time` (the best of 5 round trips), the buffer ahead of the
// playhead and its target, the rate and the frame counts. Photographed beside the PC's clock page captured as the
// live's source, the two times give the delay. A measuring aid, not the page's UI: its labels are
// not translated.

/** One round trip to `/api/time`: the page's clock before and after (ms), and the PC's answer. */
export interface Trip {
  readonly sent: number;
  readonly received: number;
  readonly pc: number;
}

/**
 * The PC's clock minus the page's (ms) from the trip with the shortest round trip, the PC's time
 * taken at its middle; null without trips.
 */
export function bestOffset(trips: readonly Trip[]): number | null {
  let best: Trip | null = null;
  for (const trip of trips) {
    if (best === null || trip.received - trip.sent < best.received - best.sent) {
      best = trip;
    }
  }
  return best === null ? null : best.pc - (best.sent + best.received) / 2;
}

/** `HH:MM:SS.mmm` of a time in ms since the Unix epoch, in the page's time zone. */
export function clockText(ms: number): string {
  const date = new Date(ms);
  const two = (n: number): string => String(n).padStart(2, "0");
  return `${two(date.getHours())}:${two(date.getMinutes())}:${two(date.getSeconds())}.${String(
    date.getMilliseconds(),
  ).padStart(3, "0")}`;
}

/** How many round trips are made. */
const TRIPS = 5;
/** The syncing waits this long after the page loads, so its requests do not join the load's. */
const SYNC_AFTER_MS = 1500;

/** The overlay's line on the delay; `target` is null when the browser keeps its own. */
export function delayText(ahead: number, target: number | null, rate: number): string {
  const goal = target === null ? "" : `  target ${target.toFixed(2)} s`;
  return `ahead ${ahead.toFixed(2)} s${goal}  rate ${rate.toFixed(2)}`;
}

/** Starts the overlay when the page asks for it and the server has `/api/time`; `target` tells the delay
    the player keeps. */
export async function startDebug(video: HTMLVideoElement, target: () => number | null): Promise<void> {
  if (!new URLSearchParams(location.search).has("debug")) {
    return;
  }
  await new Promise((resolve) => window.setTimeout(resolve, SYNC_AFTER_MS));
  const trips: Trip[] = [];
  for (let i = 0; i < TRIPS; i += 1) {
    const sent = Date.now();
    let pc: unknown;
    try {
      const response = await fetch("/api/time");
      if (!response.ok) {
        return;
      }
      pc = ((await response.json()) as { t?: unknown }).t;
    } catch {
      return;
    }
    const received = Date.now();
    if (typeof pc !== "number") {
      return;
    }
    trips.push({ sent, received, pc });
    await new Promise((resolve) => window.setTimeout(resolve, 100));
  }
  const offset = bestOffset(trips);
  const overlay = document.getElementById("debug");
  if (offset === null || overlay === null) {
    return;
  }
  overlay.hidden = false;
  const draw = (): void => {
    const buffered = video.buffered;
    const end = buffered.length > 0 ? buffered.end(buffered.length - 1) : video.currentTime;
    const quality = video.getVideoPlaybackQuality?.();
    overlay.textContent = [
      `PC ${clockText(Date.now() + offset)}`,
      delayText(end - video.currentTime, target(), video.playbackRate),
      quality === undefined
        ? ""
        : `frames ${quality.totalVideoFrames}  dropped ${quality.droppedVideoFrames}`,
    ].join("\n");
    window.requestAnimationFrame(draw);
  };
  draw();
}
