# Upgrading

A new version of `wzdr` is a new binary on the same home folder. Stop the server, replace the binary, start
it again:

    wzdr stop
    # put the new binary in place
    wzdr serve --detach

`wzdr stop` ends the runs first; the next start launches their cards again, each in the session it was in and
in the same worktree — a run of Hermes stopped before the end of its first turn among them: Hermes prints its
session's id on standard error from the start, and the board keeps it as soon as it is there
([`harnesses/hermes.md`](harnesses/hermes.md#the-stream)); what it had written is still in the card's worktree.
And Hermes holds a session cut in the middle of a turn for five minutes: its run is there meanwhile, and prints
nothing. Three things of
your home folder (`WZDR_HOME`, else `~/.local/share/wzdr`) change shape with the versions, and each is
upgraded at that start, before the server listens.

## From 0.3.0 to 0.4.0

**One gesture is asked of you, if Hermes was logged in**: run `wzdr harness login hermes` once, after the start.
This version checks that the eight settings a run needs were set by a login of its own, and `0.3.0` left no such
mark: until then Hermes is « unavailable », its sheet and `wzdr doctor` name the command, and the cards of its
roles wait with it. The login keeps the provider and the key you chose; it takes some seconds and asks nothing.

What else changes on the board, with nothing to do:

- **The version is a number.** Every binary before this one said `0.1.0`; `wzdr status` now says `0.4.0`, and the
  schema goes from 7 to 9 (below).
- **Costs recorded before stay as they were recorded.** Claude Code gives a session's total, and `0.3.0` wrote it
  down as the run's: a card resumed or sent back counts its earlier runs again. From this version on each run
  holds its own cost; the consumption page adds the old figures as they are, so a period that reaches back before
  the upgrade reads high.
- **« Delivered » says less than it did.** A message to a run told through a file (Hermes, `agy`) is now `queued`
  until its session takes it. The journal's older lines call the same thing `delivered`.
- **A run that handed over and stays** is ended a success after five minutes, and **a run whose card was
  frozen** ends `frozen`, which is no failure ([`workflow.md`](workflow.md#how-a-run-ends)). Runs that ended
  earlier keep the cause they ended with.
- **The new pages start with what the board already knows**: performance and incidents are read from the cards
  and the runs, old ones included; a harness's quota windows appear after its next run.

## The database

The schema is a numbered list of migrations inside the binary. The database remembers which ones it has,
each with the checksum of its text.

- **A backup first.** Before a migration is applied to a database that holds something, the whole database
  is copied to `<home>/backups/wzdr-before-<number>-<instant>.db`. Then each pending migration is applied,
  in one transaction each. (The server also writes `wzdr-daily-<instant>.db` once a day and keeps fourteen.)
- **Nothing to do by hand.** `wzdr status` shows the schema's number once the server answers.

What the migrations of the third increment do to a board of the second (schema 4). Each only adds: no
table is made again, no row is rewritten.

| Migration | Adds | What your board looks like after it |
|---|---|---|
| 5, `projects` | a project's description, its status, the number of its specification's current version; the table of the links between projects | every project is `active`, with no description and no link; it has a lane of the board as soon as there are two |
| 6, `specs` | the table of the specifications' versions | no project has a specification: `wzdr project spec <slug>` prints nothing and « version 0 », and a first save names base 0 |
| 7, `repositories` | the table of a project's repositories more, and on a card the repository it names; two triggers that hold « a repository is one project's » across the two tables | no project has a repository more, and every card is on its project's own repository — where its branch and its worktree already are |

Nothing of your repositories is touched, and nothing is asked of you: the cards, their runs, the requests
and the deliverables keep their project. Scenario S28 of `crates/wzdr/tests/e2e_org.rs` plays it on a board
of two projects, written by the binary of the second increment (« What the suite plays », below).

**A project registered before this version keeps the path it was given.** From this version on, the path of
a repository is resolved when a project is registered — links followed, no `..`, no trailing separator —
so that one repository cannot become two projects under two spellings. A project you registered earlier
through a link to its repository was stored under the link's path, and stays so: the upgrade does not
rewrite it. Two things follow. Registering **the same repository again by its real path** is not refused —
the board compares texts, and these two differ —, and would give you two projects, two merge queues, on one
repository: do not. And one disk mounted at two places is two paths for the board, at any version. `wzdr
project list` shows the path each project holds. No command changes it: a project whose path is a link's
works as it did, and stays the one project of that repository as long as nobody registers the repository
under another spelling ([`workflow.md`](workflow.md), « Projects »).

The fourth increment's two migrations also only add. Migration 8, `ops`, is the table of the last reading of
each quota window a harness tells of: empty until a harness runs. Migration 9, `pull_requests`, adds a project's `merge_mode` and a card's `pull_request`: every project is
`local` and merges as it did; nothing is sent anywhere until you switch a project
([`workflow.md`](workflow.md#a-merge-by-pull-request)).

## The configuration

`<home>/config.toml` starts with `config_version`. It holds how the tool is installed on this machine: the
port, what the sandbox lets in besides its defaults, a harness's program and how it logs in, the lead's
harness. What the board *does* — caps, delegation, the review rule — is not in this file: those are
settings (`wzdr setting list`), kept in the database and upgraded with it.

- A file of an older version is read, rewritten in the current shape, and **the file as it was is kept
  beside it**, as `config.toml.v<old version>.bak`.
- A version the binary does not know, a key it does not know or a value it cannot use is refused at start,
  by name. Fix the file, or move it away: a start with no file writes a fresh one.

The current version is 2, which adds `[forge]` (`program`: the `gh` to use, when it is not the one on the
`PATH`). The first start of a new binary on a file of version 1 rewrites it and keeps it as
`config.toml.v1.bak`. **The rewritten file holds no comment**: comments you had written are in the `.bak`
only.

## The skills

The skills an agent is told to read are files of the tool, installed under `<home>/skills/<name>/SKILL.md`.
You may edit them. At each start:

| The installed file | A new version of the tool |
|---|---|
| is as the tool wrote it | replaces it |
| was edited by you | leaves it alone, writes the new text beside it as `SKILL.md.new`, and tells the lead |
| does not exist | writes it |

So an upgrade never overwrites an edit, and never leaves an old skill in place without saying so. To take
the new text, compare the two files, keep what you want in `SKILL.md`, and delete `SKILL.md.new`.
`<home>/skills/manifest.json` is the tool's memory of what it last offered: leave it alone.

`wzdr skills` shows where each stands: a line a skill, with `edited` when the installed text is not the one this
version offers and `newer text beside it` when a `SKILL.md.new` waits. It needs no server.

## What the suite plays

An upgrade is not tried on a database made for the test: it is played, at every merge, from **homes the
binaries of the earlier versions wrote**. `crates/wzdr/tests/fixtures/homes/` holds one folder a version
— `v0.1.0`, `v0.2.0`, `v0.3.0`: the three increments before this one —, each the home that version's own
binary left after one fixed script: two projects on two repositories, a card merged, one in review with
its verdict, one in backlog, one an agent froze on a trial it asked, one a run was working on when the
server was stopped, a decision answered, a deliverable, a skill the user edited; and what each version
added (a gesture, a note, a request with a form; a specification, a link, a repository more). The page of
that folder lists every card and every count.

`crates/wzdr/tests/e2e_upgrade.rs` makes each home again and starts today's binary on it:

| From each home | What is read |
|---|---|
| the start | one backup before the first migration that home lacks, holding the board as it was; every migration applied |
| the board | each card in its column with its comments, its runs and its verdict; the requests — those of the first version, which had labels and places, read as options with ids —; the deliverable; from the later homes the gesture, the note, the form, the projects' link, the specification and the repository more |
| the card that was at work | launched again with no gesture: its new run resumes the stopped one, in the same session, in a worktree made again |
| the skills | the edited one left alone with the new text beside it, one that version installed and this one changed replaced, one this version adds written, and the lead told |
| a card made after the upgrade | worked, reviewed and merged |
| a second start | no other backup, no skill written again, and nothing in the journal but that start — played with the dispatcher paused: the card that was at work is launched again at every start |
| `config.toml` | rewritten once in the current shape, with every value it had; the file as that version wrote it beside it, byte for byte; a second start writes neither |

`scripts/upgrade-fixture.sh <commit> <version>` writes such a home: it builds that commit and plays the
script with that binary. A home that is committed is never edited — it is what that version wrote —,
so a new version adds a folder, and a new migration adds nothing: the suite reads the schema's number
from the code. What it cannot play is a real session of a harness across an upgrade: that is tried by hand when a version is
closed. For `0.4.0` it was, on Claude Code and on Hermes: a session of each, stopped at work by the binary of
`0.3.0`, went on under this one with what it knew.

## Going back

Every copy of the board is a file of `<home>/backups`:

| File | Written |
|---|---|
| `wzdr-before-<number>-<instant>.db` | by a start, before the first migration it applies: the board as the older version left it |
| `wzdr-daily-<instant>.db` | once a day by the server; the last fourteen are kept |
| `wzdr-manual-<instant>.db` | by `wzdr backup`, whenever you ask, with or without a server running; never pruned |
| `wzdr-before-restore-<instant>.db` | by `wzdr restore`: the board a restore replaced |

To put one back:

    wzdr stop
    wzdr restore <home>/backups/<file>
    wzdr serve --detach

`wzdr restore` refuses while a server runs. It first copies the board it is about to replace — so a
restore can itself be undone, by restoring that copy —, then puts the file in its place. The file you
named stays where it is.

- **Back to the version before an upgrade.** Restore the `wzdr-before-<number>-…` that upgrade wrote, **then
  put the older binary back** before you start the server: the newer one would migrate the board again.
  The older versions have no `wzdr restore`: run it with the newer binary, it migrates nothing.
- **A backup of an older version, started by the current binary**, is upgraded as any home is: a backup
  first, then the migrations.
- **A backup of a newer version** is put in place by `wzdr restore`, and refused by the next start — « the
  database is at version <n>, newer than this program knows » —: put the newer binary back, or restore an
  older file.
- **What a start refuses and a restore mends.** « the database lacks migration <n> » and « the database is
  at version <n>, newer than this program knows » name a database this binary cannot use: restore the
  last backup this version wrote, or run the version the database is at. « migration <name> differs from
  the one applied to this database » names a binary whose migrations were edited: put the binary back as
  it was released, the database is sound.

What a restore does not do:

- **It takes nothing from the repositories.** A commit merged after the backup stays on the main branch,
  a card's branch and its worktree stay where they are; the restored board shows each card as it was when
  the backup was written, and a card made since is not on it.
- **`config.toml` and the skills are not in a backup**: they are files of the home, left as they are.
- **Never copy `wzdr.db` by hand.** Beside it, `wzdr.db-wal` holds what was written and is not in the
  file yet — while the server runs, and after a kill or a crash. A clean `wzdr stop` folds it into
  `wzdr.db` and empties it, but `wzdr backup` reads both whatever happened: a copy of the one file taken
  at any other time is an older board, or none.

## What is not upgraded for you

- **The desktop application** is run from the repository: rebuild it with the binary.
- **A harness** (Claude Code, Hermes, `agy`) upgrades by its own means. Each adapter was measured against
  one version of its harness, named in its page ([`harnesses/claude-code.md`](harnesses/claude-code.md),
  [`harnesses/hermes.md`](harnesses/hermes.md), [`harnesses/agy.md`](harnesses/agy.md)); `wzdr doctor` shows
  the one you have, and says « unavailable: needs <version> » of an older one. **After an update of
  Hermes**, send a message to a run at work (`wzdr run message`), read that it is journaled `queued` and that the session takes it (the run's inbox empties while it works):
  the plug-in that hands a session the board's messages reads a function of Hermes's code, which an update
  may move — the messages are then journaled « not delivered » at the run's end, and nothing else fails.
- **The logins made for the tool** (`<home>/harness/<id>`) are yours to renew when they expire: `wzdr setup`
  says which is left, `wzdr harness login <id>` makes it again. A card of Hermes takes a renewed key at its
  next run.
- **The project's repositories** hold nothing of the tool but the cards' worktrees under `.worktrees/`, which
  no upgrade touches.
