# Comments that trail each event of the SSE stream

**Date:** 2026-12-11
**Context:** In the desktop shell on Linux (WebKitGTK 2.52.6, libsoup 3.4.4) a created card often came
on the board 15 s late: the page received the first 124 bytes of the event at once and the rest with
the next keep-alive. Chromium received the whole event at once.

## The cause

Two behaviours of the client add up; the server sent each event in one write, within milliseconds.

1. **libsoup hands an HTTP chunk over in two reads.** Its chunked reader reads the chunk-size line
   into a 128-byte buffer (`soup_body_input_stream_read_chunked`, `metabuf[128]`) and first returns
   what else that buffer holds: 124 bytes of an event of 125 to 255 bytes. The rest is a second read,
   0.1 ms later.
2. **WebKit 2.52 holds the second read.** The body of a `fetch` is a byte stream there
   (`FetchBodySource`, setting `ReadableByteStreamFetchSource`, on by default). A piece that reaches the
   page between two `pull` of its reader is appended to a pending buffer
   (`FetchResponse::Loader::didReceiveData`), and the next `pull` does not drain that buffer: it leaves
   only with the next piece from the network. Upstream fixed it on 2026-08-27 — WebKit commit
   `718031552ba1`, « REGRESSION: streaming fetch() body is withheld until the next network chunk when
   the reader is busy », <https://bugs.webkit.org/show_bug.cgi?id=322545> — and 2.52.6 does not carry
   the fix.

Measured in a bare WebKitGTK 2.52.6 view with no screen, against a server sending one chunk an event:

| What the server sends | When the page has the whole event |
|---|---|
| an event of 100, 120 or 124 bytes | 0 to 1 ms (4 of 4 each) |
| an event of 125 or 183 bytes | with the next bytes of the stream, whenever they come (4 of 4 each) |
| 183 bytes, same view with `ReadableByteStreamFetchSource` off | 0 to 2 ms (3 of 3) |
| 183 bytes, then a comment in the same write | with the next bytes (4 of 4) |
| 183 bytes, then a comment 1, 5, 20 or 50 ms later | with that comment (6 of 6 each) |
| a burst of 10 events on a page busy 300 ms an event, one comment 5 or 20 ms after the last | the last three with the next bytes |
| the same burst, comments 20, 250 and 1000 ms after the last | the last three after 250 to 350 ms |
| no chunked encoding (HTTP/1.0 response), an event of 9000 bytes | with the next bytes (6 of 6) |

`strace` of WebKit's network process shows `recvfrom` of 128 then 59 bytes 0.1 ms apart: nothing stays
in the socket, and libsoup alone (no WebKit) delivers both reads within a millisecond.

Ruled out by these measures: a late write of the server, compression (there is none), a buffer of
libsoup or of the kernel, the way hyper cuts its writes, the `text/event-stream` type.

## Decision

`GET /api/stream` sends its own comments (`crates/wzdr-server/src/stream.rs`, `Commented`) instead of
axum's fixed keep-alive: after the last event of a burst — the replay at connection as well as a live
event — one comment 20 ms, 100 ms, 500 ms and 2.5 s after that event, each in a write of its own, then
one every 15 s as before. A new event starts the series again.

- The server cannot prevent the two reads: the replay at connection is always several, and so is any
  event larger than what one read returns (8192 bytes without chunks). It can only send something
  *afterwards*; a comment is the piece from the network that makes WebKit hand the held bytes over.
- One comment is not enough: a comment that lands while the page is busy is held with the event. The
  delays grow fivefold so that a page busy for a time *t* has its event about 5 × *t* later at worst.
- Nothing depends on the size of the event: the rule is « two reads that land together », and 124 bytes
  is only what makes it systematic.

## Consequences

- On the board in WebKitGTK 2.52.6, a card created alone was on the page 15.0 s after
  `wzdr card create` started (15 011, 15 018 and 15 017 ms, 3 of 3). With the comments it is there
  after 24 to 35 ms, and after about 105 ms — the second comment — when the page is still drawing the
  previous card: ten runs of ten cards at a load of 5 on 8 cores, 100 of 100 under 110 ms, and 117 ms
  at most in the runs of the gate at a load of 13.
- Before, a card often seemed on time: any event makes the page read the cards again, so a card
  created while the previous event was still held came on the page with that one. Only the last
  event of a series waited for the keep-alive.
- A client receives four more lines of three bytes after each burst. Chromium is unchanged otherwise:
  it ignores a comment line, as the page's own reader does (`app/src/api/stream.ts`).
- **The fix is time-based, by nature.** A page busy for more than 2.5 s when an event arrives still
  receives it with the next event or the keep-alive (15 s at most), as before.
- The exact fix belongs to the client: a WebKit that carries the upstream commit. Turning
  `ReadableByteStreamFetchSource` off in the shell's view would also remove the hold on Linux, but a
  WebKit page opened in a plain browser, and the macOS view, would keep it; the server's comments
  cover them all. When the shells ship a fixed WebKit, the series can shrink back to the keep-alive.
- Test 9 pins the wire: a first comment within a second of the last event, four within four, then the
  keep-alive (`crates/wzdr-server/tests/stream.rs`); `t09c` pins the schedule itself; `t09d` opens the
  board in a real WebKitGTK view where there is one, waits for each card alone, and fails when one is
  not on the page after 10 s (`crates/wzdr/tests/e2e_webkit.rs`).
