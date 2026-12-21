// One tab per browser plays the live (FR-028a): a tab that starts to watch tells the browser's other
// tabs on the same address, and the one playing lets go. `BroadcastChannel` and not Web Locks: the
// page comes over plain HTTP, where browsers have no locks.
/** Whether the tab holding `mine` (null: it holds nothing) gives way to `theirs`: the last to start
    wins, and both tabs decide the same. Pure. */
export function yields(mine, theirs) {
    if (mine === null || theirs.at !== mine.at) {
        return mine === null || theirs.at > mine.at;
    }
    return theirs.tab > mine.tab;
}
/** The claim in a message, or null when it is not one. */
export function readClaim(data) {
    const { at, tab } = (data ?? {});
    return typeof at === "number" && typeof tab === "string" ? { at, tab } : null;
}
/** Listens to the other tabs, `taken` called with each one's claim; what comes back makes and sends
    this tab's claim. A browser without `BroadcastChannel` keeps every tab playing. */
export function startTabs(taken) {
    const tab = Array.from(crypto.getRandomValues(new Uint32Array(2)), (n) => n.toString(36)).join("-");
    const channel = typeof BroadcastChannel === "undefined" ? null : new BroadcastChannel("capturax.live");
    channel?.addEventListener("message", (event) => {
        const theirs = readClaim(event.data);
        if (theirs !== null) {
            taken(theirs);
        }
    });
    return () => {
        const mine = { at: Date.now(), tab };
        channel?.postMessage(mine);
        return mine;
    };
}
