# Contract: rules changed by this spec

Each changes a contract of an earlier spec, which the implementation updates in the same commit.

## Reconnection (reliability `reconnection.md`; FR-001, FR-002)

1. No signal keeps its own loop. The first other failure after it starts a **new** record, with its own 60 s for the preview, which shows Reconnecting.
2. In use and blocked: as today. The preview stops; a recording or live goes on trying.
3. A System or app capture that fails is opened again on the same tap at the same steps, without limit. `Unsupported` is never tried again.

## Settings file (app-shell `settings-file.md` rules 5 and 6; FR-005, FR-006)

1. Every read error but "not found" is **unreadable**, never damaged. A damaged file that cannot be renamed is unreadable too.
2. Unreadable: defaults in memory, the notice, and no write, rename or removal in that session.
3. The instance is claimed before the file is read.

## Single instance (app-shell `single-instance.md`; FR-007)

1. The name is released only when the app quits. No error of a connection releases it.
2. A request whose sender already left is still carried out.
3. A second start waits up to 20 s for an answer.

## Viewer page (direct-link http contract; FR-003, FR-004)

| Answer | Stream | Updates |
|---|---|---|
| 200 | plays; count to 0 | open; count to 0 |
| 403 with `full` | asks every 5 s, as today | not given |
| 403 | new key, then password or ended | the same |
| any other | growing wait | growing wait, then the status is asked before opening again |
| none (network) | 1 s, as today | the browser's own; growing wait where it gave up |

## Router (compatibility `router.md`; FR-019, FR-020)

1. Each search round asks the gateway first, when its address is a local one, then the multicast address. The reply may come from any address; today's checks of it stay.
2. A renewal refused for any reason but no answer: `AddPinhole` in the same step. Same id: kept, never deleted. New id: the old one is forgotten after 704 or 606,
   else closed with the openings left.
3. After calls that get no answer at the control address, the router is searched again in the same live; what was opened is asked for again there.
4. A recorded opening answered with 606 or 704 is forgotten, without more tries.

## Partial files (screenshot, recording; FR-017)

The screenshots' cleanup removes only `.CapturaX *.png.part`; the recording's only its own `.mp4.part` beside its recording. Both read the
file's own time, and only files not written for 60 s go.
