# The homes of the earlier versions

Each folder here is the home one version of `wzdr` left behind, kept as text: what an upgrade must not
break. `scripts/upgrade-fixture.sh <commit> <version>` wrote it — it builds that commit, plays one fixed
script on a new home with the fake harness, stops the server and writes the home down. The suite
`crates/wzdr/tests/e2e_upgrade.rs` makes each home again (`Rig::from_home`) and starts today's binary on
it; scenarios S9, S18 and S28 start from them too.

**A home is never edited**: it is what that binary wrote, and a diff of a committed home is a mistake
whatever made it. A new version adds a folder, written by that version's binary; a migration adds
nothing here.

| Folder | Version | Commit |
|---|---|---|
| `v0.1.0` | the first increment, the kernel | `35f447d` |
| `v0.2.0` | the second, the human in the loop | `9c4331c` |
| `v0.3.0` | the third, the organisation and the harnesses | `1d184cd` |

## The files of a home

| File | Holds |
|---|---|
| `db.sql` | the database's dump. Each repository's path is a placeholder — `{{REPO}}` the first project's, `{{REPO2}}` the second's, `{{REPO3}}` the repository more —, and the table `tokens` is empty: the first start issues new ones |
| `repo.txt`, `repo2.txt`, `repo3.txt` | `git fast-export --all` of each repository: the commits keep their ids, so the database names commits that exist |
| `config.toml` | the file as that binary wrote it |
| `skills/` | the folder as that binary left it: its manifest, each skill it installed, and `board/SKILL.md` with the line the script added |

What a home does not hold is what a start makes again: the token files, the worktrees, the folders of
the runs. The file of the deliverable is not kept either: its row is.

## The board the script plays

The same in every version, with what each version added. The numbers are the cards'.

| Card | Project | Title | Where it is when the server is stopped |
|---|---|---|---|
| 1 | `repo` | merged before the upgrade | done: worked, approved by `qc-1`, validated by the user, merged — a fast-forward |
| 2 | `repo` | in review with its verdict | in review, approved by `qc-1`; the lead's comment names the user |
| 3 | `repo` | kept in backlog | in backlog; holds request 1, a decision of two labels the lead asked and the user answered with the second and a line of text |
| 4 | `repo` | waits for a trial | in progress, frozen on request 2: a trial its own agent asked, still open; its run ended `asked` |
| 5 | `second` | kept in the second | in backlog; a deliverable `docs/guide` was handed over from its folder |
| 6 | `repo` | at work across the upgrade | in progress: run 7 worked on it and was ended `stopped`, `server_shutdown` by the stop |
| 7 | `repo` | Plug the printer in | from `v0.2.0`: a gesture the lead asked for card 3, to do |
| 8 | `second` | on the repository more | from `v0.3.0`: in backlog, on the repository `service` of its project |

From `v0.2.0` there is also a note, the comment of card 2 is a mention, the decision names the option
it recommends and the trial has a form (two steps, a criterion, a number to fill). From `v0.3.0` the
project `repo` has a specification of two versions, `second` builds on `repo`, and `second` has the
repository more.

## What each home holds

The rows of each table, as the dump has them, and `owed`: what the home page counts for the user once
today's binary has started on that home. **A test asserts these numbers by reading this table**
(`support::held`), never a count of its own; test 6 of `e2e_upgrade.rs` holds the table against the
dumps.

| Home | `schema_migrations` | `projects` | `cards` | `runs` | `comments` | `requests` | `deliverables` | `events` | `mentions` | `notes` | `project_links` | `project_repos` | `project_specs` | `owed` |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| `v0.1.0` | 2 | 2 | 6 | 7 | 3 | 2 | 1 | 51 | 0 | 0 | 0 | 0 | 0 | 2 |
| `v0.2.0` | 4 | 2 | 7 | 7 | 3 | 2 | 1 | 53 | 1 | 1 | 0 | 0 | 0 | 4 |
| `v0.3.0` | 7 | 2 | 8 | 7 | 3 | 2 | 1 | 58 | 1 | 1 | 1 | 1 | 2 | 4 |

## Writing a home

    scripts/upgrade-fixture.sh 35f447d v0.1.0

It needs a sandbox that runs (`wzdr doctor`): the agents of the script work in one. Run twice, it writes
the same exports and a dump that differs by its instants alone: every commit of the script gets the
date of its place in the history. It checks what it wrote — no row of `tokens`, no token and no hash of
one, no path of the machine, every commit the database names in an export — and that the binary it
built holds exactly the migrations of that commit.
