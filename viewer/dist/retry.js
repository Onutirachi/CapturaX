// The growing wait after a refusal that passes (source fixes research R3): the server full or
// restarting. And the page's updates, opened again after one (R5). No DOM: the clock, the requests
// and the event stream are the page's or a test's.
/** The first wait, doubled at each refusal in a row up to `LONGEST_MS` (hls.js's defaults). */
const FIRST_MS = 1000;
const LONGEST_MS = 8000;
/** How long to wait after a refusal, with `refusals` in a row before it: not under the server's
    `Retry-After`, plus up to half at random so that pages refused together do not all return
    together. */
export function retryWait(refusals, retryAfterMs, random) {
    const growing = Math.min(FIRST_MS * 2 ** refusals, LONGEST_MS);
    return Math.max(growing, retryAfterMs) * (1 + random / 2);
}
/** The answer's `Retry-After` in ms; 0 without one in seconds. */
export function retryAfter(response) {
    const ms = Number(response.headers.get("Retry-After") ?? "") * 1000;
    return ms > 0 ? ms : 0;
}
/** `EventSource.CLOSED`: the browser gave up and does not connect again by itself. */
const CLOSED = 2;
/** The server's updates over an event stream. The browser connects again by itself after a break, but
    a refusal (and in Firefox some network errors) ends the stream for good without its status: the
    same address is then asked after a growing wait, and the stream opened again once accepted. */
export class Updates {
    constructor(url, page) {
        this.url = url;
        this.page = page;
        this.source = null;
        this.timer = null;
        this.asking = null;
        this.refusals = 0;
        this.closed = false;
        this.open();
    }
    /** Ends the stream and any try to open it. */
    close() {
        this.closed = true;
        this.source?.close();
        this.asking?.abort();
        if (this.timer !== null) {
            this.page.clock.clear(this.timer);
        }
    }
    open() {
        const source = this.page.open(this.url);
        this.source = source;
        source.addEventListener("open", () => {
            this.refusals = 0;
        });
        source.addEventListener("state", (event) => {
            if (!this.closed) {
                this.page.state(event.data);
            }
        });
        source.addEventListener("error", () => {
            if (!this.closed && this.source === source && source.readyState === CLOSED) {
                this.source = null;
                this.wait(0);
            }
        });
    }
    wait(retryAfterMs) {
        const ms = retryWait(this.refusals, retryAfterMs, this.page.random());
        this.refusals += 1;
        this.timer = this.page.clock.set(() => {
            this.timer = null;
            void this.probe();
        }, ms);
    }
    /** Asks for the stream only to learn the status: the answer is dropped at its headers. */
    async probe() {
        const asking = new AbortController();
        this.asking = asking;
        let response = null;
        try {
            response = await this.page.ask(this.url, { signal: asking.signal, cache: "no-store" });
        }
        catch {
            // Nobody answered.
        }
        asking.abort();
        if (this.closed) {
            return;
        }
        if (response?.ok === true) {
            this.open();
        }
        else if (response?.status === 403) {
            this.page.refused();
        }
        else {
            this.wait(response === null ? 0 : retryAfter(response));
        }
    }
}
