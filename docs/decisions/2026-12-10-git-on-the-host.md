# How the host runs git

Choices made while building `wzdr-git`, beyond the plan of I1 (§9).

1. **No hook and no file monitor on the host** (`core.hooksPath=/dev/null`, `core.fsmonitor=false` on every
   call). Both may be configured as a path relative to the worktree, and the engine checks out and rebases code
   nobody has read yet: a `post-checkout` of the branch would run outside the sandbox. The price: the user's own
   hooks (`post-merge`, `reference-transaction`…) do not run for what the tool does.
   This does not make a `git` run in an agent's folder safe: a `clean` filter of a planted repository still
   runs there (test 14). Only the rule « no git in a worktree an agent wrote » does.
2. **The pack is checked with `index-pack --verify` and `rev-list`, not `git fsck`.** `fsck <tip>` hashes every
   object of the repository at each merge. `rev-list --verify-objects` was tried: it prints a hash mismatch and
   exits 0. The pack is built and checked in a scratch folder, where the cards' stores are set aside without
   touching the repository's alternates file, which the user's own git reads meanwhile.
3. **A rebase with no configured identity is committed by `wzdr-merge`** (`merge@wzdr.invalid`). The plan gives
   an identity to agents only; without one the merge of an unconfigured machine would fail. A configured user
   stays the committer.
4. **`cleanup` imports a branch it keeps.** Its objects are in the store that is about to go; a caller that
   forgot would leave a broken branch.
