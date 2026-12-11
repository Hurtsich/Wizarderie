# `wzdr stop` with the desktop window open

**Date:** 2026-12-11
**Context:** `server_info` starts `wzdr serve --detach` whenever no server answers, and the page calls it on
every request (`api()`) and every SSE reconnection (`stream.ts`). With the window open, `wzdr stop` killed the
server, the window started it again at once, and `stop` waited for a lock that was taken again: « timed out »
for a stop that had been undone (seen in two reviews).

## Choice

The shell does not restart a server that was stopped on purpose.

- `wzdr stop` writes `<home>/stopped` **before** it signals the server (and removes it if the signal fails).
- Every explicit start lifts it: `wzdr serve` (so `serve --detach`, which runs it in the child) and the launch of
  the desktop shell itself.
- `server_info` checks health first, as before; when nothing answers and the marker stands, it returns the error
  `server_stopped: …` instead of spawning.

The other way — `stop` saying « the window restarted the server » — was refused: it leaves the user's command
defeated by a window he did not touch, and every script that stops the server inherits the race.

## What the page does

`api()` throws that error, as it throws any failed `server_info`; a fresh page load shows no token and falls back
to the token form. `follow()` (SSE) keeps its 500 ms loop: each turn is one local IPC and one file check, no
process is spawned, and the stream comes back by itself when `wzdr serve` is run again (the marker is lifted,
health answers). No reconnection back-off was added: the loop costs nothing while stopped.

## Consequences

A window left open across a `wzdr stop` stays empty until `wzdr serve` or a new launch of the shell: that is the
intent. A server killed any other way (no `stop`) is still restarted by the window.
