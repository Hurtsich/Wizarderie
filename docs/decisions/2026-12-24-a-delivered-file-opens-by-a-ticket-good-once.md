# A delivered file opens in its own tab, by a ticket good once, as a sandboxed document

**Date:** 2026-12-24
**Context.** The « Deliverables » page named the files and opened none: what an agent made could not be seen.
The files are untrusted and the board serves them from the origin of its page and its API. A new tab is a
navigation: it sends the session's cookie, which alone opens nothing, and no header.

## Choice

`POST /api/deliverables/{id}/ticket`, asked with the credential of any request, answers an address holding a
ticket: random, for one file, good once, for 60 seconds, in memory. `GET /api/deliverables/{id}/file` takes it
in place of a credential and serves the file under `Content-Security-Policy: sandbox; default-src 'none'; …`
([security](../security.md#a-delivered-file)). A ticket is not a token: it opens one file, once.

## Why not the alternatives

- *The page fetches the file and opens a `blob:` address*: the response's policy is lost and the document is
  of the board's origin. An agent's script would read the session's proof.
- *The session's cookie alone on this one route*: any server of the host receives that cookie
  ([the decision of the session](2026-12-24-a-session-cookie-shared-by-the-tabs.md)).
- *A service worker that adds the header*: more machinery in the page, and nothing for the desktop application,
  which hands the address to the system's browser.

## What remains

Reloading the tab asks again with a spent ticket and is refused: the file is reopened from the page. A page
that links pictures or styles beside it shows without them.
