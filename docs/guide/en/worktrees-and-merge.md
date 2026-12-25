# Worktrees and merge

Each card works in its own copy of your repository, and only the merge queue changes your main branch.

```figure
merge-schema
```

## A worktree for each card

A **worktree** is a second folder of the same repository on another branch: `.worktrees/card-<id>` on `card/<id>`. An agent cannot move its card to `review` while that folder holds uncommitted files: the refusal lists them.

## Reading before you validate

The card's panel has a section **Changes**, above its buttons: the commits of `card/<id>` and the files with their lines added and removed; a click unfolds a file. Before the merge the branch is compared with the main branch; after it, the section keeps what the merge brought.

## The merge queue

Once a card is `done`, the queue takes one merge at a time per project:

```figure
merge-graph
```

A conflict, uncommitted changes or a failing check send the card back to `in_progress` with the details; your main branch does not move. With no check command, cards are merged unverified. A file written in the worktree during the check keeps the worktree and the branch, with a comment that says so.

```sh
wzdr project set demo --verify "make test"
```

## A pull request instead

A project can propose its cards to its forge: **Merges: by a pull request** in the project's header, or `wzdr project set <slug> --merge pull_request` (yours to choose). A validated card is pushed to `origin` and its pull request is opened with your `gh` login (2.45.0 or later). It lands when the pull request is merged on the forge; closed without merge, it goes back to its author.

```figure
pr-graph
```

Before switching: the title and description leave for the forge, where `#12` and `@name` link and notify; the branches stay there unless the forge deletes them; a squash is signed by the forge's account; the check ran when the pull request was opened, not on what the forge merges later. Every step is in [the workflow reference](../../workflow.md#a-merge-by-pull-request).

## Read next

- [Projects](projects.md) — the check command and the branch.
- [Security](security.md) — what the check can see.
