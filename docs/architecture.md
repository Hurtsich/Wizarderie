# Architecture

Filled by the card that builds it.

## Git

`wzdr-git` is the only crate that runs `git`, always through `src/run.rs`: no shell, `LC_ALL=C`, no inherited
`GIT_*` variable, hooks and the file monitor off. It knows nothing of the board: a card is a number, with

| What | Where |
|---|---|
| its branch | `card/<id>`, made from the main branch at the first work run |
| its worktree | `<repo>/.worktrees/card-<id>` (excluded through `.git/info/exclude`) |
| its private object store | `<objects root>/card-<id>`, listed in `.git/objects/info/alternates` while the card lives |

**What an agent can write** (`Repo::work_mounts`): the store, the worktree's admin folder, and the two folders
of card branches and their reflogs — beside the worktree itself, which the caller mounts. The environment points
git at the store and gives the commit its role's identity. A review run (`Repo::review_mounts`) reads the store
and writes only the admin folder of its own throw-away worktree.

**The host runs no git in a worktree an agent wrote**: its `.git` link or `commondir` can name a repository whose
configuration runs a program. Facts about a card are read from the root, by commit id; a clean check
(`Repo::status_args`) runs in a sandbox; the merge works in a `Detached` worktree of its own. A worktree is
removed by deleting its folders, then `git worktree prune`. `Repo::prepare` rewrites the link files without
following what is there.

**A merge**: `detach` at the validated commit → `rebase` → `import` → `fast_forward` → `cleanup`.

- `import` builds the pack in a scratch folder of `.git`, hashes every object again (`index-pack --verify`) and
  reads the tip with the cards' stores set aside. Only then does the pack move into the repository's store: a
  `Corrupt` import leaves it as it was.
- `fast_forward` moves the main branch only from the commit it was checked against. When the main checkout is on
  that branch it uses `merge --ff-only`, and stops (`MainDirty`) if a file the card touches is modified,
  untracked or ignored there.
- `cleanup` with a kept branch imports it first and drops its reflog, whose older entries name commits that only
  the store held. It writes the commit-graph again when the repository has one: a `git gc` run during the card
  may have put the store's commits in it.

`orphan_stores` lists every card that still has a store or an alternates line, live ones included: git cannot
tell which are finished, the caller does.
