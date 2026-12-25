# Wizarderie

An open-source agentic development environment where one interactive lead coordinates sandboxed headless agents through a board of cards, each in its own git worktree.

*Lire en français : [README.fr.md](README.fr.md)*

![Wizarderie board](docs/images/board.png)

## Why try it

- **Safe by construction:** every agent runs in its own git worktree and sandbox (`bubblewrap` on Linux); a merge queue rebases, runs your check command, and is the only way onto your main branch.
- **One lead, multiple harnesses:** works with Claude Code, Hermes, and Antigravity (`agy`). You can require reviews from a different harness than the author's.
- **Local and human-in-the-loop:** single `wzdr` binary on `127.0.0.1` only, desktop app (Tauri 2) with an integrated lead terminal, English and French UI, and a home page that surfaces what waits for you (requests, gestures, validations).

## Try it in three commands

You need Rust through `rustup`, Node 24 or later, git, and on Linux [bubblewrap](https://github.com/containers/bubblewrap) (`bwrap`) for the sandbox. From a clone of this repository (~3 min 30 s for the first build):

```sh
make build                                   # the page, then the binary (~3 min 30 s on a fresh build)
cargo install --path crates/wzdr --locked    # `wzdr` on your PATH
wzdr setup                                   # the assistant: run it in a repository of yours
```

`wzdr setup` starts the server if none is running, checks the sandbox and git, tells you which harness is the lead (and how to change it in `config.toml`), offers to log in installed harnesses, asks which harness runs any role without a usable one, and **once** — the first time at least two harnesses are usable and every active role shares the same one, including on a later run — asks who reviews, proposing the other harness and `review.cross_harness = require` (your answer, including `keep`, is remembered; a choice made via `wzdr role set` or `wzdr setting set review.cross_harness` counts as answered). It then proposes read-only mounts for detected toolchains (`~/.cargo/bin`, `~/.rustup`…), and registers your repository as a project (offering to set git `user.name` and `user.email` if missing).

`wzdr setup --yes` takes every default without asking (logging in only the harnesses `--agents` names), and on an existing installation leaves your review choice unchanged while printing the lead, reviewer, `review.cross_harness`, and the commands to change them. `wzdr setup --status` only reads and exits `1` when something is still missing. Run `wzdr setup` again whenever a login expires or after connecting a second harness.

## By hand, in three commands

```sh
wzdr serve --detach                # the server, on 127.0.0.1:7717
wzdr init                          # run it in the main checkout of a repository of yours
wzdr open                          # the page in your browser, signed in
```

and, before the first agent:

```sh
wzdr doctor                        # the sandbox and its self-test, git, each harness
wzdr harness login claude-code     # a login of the harness for the tool's agents, apart from your own
                                   # (`hermes` and `agy` the same way: docs/harnesses/)
```

`wzdr open` opens the **home page** without putting any token in a URL: the browser exchanges a one-time code, good for two minutes, for a session of its own. A new tab opens signed in, and « Sign out » signs them all out. `wzdr init --verify '<command>'` tells the merge queue which check to pass before merging. `wzdr skills` shows what every session of the tool is told to read.

## Your first card

From the repository's folder:

```sh
wzdr card create "Say hello" -d "Add a file hello.txt that says hello." --assignee worker --status todo
wzdr board                         # the cards by column
wzdr why 1                         # why a card moves, or does not
```

A card put in `todo` starts by itself: an agent takes it, works in `.worktrees/card-<id>` on branch `card/<id>`, comments, and hands it to review. Once approved and validated (`wzdr card move <id> done`, or from the board), the merge queue rebases it, runs your check, and fast-forwards your main branch — or opens a pull request if you switched the project (`wzdr project set <slug> --merge pull_request`). `wzdr stop` stops the server.

## How it is organized

- **Projects:** each project is an app with its own repository (or several repositories for multi-service apps via `wzdr project repo add`), a lane on the board, and a versioned specification (`wzdr project spec`).
- **Human in the loop:** requests (decisions, trials, validations) and gestures (`wzdr board --mine`) wait at the top of the home page (`wzdr awaiting`). A note typed there can become a card when you say so.
- **Operations:** « Settings » shows **Incidents**, **Diagnostic**, **Consumption**, **Performance**, **Timeline**, harnesses, roles/models, and **Docs**. From the terminal: `wzdr ops incidents`, `wzdr ops diagnostic`, `wzdr ops consumption`, `wzdr ops performance`, `wzdr events`.
- **Desktop app:** no installer yet. From a clone, `make app` builds it and installs `wzdr` and `wzdr-app` side by side; then run `wzdr-app` (on Linux it needs Tauri's system libraries, see [`CONTRIBUTING.md`](CONTRIBUTING.md)).

## Current state (v0.4.0)

The four increments of the specification are built: board and merge queue, human-in-the-loop home page and requests, multi-project organisation with Claude Code / Hermes / `agy` adapters and `wzdr setup`, and settings/operations/docs/pull requests with versioned upgrades and backups.

**Verified on Linux** with the real harnesses (`claude-code`, `hermes`, `agy`): card execution, review, merge, steering a running session, resuming a stopped run, and upgrading across versions.

**Not yet verified or not built:**

- **macOS:** experimental, not verified on a Mac yet ([`docs/macos.md`](docs/macos.md) holds the checklist).
- **Pull requests on a real forge:** not verified end-to-end yet (measured by hand on one forge; the product path was tested against a stand-in).
- **Lead watch waking without a keystroke:** not verified with a person at the desktop application yet.
- **Agent network allowlist:** not built yet (network is all-or-nothing per role).
- **Installer bundle:** not built yet (build from this repository).

The tool has no final name yet: its command line is `wzdr`.

## Read next

| | |
|---|---|
| [`docs/html/index.html`](docs/html/index.html) | **the whole documentation as web pages**, English and French: open it from your clone, no server and no network needed |
| [`docs/guide/en/`](docs/guide/en/index.md), [`docs/guide/fr/`](docs/guide/fr/index.md) | **the guide**, its source (also in the app's « Docs » tab): install, concepts, every screen and command, settings, harnesses, security, extending, upgrading |
| [`docs/workflow.md`](docs/workflow.md) | card lifecycle, runs, requests, gestures, mentions |
| [`docs/cli.md`](docs/cli.md) | every command |
| [`docs/security.md`](docs/security.md) | what an agent sees, what the sandbox leaves open |
| [`docs/harnesses/`](docs/harnesses/README.md) | Claude Code, Hermes, and `agy` setup and logins |
| [`docs/upgrading.md`](docs/upgrading.md) | database, config, and skills upgrades, backups, and rollback |
| [`docs/architecture.md`](docs/architecture.md) | components and crates |
| [`docs/README.md`](docs/README.md) | full documentation map |

## Build and check

```sh
make check    # format, lints, tests, desktop shell, generated types, front
make build    # the page, then the release binary
make e2e      # end-to-end suites
```

What you need and the rules a change obeys: [`CONTRIBUTING.md`](CONTRIBUTING.md).

Licence: Apache-2.0 ([`LICENSE`](LICENSE)).
