# wzdr guide

This guide introduces wzdr, a local board where one interactive lead coordinates headless agents across git worktrees and sandboxes. Every page has a schema (how things are organised) and a graph (what happens, in what order), and is enough on its own to use the tool; the reference pages hold the exact rules.

```figure
index-schema
```

## What wzdr is

wzdr is a single binary (`wzdr`) that runs a local server on `127.0.0.1` and provides the command line everyone acts through. A desktop application shows the board and hosts the lead's terminal.

| Part | Role |
|---|---|
| **You (`user`)** | The one human: you decide, answer and validate. |
| **The lead** | One interactive session on your own harness (`claude-code`, `hermes`, or `agy`). It scopes work, writes cards, answers notices, and validates approved cards by delegation. |
| **Headless agents** | Background runs launched by the dispatcher when a card enters `todo` or `review`. Each run works in its own git worktree and sandbox. |
| **The board** | Five columns (`backlog`, `todo`, `in_progress`, `review`, `done`), a merge queue that moves your main branch, and a home page that shows what waits for you. |

A **harness** is the program that runs a model: Claude Code, Hermes or Antigravity (`agy`).

```figure
index-graph
```

## What it is not

- **Not a cloud service.** No account with wzdr, no telemetry, no remote runner. The server listens on `127.0.0.1` only and keeps its state in SQLite under `<home>` (`WZDR_HOME`, by default `~/.local/share/wzdr`).
- **Not a bare prompt loop.** Every state change goes through one transaction, is recorded in the journal, and is checked against [workflow rules](../../workflow.md).
- **Not a multi-user server.** One human (`user`) owns the board and its tokens.
- **Not verified on macOS.** Linux (`bubblewrap`) is where it was built and run; macOS support is experimental ([macOS checklist](../../macos.md)).

## Read in this order

- [First steps](first-steps.md) — install, then take a first card to your main branch.
- [Concepts](concepts.md) — the lead, the cards, the columns.
- [Roles and review](roles-and-review.md) — who works, who reviews, who validates.
- [Runs](runs.md) — what an agent does, why a card waits, how a run ends.
- [When it needs you](asking-you.md) — requests, gestures, mentions, the home page.
- [Worktrees and merge](worktrees-and-merge.md) — how the work reaches your branch.
- [Projects](projects.md) — several applications, specifications, deliverables.
- [Screens](screens.md) — every screen of the application.
- [Commands](commands.md) — every command.
- [Settings and operations](settings-and-operations.md) — the settings and health pages.
- [Configuration](configuration.md) — settings keys, `config.toml`, variables, the home folder.
- [Harnesses](harnesses.md) — Claude Code, Hermes and `agy` side by side.
- [Security](security.md) — what an agent sees and what stays open.
- [Extending](extending.md) — roles, skills, adapters.
- [Upgrading](upgrading.md) — new versions, backups, restoring.
