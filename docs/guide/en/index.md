# wzdr guide

This guide introduces wzdr, a local board where one interactive lead coordinates headless agents across git worktrees and sandboxes. It explains how the parts fit together and points to the reference pages for exact rules and commands.

## What wzdr is

wzdr is a single binary (`wzdr`) that runs a local server on `127.0.0.1` and provides the command line everyone acts through. A desktop application shows the board and hosts the lead's terminal.

| Part | Role |
|---|---|
| **The lead** | One interactive session on your own harness (`claude-code`, `hermes`, or `agy`). It scopes work, writes cards, answers notices, and validates approved cards by delegation. |
| **Headless agents** | Background runs launched by the dispatcher when a card enters `todo` or `review`. Each run works in its own git worktree and sandbox. |
| **The board** | Five columns (`backlog`, `todo`, `in_progress`, `review`, `done`), a merge queue that fast-forwards `main`, and a home page that shows only what waits for you. |

Everything runs locally: the server listens on `127.0.0.1` only, stores state in SQLite under `<home>` (`WZDR_HOME`, by default `~/.local/share/wzdr`), and sends nothing outside unless you give an agent network access or configure a forge.

## What it is not

- **Not a cloud service.** No account with wzdr, no telemetry, no remote runner.
- **Not a bare prompt loop.** Every state change goes through one transaction, is recorded in the journal, and is checked against [workflow rules](../../workflow.md).
- **Not a multi-user server.** One human (`user`) owns the board and its tokens.
- **Not verified on macOS.** Linux (`bubblewrap`) is where it was built and run; macOS sandbox support is experimental ([macOS checklist](../../macos.md)).

## Read next

- [First steps](first-steps.md) — from a built binary to a first merged card.
- [Concepts](concepts.md) — the lead, columns, roles, cross-harness review, freezes, requests, gestures, worktrees, and projects.
- [Settings and operations](settings-and-operations.md) — configuration, incidents, consumption, diagnostic, performance, and the time line.
- [Harnesses](harnesses.md) — Claude Code, Hermes, and `agy` side by side.
- [Security](security.md) — what an agent sees in its sandbox and what stays open.
- [Extending](extending.md) — adding roles, skills, or adapters.
- [Upgrading](upgrading.md) — moving to a new binary, backups, and restoring.
