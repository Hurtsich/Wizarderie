# Concepts

This page explains the building blocks of wzdr: the lead, cards, roles, cross-harness review, freezes, requests, gestures, worktrees, and projects. Exact rule order and HTTP status codes live in the [workflow reference](../../workflow.md).

## The lead

The **lead** is a single interactive session on your own harness, hosted in the desktop application's terminal. It runs on the host (not in a sandbox) with the `lead` token.

- It scopes work, maintains project specifications, creates cards, triages agent proposals, and handles notices from `wzdr wait` or its stop/turn hook.
- When `delegation` is on, it validates approved cards in your place unless it authored or approved the card, or the branch moved after approval ([delegation rules](../../workflow.md#validation-by-delegation)).
- Note: waking the lead automatically through its watch on every harness was not yet verified in a live trial for all three harnesses.

## A card and its five columns

Every card belongs to one project and moves across five columns:

```text
backlog --> todo --> in_progress --> review --> done --> (merged)
                         ^              |
                         +-- changes ---+
```

- **Backlog** — planned work; the dispatcher never launches runs here. Agents can propose cards (`wzdr card propose`), which land here as proposals until you or the lead accept or dismiss them.
- **Todo** — ready for the dispatcher to claim for its assignee.
- **In progress** — actively worked on in `.worktrees/card-<id>` on branch `card/<id>`.
- **Review** — waiting for a verdict (`approve` or `changes`). A `changes` verdict sends the card back to `in_progress` and counts one rework round (after two rounds, the third stops launching automatically).
- **Done** — validated by you or by the lead; the merge queue picks it up. Reopening a `done` card clears its validation, verdict, and merge record.

## Roles and instances

A **role** has a duty (`work` or `review`), a harness, optional model and effort, a prompt, a list of skills, a `max_instances` cap, a network mode (`host` or `none`), and a sandbox setting (`enforced` or `off`). Built-in roles are `worker`, `researcher`, and `qc`.

Each launched run takes the lowest free instance number of its role (such as `worker-1`). A card can also be assigned to `user` or `lead` directly, in which case the dispatcher waits for that actor.

## The review by another harness

The setting `review.cross_harness` controls whether the reviewer may run on the same harness as the card's last work run:

| Value | Effect |
|---|---|
| `off` | Any available review role may review. |
| `prefer` | The dispatcher picks a review role on another harness when one is available, falling back otherwise. |
| `require` | A review from the author's harness is refused (`403`). |

The user and the lead are independent of any harness.

## The freeze

Freezing a card (`wzdr card freeze`) keeps it in its column with a reason and stops the dispatcher from launching runs on it. A running session is told on its input or inbox to commit what is sound and end its turn (`stopped` / `frozen`, not counted as a failure).

A freeze can lift automatically when listed cards are `done` and merged (or `done` for a gesture) and/or when a linked request is answered or withdrawn, or manually via `wzdr card unfreeze`.

## Requests and gestures

When an agent needs human input, it does not guess:

- **Request** (`wzdr request ask`) — a structured form (`decision` with 2 to 5 options and one recommended, `trial` with steps, or `validation`) shown on **Home**. Only `user` can answer it. With `--freeze`, the card waits until answered; afterwards an actor marks it `wzdr request applied`.
- **Gesture** (`wzdr gesture`) — a card assigned to `user` in `todo` for something only a human can do (installing a package, logging in, plugging hardware). Moving it to `done` completes it without a merge and thaws any card frozen on it.

## A worktree, a card, and the merge queue

Each card gets its own worktree under `.worktrees/card-<id>` and branch `card/<id>`. Once validated into `done`, the merge queue processes one merge at a time per project:

1. Rebases `card/<id>` onto the project's main branch in a dedicated merge worktree.
2. Runs the project's verify command inside a sandbox.
3. Fast-forwards the main branch and cleans up the worktree, private object store, and branch (only if clean and fully merged).

If the branch conflicts, has uncommitted changes, or fails the verify command, the card returns to `in_progress` with the failure details.

## Projects and their specification

A **project** corresponds to an app with a main repository (`wzdr init`), optionally linked to other projects (`wzdr project link`) or holding additional service repositories (`wzdr project repo add`). Each card targets one repository.

Each project has a versioned Markdown specification (`wzdr project spec`). Saving requires the current `base_version` so concurrent edits cannot overwrite each other; active runs receive the current specification as `spec.md` in their context folder.

## Read next

- [Workflow reference](../../workflow.md) — full actor matrix, dispatcher gates, and run endings.
- [Settings and operations](settings-and-operations.md) — how to configure the board and read its health.
- [Security](security.md) — sandbox boundaries and token scopes.
