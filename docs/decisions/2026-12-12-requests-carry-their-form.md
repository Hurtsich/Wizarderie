# Requests carry their form; a gesture is a card (I2, C18)

Date: 2026-12-12. Plan: `docs/plans/I2.md` §6.1, §7, §8, K1, K3.

## What changed

A request keeps its question (`text`) and gains a **form** stored as one JSON column — context, options with an
id each, why, steps, criteria, fields, links — and an **answer by names**: `{choice, values, text}` instead of the
positions of I1. Somebody then marks the answer **applied** (`request.applied`), a trace and a reminder that
moves nothing. A **gesture** is a card assigned to the user with `gesture_for`; it is not a kind of request.
Migration 3 is the only breaking change of I2: labels become `o1`, `o2`…, an answered request is « applied by
`system` », nothing is rebuilt.

## Choices made while building

- **A decision's verdict list is empty.** `rules::verdicts(Decision)` returns no word: its choices are its
  options and `none`, so a page or a command asks the form, not a table.
- **A decision of I1 that kept no option takes any choice**, `null` included (plan §7.4). An open trial or
  validation of I1 does not: its answer needs a verdict, and the page offers it.
- **The list of a form's problems stays English** (GC20): its reader is the agent that wrote the form. The
  sentences of `check_answer`, `check_applied` and `check_gesture` have their French patterns.
- **A value `--set` reads by its field's type**, so the command asks the request before it answers; a tick is
  `true` or `false`, a number is a number, anything else a text.
- **The panel's own « Ask request » stays one line**: the first option is the recommended one and the question
  is the reason; a trial has the question for its one step. A richer form comes with `--source`.
- **A number is written without its zero** in the sentence a relaunched agent reads (`12`, not `12.0`), a tick
  as `yes` / `no`.
- **The gesture's thaw is the move that validates it** (`Store::move_card` calls `thaw_met`), and `triggers_met`
  counts a gesture as met once it is `done`, merged or not. The lead cannot close a gesture: the rule of I1,
  « approved in review », is unchanged.

## Not changed

K3 holds: the card frozen on a request thaws at the answer, with a new entry; the user confirmed it on
12/12/2026 (open point P1).
