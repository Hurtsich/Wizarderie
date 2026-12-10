# Wizarderie

An open-source agentic development environment, for developers who want more than an IDE or a lone agent.
One interactive session, **the lead**, coordinates **headless agents** through a **board of cards**.
Each agent works in its own git worktree, in a sandbox; a merge queue is the only way onto the main branch.
It aims to be sober and complete: it works for as many cases as possible, with few settings, on purpose.
It is meant to be easy to extend, and to upgrade without breaking what you have.
One binary, `wzdr`, is both the server (API, live stream, dispatcher, merge queue) and the command line.
A desktop application (Tauri 2) shows the board and hosts the lead's terminal.
Linux and macOS. Everything runs locally: the server listens on `127.0.0.1` only.
The first harness is Claude Code; others come through the same adapter.

**State:** the repository builds and checks itself and does nothing yet (`wzdr --version`). The plan of the
first increment is [`docs/plans/I1.md`](docs/plans/I1.md); the map of the documentation is
[`docs/README.md`](docs/README.md).

## Build and check

    make check    # format, lints, tests, generated types, front
    make build    # the page, then the release binary
    make e2e      # end-to-end suites

What you need and the rules a change obeys: [`CONTRIBUTING.md`](CONTRIBUTING.md).

Licence: Apache-2.0 ([`LICENSE`](LICENSE)).
