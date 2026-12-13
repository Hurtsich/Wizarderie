# A request or a gesture asked with a freeze joins the card's freeze

Date: 2026-12-13. Plan: `docs/plans/I2.md` §18 (S14), found by the closing card.

## What changed

A freeze asked **with a request or a gesture** (`ask` / `ask_gesture`, `freeze: true`) no longer replaces the
freeze the card already has: its trigger is added. `until_cards` is the union, `until_request` is the new one
or else the one held. A freeze **by hand** (`card freeze`) still replaces.

## Why

An agent that asks a decision and a gesture in the same run waits for both. With replacement, the user's
first act thawed the card on the other fact, and the answer then started nothing or started the agent with
the gesture not done.

## Choices made

- **A freeze that waits for a hand is replaced, not joined**: it has no trigger, so joining would turn it
  into a freeze that thaws by itself — the opposite of what its author wrote.
- **The reason shown is both reasons joined with `; `**, cut at 300 characters. The « why » sentence already
  lists both triggers (`until 5 and request 2`); the reason says what each one is. The freeze keeps its
  first `since`, and the event says `joined: true` beside the `replaced` it still carries.
- **One request only**: a freeze holds one `until_request`; a second request asked with a freeze takes its
  place. Holding several would change the table, and no scenario asks two in one run.
- **The thaw is unchanged**: all triggers met; a new entry when the request was answered. A gesture alone still
  gives none (a later card).
