# Concepts

This page names the building blocks: the lead, the cards and their five columns. The exact rules are in the [workflow reference](../../workflow.md).

```figure
concepts-schema
```

## The lead

The **lead** is a single interactive session on your own harness, hosted in the desktop application's terminal. Without the application, `wzdr lead start` runs the same session in a terminal of yours. It runs on the host, not in a sandbox, with the `lead` token.

- It scopes work, maintains project specifications, creates cards, triages proposals, and handles notices from `wzdr wait` or from the hook of its session.
- When `delegation` is on, it validates approved cards in your place unless it authored or approved the card, or the branch moved after approval ([delegation rules](../../workflow.md#validation-by-delegation)).
- Waking the lead by itself on every harness was not yet verified in a live trial.

## A card and its five columns

A **card** is one piece of work: a title, a description (the plan), an assignee, a reviewer, a priority (`low`, `medium`, `high`, `urgent`), comments, and possibly sub-cards. It belongs to one project and moves across five columns:

```figure
concepts-graph
```

| Column | What it means |
|---|---|
| `backlog` | planned work; the dispatcher launches nothing here |
| `todo` | ready: the dispatcher claims it for its assignee |
| `in_progress` | being worked on in `.worktrees/card-<id>`, branch `card/<id>` |
| `review` | waiting for a verdict (`approve` or `changes`) |
| `done` | validated; the merge queue takes it |

A `changes` verdict sends the card back to `in_progress` and counts one round; after two rounds the third launches nothing and a person looks. Reopening a `done` card clears its validation, verdict and merge record.

## Proposals and sub-cards

An agent cannot create a card: it **proposes** one (`wzdr card propose`). It lands in `backlog` until you or the lead accept or dismiss it (`wzdr card triage <id> accept`). A card with a sub-card that is neither `done` nor archived cannot be validated.

```figure
proposal-graph
```

## Read next

- [Roles and review](roles-and-review.md) — who takes a card.
- [Runs](runs.md) — what happens once it is taken.
