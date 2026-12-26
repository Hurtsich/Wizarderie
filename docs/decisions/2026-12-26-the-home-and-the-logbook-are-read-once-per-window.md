# The home and the logbook are read once per window of events, and at once after a gesture

Date: 2026-12-26.

## Context

The plan of I2 (§10.4) has the events of the stream read the home and the logbook at most once per 10 s. The
page read both at every event: six card moves 150 ms apart made six reads of each.

## Decision

- The cap is in the page, on the events alone: a read at once, then at most one per 10 s, and one at the end of
  a burst. The home and the logbook have a window each.
- A query held back is marked stale at once, so a page opened during a window reads it.
- A gesture of this page is told apart by its mutation, not by the author of the event: every mutation that ends,
  done or refused, reads both at once. The command line writes under the user's name too, and a script of moves
  there would have escaped a cap that trusted the author.

## Consequences

What someone else does — an agent, the command line, another tab — can take up to 10 s to show on the home and in
the logbook once a first read has opened a window. The board, the cards and the runs are not capped. A mutation
added later needs nothing: it is covered by being a mutation.
