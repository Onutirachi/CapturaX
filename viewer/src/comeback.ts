// The ended page's return (FR-020): a page showing "Live ended" asks `/api/status` every
// `COMEBACK_EVERY_MS` for `COMEBACK_FOR_MS` and reloads when a new live answers. Pure.

/** How often the ended page asks whether a live is back. */
export const COMEBACK_EVERY_MS = 5000;

/** How long the ended page keeps asking. */
export const COMEBACK_FOR_MS = 30 * 60 * 1000;

/** A `/api/status` body of a running live: `live` or `minimized` (a restart or the old run's end
    reads as `restarting`). */
export function liveAgain(status: unknown): boolean {
  const state = (status as { state?: unknown } | null)?.state;
  return state === "live" || state === "minimized";
}

/** Whether the page still asks, `elapsed` ms after it showed "Live ended". */
export function stillAsking(elapsed: number): boolean {
  return elapsed < COMEBACK_FOR_MS;
}
