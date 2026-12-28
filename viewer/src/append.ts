// What goes into the player's SourceBuffer (the compatibility spec's contracts/viewer-delay.md,
// "Appending", FR-017): pure. Pieces that piled up while it was busy go in one append, and a full
// buffer is freed of what was already played before the live is loaded again.

/** The most joined in one append, in bytes. */
export const JOIN_MAX = 1024 * 1024;
/** What stays behind the playhead when the buffer is full, in s: a key frame's interval, as a
    removal goes on to the next key frame. */
export const KEEP_WHEN_FULL = 1;

/** Takes from the front of `queue` what goes in the next append: all that fits in `JOIN_MAX`, or its
    first piece alone when that is larger; null when it is empty. */
export function takeJoined(queue: Uint8Array<ArrayBuffer>[]): Uint8Array<ArrayBuffer> | null {
  let count = 0;
  let size = 0;
  while (count < queue.length && (count === 0 || size + queue[count].length <= JOIN_MAX)) {
    size += queue[count].length;
    count += 1;
  }
  const pieces = queue.splice(0, count);
  if (pieces.length <= 1) {
    return pieces[0] ?? null;
  }
  const joined = new Uint8Array(size);
  let at = 0;
  for (const piece of pieces) {
    joined.set(piece, at);
    at += piece.length;
  }
  return joined;
}

/** An append that threw. */
export interface Refusal {
  readonly error: unknown;
  /** The same data was refused just before. */
  readonly again: boolean;
  /** The playhead, in s. */
  readonly current: number;
  /** Where the buffer starts, in s; null when it is empty. */
  readonly start: number | null;
}

/** The time before which to remove, to append the same data again after it; null to load the live
    again: another error, a second refusal in a row, or nothing old enough to remove. */
export function freeBefore({ error, again, current, start }: Refusal): number | null {
  const full = error instanceof Error && error.name === "QuotaExceededError";
  const cut = current - KEEP_WHEN_FULL;
  return full && !again && start !== null && start < cut ? cut : null;
}
