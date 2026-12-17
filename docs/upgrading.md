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

The server refuses to start, with a sentence, in three cases. Nothing was changed when it does.

| It says | What happened | What to do |
|---|---|---|
| `the database is at version <n>, newer than this program knows` | you started an older binary on a home that a newer one upgraded | run the newer binary; or restore the backup made before that upgrade |
| `migration <number>_<name> differs from the one applied to this database` | the binary was built from sources where a released migration was edited | build from the released sources: a schema change is always a new migration, never an edit |
| `the database lacks migration <n>` | the record of the migrations was changed by hand | restore a backup |

To go back to the version before an upgrade: stop the server, put the old binary back, and copy the
`wzdr-before-…` file over `<home>/wzdr.db` (remove `wzdr.db-wal` and `wzdr.db-shm` beside it). What the board
recorded since the upgrade is lost. A backup of the tool is a whole database; a copy of `wzdr.db` made by
hand is not one, since the last changes may still be in `wzdr.db-wal`.

**A restored board does not take git back with it.** The branches `card/<id>` and the worktrees of the cards
made since the backup are still in your repository, and the board no longer knows them. The next card you
create gets the number of one of them. Its first run does not take that card's branch and worktree over: it
puts them away (the server's log says so). **The commits** of the lost card are kept on the branch
`lost/card-<id>-<first 8 of the commit>`; **its uncommitted files are not**: they go with the worktree, so
copy out what you want from `<repo>/.worktrees/card-<id>` before you create the card that takes the number.
Merge the branch or delete it when you like:

    git -C <repo> branch -D lost/card-<id>-<sha>

A lost card whose number no new card has taken yet is left as it was; remove it yourself if you do not want it:

    rm -rf <repo>/.worktrees/card-<id> <home>/objects/card-<id>
    git -C <repo> worktree prune
    git -C <repo> branch -D card/<id>

and remove that card's line from `<repo>/.git/objects/info/alternates`.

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
- **A harness** (Claude Code) upgrades by its own means. The adapter was measured against one version of it
  ([`harnesses/claude-code.md`](harnesses/claude-code.md)); `wzdr doctor` shows the one you have.
- **The project's repositories** hold nothing of the tool but the cards' worktrees under `.worktrees/`, which
  no upgrade touches.
