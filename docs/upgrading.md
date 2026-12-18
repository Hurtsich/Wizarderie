# Upgrading

A new version of `wzdr` is a new binary on the same home folder. Stop the server, replace the binary, start
it again:

    wzdr stop
    # put the new binary in place
    wzdr serve --detach

`wzdr stop` ends the runs first; the next start resumes them where their sessions were. Three things of
your home folder (`WZDR_HOME`, else `~/.local/share/wzdr`) change shape with the versions, and each is
upgraded at that start, before the server listens.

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
of two projects.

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

## The configuration

`<home>/config.toml` starts with `config_version`. It holds how the tool is installed on this machine: the
port, what the sandbox lets in besides its defaults, a harness's program and how it logs in, the lead's
harness. What the board *does* — caps, delegation, the review rule — is not in this file: those are
settings (`wzdr setting list`), kept in the database and upgraded with it.

- A file of an older version is read, rewritten in the current shape, and **the file as it was is kept
  beside it**, as `config.toml.v<old version>.bak`.
- A version the binary does not know, a key it does not know or a value it cannot use is refused at start,
  by name. Fix the file, or move it away: a start with no file writes a fresh one.

There has been one version of this file so far, so no upgrade has had anything to rewrite yet.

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

## What is not upgraded for you

- **The desktop application** is run from the repository in this increment: rebuild it with the binary.
- **A harness** (Claude Code, Hermes, `agy`) upgrades by its own means. Each adapter was measured against
  one version of its harness, named in its page ([`harnesses/claude-code.md`](harnesses/claude-code.md),
  [`harnesses/hermes.md`](harnesses/hermes.md), [`harnesses/agy.md`](harnesses/agy.md)); `wzdr doctor` shows
  the one you have, and says « unavailable: needs <version> » of an older one. **After an update of
  Hermes**, send a message to a run at work (`wzdr run message`) and read that it is journaled delivered:
  the plug-in that hands a session the board's messages reads a function of Hermes's code, which an update
  may move — the messages are then journaled « not delivered » at the run's end, and nothing else fails.
- **The logins made for the tool** (`<home>/harness/<id>`) are yours to renew when they expire: `wzdr setup`
  says which is left, `wzdr harness login <id>` makes it again. A card of Hermes takes a renewed key at its
  next run.
- **The project's repositories** hold nothing of the tool but the cards' worktrees under `.worktrees/`, which
  no upgrade touches.
