---
name: git-in-a-card
description: How git works in a sandboxed card worktree, what commands are refused, and what to do instead.
read: when working with git in your worktree
duty: work
---

# Git inside a card worktree

## How the worktree is mounted

Your session starts inside your card's worktree on branch `card/<id>`. The main repository checkout is mounted read-only; only your worktree, its admin directory, `refs/heads/card`, and your card's private object store are writable.

The environment sets `GIT_OBJECT_DIRECTORY`, `GIT_ALTERNATE_OBJECT_DIRECTORIES`, `GIT_CONFIG_COUNT` (`gc.auto=0`), and your `GIT_AUTHOR_*` / `GIT_COMMITTER_*` identity. Preserve these environment variables whenever you invoke `git`.

## What works

- Inspecting history and status: `git status`, `git diff`, `git log`, `git show`
- Staging and committing on `card/<id>`: `git add <paths>`, `git commit`, `git commit --amend`
- Rewriting or integrating on `card/<id>`: `git reset`, `git rebase <main_branch>`, `git cherry-pick`

## What is refused in the sandbox

- **`git stash`** — fails because `refs/stash` lies outside the writable `refs/heads/card/` namespace.
  *Instead*: commit work in progress on `card/<id>` (and clean up with `git reset --soft` or `git commit --amend` before handing over), or keep temporary files outside git in `/tmp` (removed when the run ends) or the card's `work/` folder.
- **`git gc`, `git repack`, `git prune`** — fail because the repository's `.git/objects` is read-only. Never force `gc.auto=1`. The host merge queue handles packing and cleanup.
- **Creating, moving, or deleting other branches (including `main`)** — refused outside `refs/heads/card/`. Never check out `main` or modify another card's branch.
- **Writing `.git/config`, `.git/hooks`, or running `git push`** — refused or forbidden. Nothing leaves the machine.

## Practical rules

- Stage explicit paths (`git add <file>...`), never `git add -A` when temporary files may exist.
- Never replace or alter the worktree's `.git` link file.
- If the merge queue returns the card with `rebase_conflict`, run `git rebase <main_branch>` in your worktree, resolve conflicts, re-run checks, and leave the worktree clean before moving back to `review`.
