# An agent hands over a clean worktree

**Date:** 2026-12-24
**Context:** the merge returns a card whose worktree holds anything uncommitted. A test run that leaves a
`__pycache__/` in a repository with no `.gitignore` was enough: the card was reviewed, validated, returned,
worked and reviewed again, with no code changed.

## Decision

- The route `POST /api/cards/{id}/move` asks the engine what the worktree holds when a work run moves its own
  card from `in_progress` to `review`, and refuses (409) with the files. The merge keeps its own check.
- The question is asked by the same function as the merge's, `git status --porcelain` in a sandbox: the
  host's git never enters a folder an agent writes. The engine writes nothing in the worktree for it, and
  gives it a `/tmp` of its own beside the running session's.
- The worktree's links are the agent's to rewrite, and the merge puts them back before it looks. The
  handover does not write while a run is at work: `git` is given a folder of its own, in the run's, with
  copies of the card's `HEAD` and index and the board's `commondir`. Naming the repository by
  `GIT_COMMON_DIR` was tried: git 2.43 reads the refs through the `commondir` file all the same.
- When it cannot be told, the move passes. Refusing would leave every card of a machine whose sandbox does
  not run stuck in `in_progress`; the merge stops there with the right cause.

## Not chosen

- Cleaning the worktree for the agent: a file that is not committed may be work, and nothing is removed
  that nobody looked at.
- Ignoring known build folders: what is noise is the project's to say, in its `.gitignore`.
- Asking when the run ends: the session is gone, and only a new one could deal with the file.
