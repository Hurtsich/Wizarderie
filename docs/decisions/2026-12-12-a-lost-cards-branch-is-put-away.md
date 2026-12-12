# A lost card's branch is put away, not adopted and not refused (I2, C27)

Date: 2026-12-12. Plan: `docs/plans/I2.md` §14 (« restore-reuses-a-number »). Code: `Repo::set_aside` in
`crates/wzdr-git/src/lib.rs`.

## The situation

After a restore of a backup (`docs/upgrading.md`), the repository still holds the branches `card/<id>` and the
worktrees of the cards made since the backup, and the board no longer knows them. The next card created gets the
number of one of them. Three things could happen at that card's first run.

## What was chosen

The old branch is **put away**: its worktree and store are removed, and its commits are kept on the branch
`lost/card-<id>-<first 8 of the tip>`. The new card starts from the main branch, clean. The server's log says so.

## Why not the two others

- **Adopt it** (the new card takes the old branch and worktree over). The new card would start with commits and
  files it never asked for, written for another card's description; its author, its reviewer and the merge would
  judge work that belongs to nobody. A wrong merge of that work would be silent: the card looks like its own.
- **Refuse the creation** (no card while a branch of that number exists). Creating a card is the user's gesture
  and has no reason to fail on git state: the user would have to find a branch by number and remove it before
  they can write a card, on a repository they may not remember restoring. And the number is the database's own, and
  the database does not know the branch: refusing would need a second source of numbers.

## What it costs

The commits are kept; **uncommitted files are not**: they go with the worktree. The upgrade page says so and says
what to copy out first. A lost card whose number no new card has taken is left as it was, and the page says how to
remove it.
