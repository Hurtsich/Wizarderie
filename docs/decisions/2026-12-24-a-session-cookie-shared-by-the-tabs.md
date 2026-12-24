# A page is signed in by a session cookie its browser's tabs share

**Date:** 2026-12-24
**Context.** The first pass as a user (24/12): opening a card in a new tab led to the sign-in screen. The
token was kept in `sessionStorage`, which is per tab. The decision of 22/12
([`2026-12-22-signing-a-page-in-without-a-token-in-its-address.md`](2026-12-22-signing-a-page-in-without-a-token-in-its-address.md))
had refused a cookie to keep the `Origin` guard the only thing in front of the board; the page still had
to hold the token, and a script could read it.

## Choice

`POST /api/session` no longer answers a token: it opens a session in the server's memory and sets one
cookie, `wzdr_session_<port>`, which is `HttpOnly`, `SameSite=Strict`, host-only (no `Domain`), `Path=/`,
with no `Max-Age`. What the cookie holds is a secret of its own (32 random bytes, kept hashed), never the
token. The sign-in accepts a one-time code of `wzdr open` or a token typed by hand; the answer is `204`,
no body.

- `DELETE /api/session` closes the session and clears the cookie.
- The streams a session opened stop when it ends: every tab of that browser is signed out with the one
  that clicked « Se déconnecter » (`app/src/App.tsx` reads the refusal as a sign-out).
- The port is in the cookie's name because a cookie is shared by every port of a host: two boards of
  `127.0.0.1` keep separate sessions.
- The desktop shell is unchanged: its token travels over Tauri IPC and its routes still take
  `Authorization: Bearer`. A token of `#token=…` (the test rigs) still travels in that header.

## Why not the alternatives

- *A token in `localStorage`*: a new tab would be signed in, and any script of the page could read the
  token. The objective was that no script holds it.
- *A session token of its own, in a header*: the page would have to read it, so it would live in script
  reach again, and a new tab would still ask for it.
- *A cookie set at `wzdr open` only*: the sign-in screen (a typed code or token) would have no way in.

## What remains, said plainly

- A browser sends the cookie on its own; the `Origin` / `Host` guard and CORS stay the boundary for a
  page of another origin, as the 22/12 decision foresaw. Another port of `127.0.0.1` is another origin
  and the same site, so the cookie is sent there and the answer is `403 forbidden` with no
  `Access-Control-Allow-Origin`: measured in a browser (`app/e2e/session.spec.ts`) and against the server
  (`crates/wzdr-server/tests/auth.rs`). A program on the machine that can open the port can read
  `<home>/token` as well.
- Sessions live in memory: a restart of the server signs every browser out (`wzdr open` or the typed
  token brings it back). At most 64 are open at once; the oldest gives way and its streams stop.
- The cookie has no `Max-Age`: the browser forgets it when closed.
