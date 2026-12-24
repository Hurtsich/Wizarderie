# A page is signed in by a one-time code, never by a token in its address

**Context.** The first try of the tool as a user (22/12) ended `wzdr setup` on
`http://127.0.0.1:<port>/#token=<token>`, and the README printed the same: a secret on screen, in the
browser's history and in scrollbacks. It looked unsafe, and it was the first thing a new user saw.

**Choice.** `wzdr open` asks the server for a code (`POST /api/session/codes`, the user alone); the browser
is handed `#code=…`, and the page trades it for the token (`POST /api/session`). The code is 50 random bits,
good once and for two minutes, held in the server's memory only, at most eight at once. It stands for the
very token that asked for it: no new right and no new row in the database. When no browser shows the page,
the user types the code (or pastes a token) on the sign-in screen.

**Why not the alternatives.**
- *A cookie set by the server* would make every route answer a credential the browser sends by itself, and
  the `Origin` guard would become the only thing between another page and the board.
- *A session token of its own* for each page needs a life, a revocation and rows that accumulate.
- *A limit of wrong tries* would let anybody on the machine spend the user's codes; 50 bits over two minutes
  need none.

**What remains.** The page still reads `#token=…`, for the test rigs that hold the token; nothing the tool
prints, opens or documents writes such an address. The one-time code does pass in the command line of the
browser's opener, where another user of the machine could read it before the page spends it
([`security.md`](../security.md#tokens-and-origins)).

**Revisited.** [`2026-12-24-a-session-cookie-shared-by-the-tabs.md`](2026-12-24-a-session-cookie-shared-by-the-tabs.md)
keeps the one-time code and the rule that no token is in an address, and replaces the last leg: a code is
spent for a session, never for the token in the page. What this page feared of a cookie was right: the
browser sends it to every port of the host. It is half of a session, and opens nothing alone.
