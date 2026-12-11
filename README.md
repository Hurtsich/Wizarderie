# Wizarderie

An open-source agentic development environment, for developers who want more than an IDE or a lone agent.
One interactive session, **the lead**, coordinates **headless agents** through a **board of cards**.
Each agent works in its own git worktree, in a sandbox; a merge queue is the only way onto the main branch.
It aims to be sober and complete: it works for as many cases as possible, with few settings, on purpose.
It is meant to be easy to extend, and to upgrade without breaking what you have.
One binary, `wzdr`, is both the server (API, live stream, dispatcher, merge queue) and the command line.
A desktop application (Tauri 2) shows the board and hosts the lead's terminal.
The board speaks English and French (the page fully; the API's refusals on request).
Everything runs locally: the server listens on `127.0.0.1` only.

**State.** The first increment, the kernel, is built: the board and its cards, roles, the dispatcher, a
worktree and a sandbox for each agent, review and validation by delegation, the merge queue, freezes and
requests, deliverables, the Claude Code adapter, and the desktop application with the lead's terminal and
its watch. **Linux** is where it was built and run. **macOS is experimental, not verified**: its sandbox
was written without a Mac ([`docs/macos.md`](docs/macos.md) is the checklist that will change that). Not
there yet: the home page and the pages of requests, projects as swimlanes, the Hermes and Antigravity
adapters, the settings and operations pages. The tool has no final name: its command line is `wzdr`.

## The first run

You need Rust through `rustup`, Node 24 or later, git, and on Linux
[bubblewrap](https://github.com/containers/bubblewrap) (`bwrap`) for the sandbox. From a clone of this
repository, five commands:

    make build                                   # the page, then the binary
    cargo install --path crates/wzdr --locked    # `wzdr` on your PATH
    wzdr serve --detach                          # the server, on 127.0.0.1:7717
    wzdr init                                    # run it in the main checkout of a repository of yours
    echo "http://127.0.0.1:7717/#token=$(wzdr token)"

The last one prints the address of the board: open it in a browser. The page keeps the token for the tab's
session and removes it from the address. `wzdr init` registers the repository of the folder you are in as a
project; add `--verify '<command>'` to give the merge queue the check it must pass (your tests).

Then, before the first agent:

    wzdr doctor                        # the sandbox and its self-test, git, each harness
    wzdr harness login claude-code     # a login of Claude Code for the tool's agents, apart from your own

And the first card, from the repository's folder:

    wzdr card create "Say hello" -d "Add a file hello.txt that says hello." --assignee worker --status todo
    wzdr board                         # the cards by column
    wzdr why 1                         # why a card moves, or does not

A card put in `todo` starts by itself: an agent of its role takes it, works in
`.worktrees/card-<id>` on the branch `card/<id>`, comments, and hands it to review. A reviewer approves it or
sends it back; you validate it — in its panel on the board, or `wzdr card move <id> done` — and the merge queue
rebases it, runs the project's check and fast-forwards your main branch. `wzdr stop` stops the server.

The desktop application is run from the repository for now: `cd app && npm run tauri dev` (on Linux it
needs Tauri's system libraries, see [`CONTRIBUTING.md`](CONTRIBUTING.md)). Its terminal hosts the lead: an
interactive session of your harness that is told what happens on the board and validates approved cards in
your place, by delegation.

## Read next

| | |
|---|---|
| [`docs/workflow.md`](docs/workflow.md) | who may do what on a card, how a run ends, why a card starts or does not |
| [`docs/cli.md`](docs/cli.md) | every command |
| [`docs/security.md`](docs/security.md) | what an agent sees, and what the sandbox leaves open — read it before giving agents the network |
| [`docs/upgrading.md`](docs/upgrading.md) | what a new version does to your database, configuration and skills |
| [`docs/architecture.md`](docs/architecture.md) | what runs and which crate holds what |
| [`docs/README.md`](docs/README.md) | the map of the documentation |

## Build and check

    make check    # format, lints, tests, desktop shell, generated types, front
    make build    # the page, then the release binary
    make e2e      # end-to-end suites

What you need and the rules a change obeys: [`CONTRIBUTING.md`](CONTRIBUTING.md).

Licence: Apache-2.0 ([`LICENSE`](LICENSE)).
