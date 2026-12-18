---
name: board
description: How to read the board and act through wzdr, by duty, using --json to read and exit codes.
read: always
duty: any
---

# Using the board (`wzdr`)

Your session runs with `WZDR_URL` and a run-scoped `WZDR_TOKEN` already set in the environment, alongside `WZDR_CARD`, `WZDR_RUN`, `WZDR_ROLE`, `WZDR_KIND`, and `WZDR_CONTEXT`. Always act through `wzdr`; never read token files on disk.

General form:

```text
wzdr [--json] [--url <u>] <command>
```

Use `--json` when reading structured data (errors print JSON on stderr). Note: `wzdr card show <id>` without `--json` prints card, comments, and `why`, while `--json` returns the card object alone; use `wzdr --json card comments <id>` and `wzdr --json why <id>` for those in JSON. Use plain commands without `--json` when acting.

## Reading (all duties)

- `wzdr --json board [--project <slug>]` — every card as one flat list, each with its `status` (without `--json`, the same cards printed by column); pass `--project <slug>` to read cards of another project, or omit it to read across all projects
- `wzdr card show <id>` — card details, comments, and `why` (`--json` returns only the card object)
- `wzdr --json card comments <id>` — card comments in JSON
- `wzdr --json why <id>` — why a card is launched or held
- `wzdr --json runs [--active]` / `wzdr --json run show <id>` — run history or one run
- `wzdr --json request list [--open]` — open or past user requests
- `wzdr --json project list` / `wzdr --json project show <slug>` — repository path, main branch, `verify_cmd`
- `wzdr project spec <slug> [--version <n>]` / `wzdr --json project spec <slug> [--history]` — read a project's specification or its version history
- `wzdr --json role list` / `wzdr --json role show <name>` — role settings
- `wzdr --json setting list` / `wzdr --json setting get <key>` — board settings
- `wzdr --json harness list` / `wzdr --json status` — server health and dispatcher state

## Project specification (`spec.md`)

When your project has a specification, the engine writes its current version as `spec.md` in `$WZDR_CONTEXT` (named under `## Context` in your first message). Read it when the card refers to it, or when two readings of the card are possible. An agent never writes the specification — if something in it seems wrong or incomplete, say so in a comment or propose a text; only the user or the lead saves a new version.

## Your card's repository

Your card is one repository's: your worktree is in it, you see no other of the project, and a sub-card you propose is on yours unless you name another.

## Acting on your own card (`$WZDR_CARD`)

All duties (your card only):

- `wzdr card comment <id> <text>|-` — post a progress or closing comment (`-` reads stdin; max 20 000 chars)
- `wzdr request ask <card> <text> --kind <kind> [--option <label>]... [--recommend <n>] [--source <file>] [--freeze]` — ask the user (`--kind` is required: `decision` with 2 to 5 `--option` labels and `--recommend` naming one by its place from 1, `validation` to confirm, or `trial` to ask the user to try something, which needs its steps and so a `--source` file holding the whole request; `--freeze` holds the card until answered)
- `wzdr gesture <card> <title> -d <text> [--freeze]` — ask the user to do what only a human can (a card assigned to them); `wzdr request applied <id> [-m <note>]` — say what was done with an answer; the `asking` skill says which one to use and how to write it
- `wzdr request withdraw <id>` — withdraw a request you asked
- `wzdr card freeze <id> -m <reason> [--until-card <id>]... [--until-request <id>]` / `wzdr card unfreeze <id>` — hold or release your card (`-m` required, max 300 chars)
- `wzdr card propose <title> [-d <text>]` — suggest an out-of-scope card as an open proposal in `backlog`

Work duty (`in_progress`):

- `wzdr card move <id> review` — hand the card over once committed and verified (the only column move an agent may perform)

Review duty (`review`):

- `wzdr card review <id> approve|changes [-m <text>]` — record the review verdict (`-m` is mandatory for `changes`)

## Refused to agents (exit 1)

Agents cannot create non-proposal cards, edit card fields, take cards, move cards to `todo` or `done`, relaunch or archive cards, triage proposals, answer requests, read run logs or control runs (`run log`, `run stop`, `run message`), or modify projects, roles, settings, and harnesses.

## Exit codes

- `0` — done
- `1` — refused by a rule (HTTP 4xx)
- `2` — invalid command usage
- `3` — server does not answer
- `4` — timed out (`wzdr wait`)
My own note.
