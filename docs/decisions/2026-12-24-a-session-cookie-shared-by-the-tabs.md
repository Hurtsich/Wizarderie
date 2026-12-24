# A page is signed in by a session its browser's tabs share, in two halves

**Date:** 2026-12-24
**Context.** The first pass as a user (24/12): opening a card in a new tab led to the sign-in screen. The
token was kept in `sessionStorage`, which is per tab. The decision of 22/12
([`2026-12-22-signing-a-page-in-without-a-token-in-its-address.md`](2026-12-22-signing-a-page-in-without-a-token-in-its-address.md))
had refused a cookie to keep the `Origin` guard the only thing in front of the board; the page still had
to hold the token, and a script could read it.

A cookie alone was built first, and measured: **a browser sends the cookie of `127.0.0.1` to every port of
`127.0.0.1`.** `HttpOnly` hides it from scripts, `SameSite=Strict` from other sites, nothing hides it from
another server of the same host. A small server on another port, reached by a link in a card's description
or by its address, received the cookie, sent it back without an `Origin` header, and read the board, made a
card, opened the stream and signed the user out. An agent whose sandbox has the network can put up such a
server and link it from its card.

## Choice

`POST /api/session` no longer answers a token: it opens a session in the server's memory, made of two
secrets of 32 random bytes, both kept hashed, neither of them the token.

| Half | Where the browser keeps it | Who can get it |
|---|---|---|
| the **cookie** `wzdr_session_<port>`, `HttpOnly`, `SameSite=Strict`, host-only, no `Max-Age` | the cookies of the host | any server of the host, on any port; no script |
| the **proof**, in the answer's body | `localStorage`, which belongs to one origin, port included | a script of the page; no other server |

The page sends the proof in the header `Wzdr-Proof` of every request, the stream included; the browser adds
the cookie. **One without the other is `401`, on every route**, signing out included.

- **No route is an exception.** The page loads everything through `fetch`, which sends the header: there is
  no image, download or deliverable it opens by a bare address. `GET /api/health` and `POST /api/session`
  ask for no credential, as before. `no_route_opens_to_one_half_of_a_session`
  (`crates/wzdr-server/tests/auth.rs`) reads the table of the routes, so one added later is held to it. A
  file to be opened by a link one day is fetched by the page, or gets a ticket good once — never the cookie.
- `DELETE /api/session` closes the session; its streams stop and the proof is removed from `localStorage`,
  which the browser tells the other tabs: they are signed out with the one that clicked « Sign out ».
- **A browser has one session.** Signing in again (`wzdr open` run twice) sends the half it replaces, and
  the server closes that session. Without it, signing out closed the last session alone and a tab opened
  before stayed live (measured). A tab that is signed in goes on under the new session, and keeps what is
  being typed.
- **The page has one address**, `127.0.0.1`: `localhost` is redirected to it. Chromium tries `localhost` on
  `[::1]` first, where another program can listen on the same port while the board runs (measured): it
  would be the page's origin there, and get both halves.
- **No page shows the board in a frame** (`frame-ancestors 'none'`, `X-Frame-Options: DENY`). A page of
  another port could frame the board, signed in, under whatever it wants the user to click (measured): the
  storage of a tab had been in the way of that, one shared by the origin is not.
- The port is in the cookie's name because a cookie is shared by every port of a host: two boards of
  `127.0.0.1` keep separate sessions. Every cookie of that name is tried, since another port can set one too.
- The desktop shell is unchanged: its token travels over Tauri IPC and its routes still take
  `Authorization: Bearer`. A token of `#token=…` (the test rigs) still travels in that header.

## Why not the alternatives

- *The cookie alone*: above. No attribute of a cookie names a port.
- *One secret in `localStorage`, no cookie*: shorter, and closed to another port as well. A script that ran
  in the page could then carry the whole session away; with two halves it holds one that opens nothing
  elsewhere.
- *The token in `localStorage`*: the same, and a token outlives a restart of the server.
- *A key of the browser that signs each request* (WebCrypto, not extractable): no script could carry it
  away, at the price of a signature on every request and of a clock or a counter to refuse replays. The
  two halves already leave a thief with one.
- *A cookie set at `wzdr open` only*: the sign-in screen (a typed code or token) would have no way in.

## What remains, said plainly

- A script that ran **in the page** would act as the user while the page is open, whatever the credential.
  The page draws nothing as HTML that somebody wrote ([`security.md`](../security.md#what-an-agent-can-show-you-and-what-it-cannot-read)).
- A program that takes the board's own port **while the server is stopped** is the page's origin for the
  browser, and gets both halves — of a session the stopped server has forgotten. The next server knows none.
- Sessions live in memory: a restart signs every browser out (`wzdr open` or the typed token brings it
  back). At most 64 are open at once; past that the oldest gives way, those of the same token first, so that
  an agent that signs in in a loop closes its own.
- The cookie has no `Max-Age`: the browser forgets it when closed. The proof left behind opens nothing.
- A server of another port can set a cookie of the same name over the board's: it opens nothing and the page
  asks to sign in again (measured). Here too, no attribute of a cookie names a port.
