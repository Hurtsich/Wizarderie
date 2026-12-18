# A card's reviews share one folder

Date: 2026-12-18 · Follows the I3 trials (T1 of `docs/plans/i3/acceptance.md`)

## Context

A review worked in `<home>/review/run-<run>`, thrown away at its end. The next review of the card resumes the
previous one's session, from another folder. Hermes binds a session to its folder and refuses the message:
the card could not be read over again, and three such failures in a row suspended the harness for every card.

## Decision

- **The review worktree is `<home>/review/review-<id>`** (the card's id), made anew from the branch's tip for each review and
  still thrown away at its end. A card has one run at a time, so two reviews never meet there.
- **Not `card-<id>`.** git names a worktree's admin folder after the last part of its path and adds a number
  when the name is taken: a review of card 5 would take `worktrees/card-51`, the name card 51 is bound to.
- **The merge worktree is `<home>/merge/merge-<id>`** for the same reason: it was `card-<id>`, beside the
  author's admin folder of that name, so git gave it `card-<id>1`, and card `<id>1` could not start while card
  `<id>` was merging. A `merge/card-<id>` left by an earlier version is still discarded.
- **Kept the resume.** The other way out, a review that never resumes, loses what the reviewer asked for.
- **Hermes's sentence is `Blocked`**, should a folder be gone all the same.
- A `run-<run>` folder left by an earlier version is still discarded at the next start.

## Consequences

A review session started under a `run-<run>` folder cannot be resumed: its next review ends `Blocked`, and so
do the ones after it, as they resume the same session. Such a card takes another reviewer. Only Hermes was
seen to refuse; whether Claude Code or `agy` refused under the earlier layout was not measured.

**Played on the real harnesses after the change** (`docs/plans/i3/acceptance.md`, « The second review,
played after its fix »): a card sent back by its reviewer was read over again by that reviewer, in the
session of the first review, on Hermes and on Claude Code — the folder gone between the two reviews and made
anew at the same path. A review role on `agy` is still not measured.
