# Concepts

This page explains the building blocks of wzdr: the lead, cards, roles, cross-harness review, freezes, requests, gestures, worktrees, and projects. Exact rule order and HTTP status codes live in the [workflow reference](../../workflow.md).

## The lead

The **lead** is a single interactive session on your own harness, hosted in the desktop application's terminal. Without the application, `wzdr lead start` runs the same session in a terminal of yours. It runs on the host (not in a sandbox) with the `lead` token.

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

## Reading before you validate, following a run

A card's panel shows what it changes, just above its buttons. The section **Changes** lists the commits of the branch `card/<id>` and the files, with the number of lines added and removed; a click on a file unfolds its lines. Before the merge, the branch is compared with the main branch; after it, the section keeps what the merge brought. Only commits show there: what an agent has not committed yet does not.

While an agent works, a line says what it is doing (« running the tests », « editing cart.py ») on the tile, in the panel and on **Home**. **Show log** opens the thread of a run, the same whatever its harness: what the agent says, its commands with their result folded, the files it wrote, the end. **Show the raw log** shows the harness's own lines as they are.

A run's total of tokens counts those the provider reads again from its cache, often the largest part. The cost follows when the harness gives it.

## A worktree, a card, and the merge queue

Each card gets its own worktree under `.worktrees/card-<id>` and branch `card/<id>`. Once validated into `done`, the merge queue processes one merge at a time per project:

1. Rebases `card/<id>` onto the project's main branch in a dedicated merge worktree.
2. Runs the project's verify command inside a sandbox. With no verify command, cards are merged with no verification.
3. Fast-forwards the main branch and cleans up the worktree, private object store, and branch (only if clean and fully merged).

If the branch conflicts, has uncommitted changes, or fails the verify command, the card returns to `in_progress` with the failure details. A file left behind is caught earlier: an agent cannot move its card to `review` while its worktree is not clean.

## A pull request in place of a merge

A project can propose its cards to its forge instead of merging them on your machine: in the project's header, **Merges: by a pull request** (yours to choose; `local` is the default).

What changes: a validated card is pushed to the remote `origin` and its pull request is opened with your own `gh` login. The card stays `done`, waits, and **lands when the pull request is merged on the forge** — a person's act there. Its tile and its panel link to it, and its reason says when something is in the way. Closed without a merge, it goes back to its author.

What does not change: the review by another instance, and your validation.

Before you switch a project:

- The card's title and description leave for the forge, where `#12` and `@name` have the forge's meaning: a link, a notification.
- The branches stay on the forge after a merge, unless the forge is set to delete them.
- A squash done by the forge is signed with the address the forge's account shows.
- The project's check ran when the pull request was opened, not on what the forge merges later.

The exact steps and every refusal are in [the workflow reference](../../workflow.md#a-merge-by-pull-request).

## Projects and their specification

A **project** corresponds to an app with a main repository (`wzdr init`), optionally linked to other projects (`wzdr project link`) or holding additional service repositories (`wzdr project repo add`). Each card targets one repository.

Each project has a versioned Markdown specification (`wzdr project spec`). Saving requires the current `base_version` so concurrent edits cannot overwrite each other; active runs receive the current specification as `spec.md` in their context folder.

## Read next

- [Workflow reference](../../workflow.md) — full actor matrix, dispatcher gates, and run endings.
- [Settings and operations](settings-and-operations.md) — how to configure the board and read its health.
- [Security](security.md) — sandbox boundaries and token scopes.
