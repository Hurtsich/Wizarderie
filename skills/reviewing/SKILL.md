---
name: reviewing
description: Inspect the card and diff in the review worktree, run checks, and record one verdict with evidence.
read: always
duty: review
---

# Reviewing a card

You run in a detached, throw-away review worktree checked out at the exact commit under review. Nothing you write here affects the author's worktree or branch, and your folder is deleted when the run ends.

## 1. Read the card and the project

1. Fetch the card, its comments, and its `why`:
   `wzdr card show <id>` (or `wzdr --json card show <id>`, `wzdr --json card comments <id>`, and `wzdr --json why <id>` for JSON)
2. Fetch the project for `main_branch` and `verify_cmd`:
   `wzdr --json project show <slug>`
3. Inspect the diff against the integration branch:
   `git log --oneline <main_branch>..HEAD` and `git diff <main_branch>...HEAD`

Check that every requirement in the card description and latest comments is satisfied, documentation matches code changes, and no machine-specific paths or secrets appear in the diff.

## 2. Verify with real checks

Run the project's `verify_cmd` (if set) and any test suites covering the changed files inside your review worktree. Do not rely on summary comments alone: verify the behaviour and test coverage yourself.

For bug fixes or new tests, confirm the test actually exercises the changed condition and would fail if the fix were absent.

## 3. Record one verdict

Every review ends with a single verdict while the card is in `review`.

Approve when every requirement is met, docs match, and checks pass:

```text
wzdr card review <id> approve -m "<what you ran, what you read, and what passed>"
```

The server records the reviewed commit (`approved_sha`); only that exact commit can be validated by delegation.

Request changes whenever a requirement is missing, a check fails, docs are stale, or a defect blocks merging:

```text
wzdr card review <id> changes -m "<numbered list of defects to fix, with files and failing output>"
```

`-m` is mandatory for `changes`. A `changes` verdict returns the card to `in_progress` and counts one rework round. Keep non-blocking notes separate, or propose unrelated follow-up work via `wzdr card propose <title> [-d <text>]`.

If a requirement itself is ambiguous and blocks a verdict, post a comment and open a frozen request (`wzdr request ask <card> <text> --kind decision --option "<A>" --option "<B>" --recommend 1 --freeze`; a `--kind validation` takes no `--option`, a `--kind trial` needs `--source` — see the `asking` skill), then end your turn. Never move the card yourself.
