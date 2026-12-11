# Readings of the merge queue

**Context.** Building §9.4 and §9.5 showed one gap in the plan and left a few cases open.

**Decisions.**

- **A validated card with nothing ahead has its merge run** (`dispatch::plan`, and the plan's §9.4 and test 15
  of C7 with it). It differs from the plan as first written, where such a card asked for none: only a run
  records `merged_sha`, so what was frozen until that card's merge never thawed and its worktree stayed. Step 1
  records `merged_sha = ''`. Recording the main branch's tip without a run was the other way: it would have
  shown « merged » for a card that merged nothing and needed a second writer of `merged_sha`. A price: on a
  machine with no sandbox such a card waits for one like any merge.
- **Uncommitted work is never removed** (the lead's rule). Step 1 as first written cleaned a card with nothing
  ahead, files and all, which the run launched for such a card made certain. A worktree that is there is asked
  about first, in the sandbox: dirty, the card is returned as `dirty_worktree` and nothing is removed. So step 1
  needs the sandbox too, unless there is no worktree. Git's ignored files are not counted, as after any merge.
- **The worktree is looked at again before it is removed** (the lead's rule: the tool never removes a file it
  has not seen committed). Step 2 alone left the whole of the project's check for somebody to write there and
  lose it at step 8, and the clean-up a start finishes looked at nothing. One function, `remove_merged`, now
  serves step 8 and `finish_interrupted`: the branch holds no commit but the validated one and the sandboxed
  `git status` is empty, else everything of the card stays. A commit counts as much as a file: the branch is
  deleted with it. A status that cannot be asked keeps too. The merge stands; since a comment notifies nobody,
  the lead is told by an event of its own, `card.worktree_kept`, once for a merge. Two prices: a clean-up
  interrupted half-way through the worktree is now kept and told rather than finished; and what is written
  between the look and the removal is still lost.
- **Step 2 starts by repairing the author's worktree** (`Repo::prepare`), made again if it is gone. The links
  an agent can rewrite are put back, so the sandboxed `git status` reads the card's work and not a repository
  planted there. A status that fails is `workspace`, never « clean ».
- **A card reopened, or validated again at another commit, while it is checked is not merged**: the run ends
  `stopped` / `recalled` just before the fast-forward. The plan only says what `mark_merged` does when the
  reopening comes after it.
- **A run stopped between the fast-forward and `card.merged` is replayed, not closed `succeeded`**: recovery
  closes every open run `stopped`. The next merge finds the commits on the main branch and records the card;
  `card.merged` then lists no file, and a branch that was not rebased ends `nothing_to_merge`, `merged_sha`
  empty.
- **An archived card whose worktree is not clean keeps everything**, and no comment says so: the board
  refuses a comment on an archived card (§9.5 asks for one).
