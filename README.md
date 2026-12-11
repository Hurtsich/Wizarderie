# Wizarderie

An open-source agentic development environment, for developers who want more than an IDE or a lone agent.
One interactive session, **the lead**, coordinates **headless agents** through a **board of cards**.
Each agent works in its own git worktree, in a sandbox; a merge queue is the only way onto the main branch.
It aims to be sober and complete: it works for as many cases as possible, with few settings, on purpose.
It is meant to be easy to extend, and to upgrade without breaking what you have.
One binary, `wzdr`, is both the server (API, live stream, dispatcher, merge queue) and the command line.
A desktop application (Tauri 2) shows the board and hosts the lead's terminal.
The board speaks English and French.
Linux and macOS. Everything runs locally: the server listens on `127.0.0.1` only.
The first harness is Claude Code; others come through the same adapter.

**State:** the core types, SQLite store, git worktree manager, sandbox runner, HTTP/SSE server, and web board are in place; the dispatcher, merge queue, CLI (`wzdr`), and desktop shell are being wired in increment I1. The plan of the first increment is [`docs/plans/I1.md`](docs/plans/I1.md); the map of the documentation is [`docs/README.md`](docs/README.md).

## The first five minutes

1. **Build the board and binary:**

       make build

2. **Start the server** (listens on `127.0.0.1:7717` by default, or pass `--port <n>`):

       wzdr serve

3. **Register a git repository** as a project from its main checkout:

       wzdr init --name my-project

4. **Open the board in a browser:** copy the user token with `wzdr token` and open `http://127.0.0.1:7717/`, or open `http://127.0.0.1:7717/#token=<token>` (the page stores the token in `sessionStorage` and strips `#token=…` from the URL).

5. **Create and follow cards:** add a card in `backlog` or drag it to `todo` so an assigned work role picks it up, inspect its `why` status, Markdown description, runs, requests, and comments in the card panel, and validate approved cards to send them to the merge queue.

## Build and check

    make check    # format, lints, tests, desktop shell, generated types, front
    make build    # the page, then the release binary
    make e2e      # end-to-end suites

What you need and the rules a change obeys: [`CONTRIBUTING.md`](CONTRIBUTING.md).

Licence: Apache-2.0 ([`LICENSE`](LICENSE)).
