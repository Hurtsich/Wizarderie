# One stream for every tab of a browser

**Date:** 2026-12-24
**Context.** The same first pass: after a score of page loads in one tab a navigation waited 30 s, then 29 s
again; `ss` showed exactly six established connections to the port each time. HTTP/1.1 gives a browser six
connections to an origin, and every tab of the board held its own `/api/stream` — a page opened in a new tab
took one more. Measured with Chromium against the board: seven tabs, seven streams, the seventh page load
never completed (its `goto` timed out at 30 s) because all six connections were busy; one tab alone
reloaded 30 times in 100 to 190 ms and held no extra connection.

## Choice

One tab of a browser holds the stream, chosen by a **Web Lock** (`navigator.locks`, `wzdr.journal.stream`),
and hands every event to the other tabs over a `BroadcastChannel` of the same name
(`app/src/api/stream.ts`).

- The lock is the browser's: a tab that reloads or closes releases it — there is no `unload` handler to
  miss — and the next waiting tab takes over and connects from the last event id it saw.
- A tab that holds no lock asks (`hello`) and the holder answers (`ready`); `html[data-stream="live"]`
  says a page follows the journal now, whatever its role.
- The events reach a subscriber only when they are newer than the cursor it subscribed with.
- A refusal of the credential (`401`) is told once to the holder and to every tab (`refused`); no tab
  reconnects then. When another tab signed in again meanwhile, the holder connects under that session instead.
- `pagehide` lets the lock go at once (a page in the back/forward cache holds none); `pageshow` asks for it
  again.
- A browser without Web Locks or `BroadcastChannel` falls back to a connection per tab, as before.

## Consequences

- Seven tabs hold one connection, and every one of them follows the journal; the tab that held it can close
  and the others stay live (`app/e2e/stream.spec.ts` measures one `/api/stream` request for seven tabs, and a
  second one after the holder closed).
- 60 reloads in one tab never wait for a connection (`requestStart` of each navigation under a second, its
  signature being 30 s when six streams sat in the pool).
- On the server, the stream of a page ends when its session ends (`DELETE /api/session`, or a new sign-in
  of the same browser; `wait_session_end` in `crates/wzdr-server/src/routes/events.rs`).
