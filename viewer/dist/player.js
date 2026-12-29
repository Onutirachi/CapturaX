// The player (research R7, FR-024, FR-024b, FR-029): `ManagedMediaSource` (Safari 17.1+), else
// `MediaSource`, when it supports the codecs of the stream's `X-Codecs` header: one `fetch` of
// `/live.mp4` read as a stream into one SourceBuffer, the live edge kept by edge.ts. Else the
// browser's own HLS on `/hls/live.m3u8`; `?hls` in the page's address forces it (quickstart
// SC-004). Else the page says the browser cannot play the live. A read with no byte for 3 s, or
// one that ends, is fetched again. A stream refused for a passing reason (the server full or
// restarting) is asked for again after growing waits (retry.ts).
import { freeBefore, takeJoined } from "./append.js";
import { PERIOD_MS, dropped, fresh, isStall, reloaded, resumed, stalled, steer } from "./edge.js";
import { retryAfter, retryWait } from "./retry.js";
/** No byte for this long restarts the read. */
const STALL_MS = 3000;
/** A fetch nobody answered, or a read that ended, is tried again after this long. */
const RETRY_MS = 1000;
/** A full live is asked for a place again after this long (FR-017). */
const FULL_RETRY_MS = 5000;
/** `ManagedMediaSource` where the browser has it, else `MediaSource`, else null. */
function mediaSourceClass() {
    const managed = window.ManagedMediaSource;
    if (managed !== undefined) {
        return managed;
    }
    return typeof MediaSource === "undefined" ? null : MediaSource;
}
/** The type `isTypeSupported` and `addSourceBuffer` take for the header's codecs. */
export function mimeType(codecs) {
    const list = codecs
        .split(",")
        .map((codec) => codec.trim())
        .filter((codec) => codec !== "");
    return `video/mp4; codecs="${list.join(", ")}"`;
}
export class Player {
    constructor(video, key, forceHls, events) {
        /** The current read, aborted on stop or restart. */
        this.abort = null;
        this.timers = [];
        this.running = false;
        this.hls = false;
        this.edge = fresh;
        /** Where the load, or the last seek, put the playhead, in s. */
        this.from = 0;
        this.url = null;
        /** Refusals in a row that waiting can help; kept across `start`, which each new try calls. */
        this.refusals = 0;
        this.video = video;
        this.key = key;
        this.forceHls = forceHls;
        this.events = events;
        video.addEventListener("playing", () => {
            if (this.running) {
                this.edge = resumed(this.edge, performance.now());
                this.events.playing();
            }
        });
        video.addEventListener("waiting", () => {
            if (this.running) {
                const wait = {
                    current: video.currentTime,
                    from: this.from,
                    seeking: video.seeking,
                    paused: video.paused,
                    hidden: document.hidden,
                };
                if (isStall(wait)) {
                    this.edge = stalled(this.edge, performance.now());
                }
                this.events.stalled();
            }
        });
        video.addEventListener("seeking", () => {
            this.from = video.currentTime;
        });
        video.addEventListener("pause", () => {
            this.edge = dropped(this.edge);
        });
        document.addEventListener("visibilitychange", () => {
            if (document.hidden) {
                this.edge = dropped(this.edge);
            }
        });
        if (forceHls || mediaSourceClass() === null) {
            this.hls = true;
        }
    }
    /** The delay kept behind the live's edge now, in s; null with the browser's own HLS, which keeps its own. */
    get target() {
        return this.hls ? null : this.edge.target;
    }
    /** Starts playing (again): a new read, the last frame left on the video until it plays. */
    start() {
        this.stop();
        this.running = true;
        if (this.hls) {
            void this.startHls();
        }
        else {
            void this.startMse();
        }
    }
    /** Stops reading; the video keeps its last frame. */
    stop() {
        this.running = false;
        this.abort?.abort();
        this.abort = null;
        for (const timer of this.timers) {
            window.clearInterval(timer);
            window.clearTimeout(timer);
        }
        this.timers = [];
    }
    /** Stops receiving in the background (FR-024c). The browser's own HLS goes on reading until its source
        is gone, and its last frame with it. */
    release() {
        this.stop();
        if (this.hls) {
            this.video.removeAttribute("src");
            this.video.load();
        }
    }
    /** The native HLS fallback, or `unsupported` when the browser has none. */
    async startHls() {
        if (this.video.canPlayType("application/vnd.apple.mpegurl") === "") {
            this.running = false;
            this.events.unsupported();
            return;
        }
        const url = `/hls/live.m3u8?k=${encodeURIComponent(this.key)}`;
        // The video element does not say why it was refused: the playlist is asked for first.
        const abort = new AbortController();
        this.abort = abort;
        try {
            const response = await fetch(url, { signal: abort.signal });
            if (response.status === 403) {
                await this.refused(response, abort);
                return;
            }
            if (abort.signal.aborted) {
                return;
            }
            if (!response.ok) {
                this.wait(response);
                return;
            }
            this.refusals = 0;
            this.events.opened();
        }
        catch {
            // Nobody answered: the video's own error tries again.
        }
        if (abort.signal.aborted) {
            return;
        }
        this.video.src = url;
        void this.video.play().catch(() => undefined);
        this.video.onerror = () => {
            if (this.running) {
                this.events.stalled();
                this.later(() => this.start(), RETRY_MS);
            }
        };
    }
    /** A `403` to the read of `abort`: a full live is asked again later; a refused key is the page's. */
    async refused(response, abort) {
        const body = await response.json().catch(() => null);
        if (abort.signal.aborted) {
            return;
        }
        if (body !== null && body.full === true) {
            this.events.full();
            this.later(() => this.start(), FULL_RETRY_MS);
        }
        else {
            this.running = false;
            this.events.refused();
        }
    }
    /** Refused for a reason that passes: asked again after a growing wait. A `live` that comes after
        a `restarting` starts at once. */
    wait(response) {
        this.events.stalled();
        this.later(() => this.start(), retryWait(this.refusals, retryAfter(response), Math.random()));
        this.refusals += 1;
    }
    /** The continuous path: the fetch, then the MediaSource fed from it. */
    async startMse() {
        const abort = new AbortController();
        this.abort = abort;
        let response;
        try {
            response = await fetch(`/live.mp4?k=${encodeURIComponent(this.key)}`, { signal: abort.signal });
        }
        catch {
            this.retry(abort);
            return;
        }
        if (abort.signal.aborted) {
            return;
        }
        if (response.status === 403) {
            await this.refused(response, abort);
            return;
        }
        if (!response.ok) {
            this.wait(response);
            return;
        }
        this.refusals = 0;
        if (response.body === null) {
            this.retry(abort);
            return;
        }
        this.events.opened();
        const type = mimeType(response.headers.get("X-Codecs") ?? "");
        const Source = mediaSourceClass();
        if (Source === null || !Source.isTypeSupported(type)) {
            abort.abort();
            this.hls = true;
            this.start();
            return;
        }
        this.feed(Source, type, response.body.getReader(), abort);
    }
    /** A new MediaSource on the video, fed with the read's bytes as they come. */
    feed(Source, type, reader, abort) {
        const source = new Source();
        // ManagedMediaSource plays only with remote playback off.
        this.video.disableRemotePlayback = true;
        if (this.url !== null) {
            URL.revokeObjectURL(this.url);
        }
        this.url = URL.createObjectURL(source);
        this.video.src = this.url;
        this.edge = reloaded(this.edge);
        this.from = 0;
        const queue = [];
        let buffer = null;
        let lastByte = performance.now();
        let started = false;
        let removing = null;
        // What a full buffer refused, to append again once freed.
        let refused = null;
        const pump = () => {
            if (buffer === null || buffer.updating || abort.signal.aborted) {
                return;
            }
            if (removing !== null) {
                const end = removing;
                removing = null;
                try {
                    buffer.remove(0, end);
                    return;
                }
                catch {
                    // Nothing removable now; appends go on.
                }
            }
            const next = refused ?? takeJoined(queue);
            if (next === null) {
                return;
            }
            try {
                buffer.appendBuffer(next);
                refused = null;
            }
            catch (error) {
                try {
                    const cut = freeBefore({
                        error,
                        again: refused !== null,
                        current: this.video.currentTime,
                        start: buffer.buffered.length > 0 ? buffer.buffered.start(0) : null,
                    });
                    if (cut !== null) {
                        refused = next;
                        // Its `updateend` pumps again.
                        buffer.remove(0, cut);
                        return;
                    }
                }
                catch {
                    // The source is closed.
                }
                // Read again from the next key chunk.
                this.retry(abort);
                return;
            }
            if (!started) {
                started = true;
                void this.video.play().catch(() => undefined);
            }
        };
        source.addEventListener("sourceopen", () => {
            try {
                buffer = source.addSourceBuffer(type);
                buffer.mode = "segments";
            }
            catch {
                abort.abort();
                this.hls = true;
                this.start();
                return;
            }
            buffer.addEventListener("updateend", pump);
            pump();
        });
        const read = async () => {
            for (;;) {
                let result;
                try {
                    result = await reader.read();
                }
                catch {
                    break;
                }
                if (result.done) {
                    break;
                }
                lastByte = performance.now();
                queue.push(result.value);
                pump();
            }
            // The read ended (or was aborted): read again unless the page stopped it.
            this.retry(abort);
        };
        void read();
        this.every(() => {
            if (abort.signal.aborted) {
                return;
            }
            if (performance.now() - lastByte > STALL_MS) {
                this.events.stalled();
                abort.abort();
                return;
            }
            const action = this.steer();
            if (action !== null) {
                removing = action;
                pump();
            }
        }, PERIOD_MS);
    }
    /** One look of the edge control; the time before which to remove, if any. */
    steer() {
        const video = this.video;
        const buffered = [];
        for (let i = 0; i < video.buffered.length; i += 1) {
            buffered.push([video.buffered.start(i), video.buffered.end(i)]);
        }
        const { edge, action } = steer(this.edge, {
            now: performance.now(),
            current: video.currentTime,
            buffered,
            rate: video.playbackRate,
            paused: video.paused,
        });
        this.edge = edge;
        if (action.seek !== null) {
            video.currentTime = action.seek;
        }
        if (video.playbackRate !== action.rate) {
            video.playbackRate = action.rate;
        }
        return action.removeBefore;
    }
    /** The read of `abort` failed or ended: a new one shortly, unless stopped or replaced. */
    retry(abort) {
        if (!this.running || this.abort !== abort) {
            return;
        }
        abort.abort();
        this.events.stalled();
        this.later(() => {
            if (this.running && this.abort === abort) {
                this.start();
            }
        }, RETRY_MS);
    }
    later(run, ms) {
        this.timers.push(window.setTimeout(run, ms));
    }
    every(run, ms) {
        this.timers.push(window.setInterval(run, ms));
    }
}
