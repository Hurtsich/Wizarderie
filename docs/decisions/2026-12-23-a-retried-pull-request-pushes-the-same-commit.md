# A retried pull request pushes the same commit

**Context.** A merge run that opens a pull request can fail after its push: the forge's program gets no
answer, the server stops, the address is not recorded. It is tried again. A rebase stamps the commit with the
current time, so each try on a main branch that had moved since the card's branch left it gave a new commit,
a new branch `card/<id>-…` on the forge, and possibly a second pull request.

**Choice.** The rebase of this path takes its committer date from the validated commit. Two tries on the same
main branch give the same commit, the same branch name, and the forge's « already exists » hands back the
pull request already opened. The local merge is not changed.

**Why not the alternatives.**
- *A stable branch name* (`card/<id>`) would need a forced push, which this path never does.
- *Keeping the pushed commit in the database* needs a column and a second state to reconcile with the forge,
  for what the commit itself can carry.
- *Turning commit signing off* for this rebase would override a choice of the user's, and a protected branch
  may require signatures.

**What remains.** When the main branch moves between two tries the earlier branch stays on the forge, and so
it does for a user whose signatures carry the time; [`workflow.md`](../workflow.md#a-merge-by-pull-request)
says so.
