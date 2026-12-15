// The viewer key (research R9, FR-018): `POST /api/key` with the live's password, empty when it has
// none, and what each answer means to the page.

/** What the server said to a password. */
export type Answer =
  | { kind: "key"; key: string }
  /** Not the password. */
  | { kind: "wrong" }
  /** No try is answered before `ms` (repeated failures, or the server's limits). */
  | { kind: "wait"; ms: number }
  /** Nobody answers: the live is over or the network is down. */
  | { kind: "gone" };

/** The longest password the server takes, in bytes (contracts/http.md). */
const MAX_BYTES = 256;
/** The wait when a refusal does not say one. */
const WAIT_MS = 2000;

/** Whether a `/api/status` body says the live has a password. */
export function needsPassword(status: unknown): boolean {
  return (status as { password?: unknown } | null)?.password === true;
}

/** Asks for a key with `password`. `known`, the key this browser has, comes back while the live
    still has it: the browser's tabs are one viewer (FR-028a). */
export async function askKey(
  password: string,
  known: string | null,
  post: (url: string, init: RequestInit) => Promise<Response> = (url, init) => fetch(url, init),
): Promise<Answer> {
  if (new TextEncoder().encode(password).length > MAX_BYTES) {
    return { kind: "wrong" };
  }
  let response: Response;
  try {
    response = await post(known === null ? "/api/key" : `/api/key?k=${encodeURIComponent(known)}`, {
      method: "POST",
      headers: { "Content-Type": "text/plain; charset=utf-8" },
      body: password,
    });
  } catch {
    return { kind: "gone" };
  }
  if (response.ok) {
    const body: unknown = await response.json().catch(() => null);
    const key = (body as { key?: unknown } | null)?.key;
    return typeof key === "string" ? { kind: "key", key } : { kind: "gone" };
  }
  if (response.status === 401) {
    return { kind: "wrong" };
  }
  const wait = Number(response.headers.get("Retry-After") ?? "") * 1000;
  return { kind: "wait", ms: wait > 0 ? wait : WAIT_MS };
}
