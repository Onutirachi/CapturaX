// The growing wait after a refusal that passes (source fixes research R3): the server full or
// restarting. No DOM.

/** The first wait, doubled at each refusal in a row up to `LONGEST_MS` (hls.js's defaults). */
const FIRST_MS = 1000;
const LONGEST_MS = 8000;

/** How long to wait after a refusal, with `refusals` in a row before it: not under the server's
    `Retry-After`, plus up to half at random so that pages refused together do not all return
    together. */
export function retryWait(refusals: number, retryAfterMs: number, random: number): number {
  const growing = Math.min(FIRST_MS * 2 ** refusals, LONGEST_MS);
  return Math.max(growing, retryAfterMs) * (1 + random / 2);
}

/** The answer's `Retry-After` in ms; 0 without one in seconds. */
export function retryAfter(response: Response): number {
  const ms = Number(response.headers.get("Retry-After") ?? "") * 1000;
  return ms > 0 ? ms : 0;
}
