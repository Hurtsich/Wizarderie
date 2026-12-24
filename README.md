# Wizarderie

An open-source agentic development environment, for developers who want more than an IDE or a lone agent.
One interactive session, **the lead**, coordinates **headless agents** through a **board of cards**.
Each agent works in its own git worktree, in a sandbox; a merge queue is the only way onto the main branch.
It aims to be sober and complete: it works for as many cases as possible, with few settings, on purpose.
It is meant to be easy to extend, and to upgrade without breaking what you have.
One binary, `wzdr`, is both the server (API, live stream, dispatcher, merge queue) and the command line.
A desktop application (Tauri 2) shows the pages and hosts the lead's terminal.
You stay in the loop: a home page opens on what waits for you, and an agent that needs you asks.
The board speaks English and French (the page fully; the API's refusals on request).
Everything runs locally: the server listens on `127.0.0.1` only.

**State.** Version 0.4.0: the four increments of the specification are built. The first is the kernel: the
board and its cards, roles, the dispatcher, a worktree and a sandbox for each agent, review and validation by
delegation, the merge queue, freezes, deliverables, the Claude Code adapter, and the desktop application with
the lead's terminal and its watch. The second puts the human in the loop: the home page — what waits for you,
the answers you gave, your notes, the sessions at work, a logbook —, requests with their page and their form
(a decision, a trial, a validation), gestures and a board of your own cards, mentions, and a theme that
follows the sun. The third is the organisation and the harnesses: **projects** — each an app with a
repository of its own, a lane of the board, a versioned specification, and repositories more for an app made
of several services —, two adapters beside Claude Code's, **Hermes** and **Antigravity** (`agy`), each run
whole inside the sandbox on a login made for the tool, a review that can be required from another harness
than the author's, and `wzdr setup`, the assistant of the first run. The fourth is the running of it: a
**settings** tab (the board's settings, the harnesses, the roles and their models), the **operations**
(incidents, a diagnostic, consumption, performance, a time line), the **documentation** as a tab of the
application with a guide in English and in French, a **pull request** in place of the local merge for a
project that asks for it, and upgrades played from homes the earlier versions wrote, with a backup and a way
back.
**Linux** is where it was built and run. **macOS is experimental, not verified**: its sandbox
was written without a Mac ([`docs/macos.md`](docs/macos.md) is the checklist that will change that). **Run with
the real harnesses**: a card worked, reviewed and merged, a message read by a session at work, a stopped run
resumed — on Claude Code, on Hermes and on `agy` —, and a session of Claude Code and one of Hermes gone on
across an upgrade of the tool. **Not seen yet**: the lead woken by its watch without a keystroke, on any of the
three, because it takes a person at the application; and the pull request on a real forge from end to end — it
was measured on one by hand, and the product's own way was played against a stand-in.
**Not there**: a list of the hosts an agent may reach (the network of a role is all or nothing), and a bundle
to install: the tool is built from this repository.
The tool has no final name: its command line is `wzdr`.

## The first run

You need Rust through `rustup`, Node 24 or later, git, and on Linux
[bubblewrap](https://github.com/containers/bubblewrap) (`bwrap`) for the sandbox. From a clone of this
repository, three commands:

    make build                                   # the page, then the binary
    cargo install --path crates/wzdr --locked    # `wzdr` on your PATH
    wzdr setup                                   # the assistant: run it in a repository of yours

`wzdr setup` is a conversation: one question at a time, each with its default in brackets (an empty answer
takes it), each step ending on the line that proves it. **It starts the server first**, as `wzdr serve
--detach` does, when none runs on this home (a new home has neither a server nor a token) — it starts none
when you gave an address, or when it has nobody to ask. If the sandbox does not run here, it says why and
what repairs it, and stops there: run it again after the repair. Then it asks which of the harnesses on your machine
is your own, the lead's — a change of `config.toml` that the server reads only at its start, so it offers to
start it again, on the same port, unless a run is active —, offers the logins of the harnesses that are
installed and not logged in, says what each role is for and asks which harness runs it (the review on
another one when there is one, and `review.cross_harness = require`), proposes to mount the toolchains it
finds under your home (`~/.cargo/bin`, `~/.rustup`…) in the agents' sandbox, and registers the repository of
the folder you are in as a project (or asks for the path of one) — saying so when git has no name and email
for it, and offering to set them. If the configured port is held by another server (another home), it says so
and offers a port of its own. When the home is not the default one, it says before its steps the `export WZDR_HOME=…`
that makes your next commands reach it. It ends on the six steps of the installation, the address of the
page, an offer to open it signed in and, when your lead is Hermes, the three lines to add to Hermes's own
configuration. `wzdr setup --yes` takes every
default but the logins (it connects only the harnesses `--agents` names); `wzdr setup --status` only reads. Run it again whenever a login expires: it says what is left, or
that nothing is.

By hand, the same in five commands:

    wzdr serve --detach                # the server, on 127.0.0.1:7717
    wzdr init                          # run it in the main checkout of a repository of yours
    wzdr open                          # the page in your browser, signed in

and, before the first agent:

    wzdr doctor                        # the sandbox and its self-test, git, each harness
    wzdr harness login claude-code     # a login of the harness for the tool's agents, apart from your own
                                       # (`hermes` and `agy` the same way: docs/harnesses/)

`wzdr open` opens the page in your browser. It opens on the **home page**, which
says « Nothing waits for you » on a new board; « Board » in its header shows the cards. No token is ever in an
address: the browser gets a code good once, for two minutes, and the page keeps the token for the tab's
session. `wzdr init` registers the repository of the
folder you are in as a project; add `--verify '<command>'` to give the merge queue the check it must pass
(your tests). `wzdr skills` says what every session of the tool is told to read.

**A project is an app, with a repository of its own.** Another app is another project: `wzdr init` in its
repository, and the board draws a lane for each. A repository is one project's — registering it twice is
refused, whatever the path's spelling. An app made of several services keeps one project and adds its
other repositories (`wzdr project repo add`); a card then names the one it works in (`--repo`). Each project
has a specification, kept version by version: you and the lead write it (`wzdr project spec`, or its page),
agents read it.

And the first card, from the repository's folder:

    wzdr card create "Say hello" -d "Add a file hello.txt that says hello." --assignee worker --status todo
    wzdr board                         # the cards by column
    wzdr why 1                         # why a card moves, or does not

A card put in `todo` starts by itself: an agent of its role takes it, works in
`.worktrees/card-<id>` on the branch `card/<id>`, comments, and hands it to review. A reviewer approves it or
sends it back; you validate it — in its panel on the board, or `wzdr card move <id> done` — and the merge queue
rebases it, runs the project's check and fast-forwards your main branch — or, for a project you switched to
pull requests (`wzdr project set <slug> --merge pull_request`), pushes it and opens its pull request.
`wzdr stop` stops the server.

The home page follows all of it without a reload: the session at work and its bar in the logbook, then the
approved card — under « To validate » when only you can validate it, apart when the lead may do it for you
(the setting `delegation`, on by default). When an agent needs you it does not guess: it asks a **request** —
a decision among options, a trial to run, something to look at —, which you answer in its own page, or hands
you a **gesture**, a card of yours for what only a human can do (`wzdr board --mine`). Both wait at the top
of the home page and are counted beside « Home »; `wzdr awaiting` prints the same list. A note typed there
becomes a card when you say so.

When something is wrong, « Settings » carries a dot: its page **Incidents** says what failed and the command that
mends it, **Diagnostic** checks the server, the sandbox, git, each repository and each harness, and **Docs** holds
the guide. From a terminal: `wzdr ops incidents`, `wzdr ops diagnostic`.

The desktop application is run from the repository for now: `cd app && npm run tauri dev` (on Linux it
needs Tauri's system libraries, see [`CONTRIBUTING.md`](CONTRIBUTING.md)). Its terminal hosts the lead: an
interactive session of your harness that is told what happens on the board and validates approved cards in
your place, by delegation.

## Read next

| | |
|---|---|
| [`docs/guide/en/`](docs/guide/en/index.md), [`docs/guide/fr/`](docs/guide/fr/index.md) | **the guide**, also in the application's « Docs » tab: the first steps, the concepts, the settings and the operations, the harnesses, security, extending, upgrading |
| [`docs/workflow.md`](docs/workflow.md) | who may do what on a card, how a run ends, why a card starts or does not; requests, gestures, mentions and what the home page counts |
| [`docs/cli.md`](docs/cli.md) | every command |
| [`docs/security.md`](docs/security.md) | what an agent sees, what the sandbox leaves open, what an agent can show you — read it before giving agents the network |
| [`docs/harnesses/`](docs/harnesses/README.md) | how each harness is run for the agents — Claude Code, Hermes, `agy` —, its login, what its sandbox holds |
| [`docs/upgrading.md`](docs/upgrading.md) | what a new version does to your database, configuration and skills; a backup, and the way back |
| [`docs/architecture.md`](docs/architecture.md) | what runs and which crate holds what |
| [`docs/README.md`](docs/README.md) | the map of the documentation |

## Build and check

    make check    # format, lints, tests, desktop shell, generated types, front
    make build    # the page, then the release binary
    make e2e      # end-to-end suites

What you need and the rules a change obeys: [`CONTRIBUTING.md`](CONTRIBUTING.md).

Licence: Apache-2.0 ([`LICENSE`](LICENSE)).
