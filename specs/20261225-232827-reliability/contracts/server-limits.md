# Contract: Limits of the Live's Server

Changes to the direct link spec's [HTTP contract](../../20261210-141616-direct-link/contracts/http.md);
everything not listed stays. Routes, headers and the viewer page do not change.

| Limit | Value | Past it |
|---|---|---|
| Client | IPv4 address or IPv6 /64 network | |
| Connections | 128 in all, 64 per client | see below; per client: `429`, as today |
| Requests | 30 a second, 400 at once, per client | `429`, as today |
| Client records | 4,096 | the idle one unused the longest is dropped; all in use: `503` |
| Wrong passwords per client | as today | as today |
| Wrong passwords in all | 20 in the last minute | every answer to `POST /api/key` comes 2 s late, right or wrong |
| `/live.mp4` per key | 2 | the oldest one closes |
| Time for a request's head | 5 s; 1 s above 96 connections | closed, as today |

## When connections run out

| Connections open | A request with a valid key | Any other request |
|---|---|---|
| up to 112 | served | served |
| 113 to 128 | served | `503`, closed |
| 128, one more arrives | the connection waiting the longest with no request in progress is closed, then the row above | the same |

If all 128 have a request in progress, the new connection gets `503`, as today.

## Rules to test

1. 10,000 addresses of one /64 make one client record.
2. An IPv4 client that arrives as `::ffff:a.b.c.d` and as `a.b.c.d` is one client.
3. The 2 s wait holds no lock: event streams, video and other requests go on during it.
4. The wait ends once the last minute has 20 wrong passwords or fewer.
5. A viewer already watching sees no gap in any of these cases.
6. A server that cannot start its threads returns an error, and the port is free again.
