# First steps

This page walks you from a built `wzdr` binary to your first card merged onto `main`. It uses `wzdr setup` to prepare the home folder and walks through creating, reviewing, and validating a card.

## Before you start

You need `git`, Node 24 or later (to build the application), and on Linux `bubblewrap` (`bwrap`) for the sandbox. Make sure `wzdr` is on your `PATH`, or call the built binary directly.

## Setting up with `wzdr setup`

Run the setup assistant inside a git repository you want to register as a project:

```sh
wzdr setup
```

`wzdr setup` starts the local server on `127.0.0.1` if none is running on this home, then walks through six steps in order:

1. **Sandbox** — verifies that `bwrap` runs (or checks that no active role requires a sandbox).
2. **Git** — verifies that `git` is available.
3. **Lead** — picks your interactive harness and writes `[lead] harness` in `config.toml` (restarting the server if needed).
4. **Agents** — runs `wzdr harness login <id>` for at least one harness dedicated to headless agents.
5. **Roles** — assigns harnesses to active work and review roles, and sets `review.cross_harness` to `require` when two harnesses are available.
6. **Project** — registers the current git repository (or another path you give), and asks for a commit name and e-mail when git has none for it.

When the sandbox does not run, the assistant stops at the first step: it says why and what repairs it (the package, a kernel setting; `sandbox-exec` on macOS), and proposes nothing else. Run `wzdr setup` again after the repair: it takes up there.

It also tells you when the port is already taken by another server and proposes a free one, and offers to mount read-only the toolchains it finds in your home folder (`~/.cargo/bin`, for example), which the sandbox would otherwise hide from the agents. It ends on the address of the page and offers to open it, signed in. If you gave the tool a home folder of its own, run the `export WZDR_HOME=…` it prints before any other command in that terminal.

To inspect the six steps without changing anything, run:

```sh
wzdr setup --status
```

For non-interactive setup using defaults, pass `--yes` with `--lead` and `--agents` (or configure roles by hand after `wzdr serve --detach` and `wzdr init`).

## Opening the application

Open the page in your browser, already signed in (no token is ever in an address):

```sh
wzdr open
```

The desktop application — the same page, with the lead's terminal integrated — has no installer yet: build it from a clone of the repository, with Node and, on Linux, Tauri's system libraries (see the repository's CONTRIBUTING). `make app` installs `wzdr` and the application `wzdr-app` beside it; then start it:

```sh
make app       # in the clone, once, and again after an update
wzdr-app
```

The application opens on **Home**, which shows what waits for you (open requests, cards to validate, cards to review, gestures, and unread mentions). The **Board** tab shows your project's lane and the five columns.

## Creating and running a card

From your repository folder, create a card in `todo` assigned to `worker`:

```sh
wzdr card create "Say hello" -d "Add hello.txt with a greeting." --assignee worker --status todo
```

Check the board and why a card is running or waiting:

```sh
wzdr board
wzdr why 1
```

The dispatcher claims the card, moves it to `in_progress`, creates `.worktrees/card-1` on branch `card/1`, and starts a `worker` run inside a sandbox. When the agent finishes, it commits its changes and moves the card to `review`.

## Review and validation

In `review`, the dispatcher launches a `review` role (from another harness when `review.cross_harness` is `require` or `prefer` with a second harness available). If the reviewer approves, the card stays in `review` marked `approved`.

Validate the card (in the UI or from the command line) to move it to `done`:

```sh
wzdr card move 1 done
```

When `delegation` is enabled, the lead can validate approved cards in your place once the branch has not moved since approval.

Once in `done`, the merge queue rebases `card/1` onto `main`, runs the project's verify command in a sandbox, fast-forwards `main`, and cleans up the worktree and branch. Check the final state and stop the server when done:

```sh
wzdr board
wzdr stop
```

## Read next

- [Concepts](concepts.md) — how columns, freezes, requests, gestures, and the merge queue work.
- [Harnesses](harnesses.md) — logging in and comparing Claude Code, Hermes, and `agy`.
- [CLI reference](../../cli.md) — every `wzdr` command and flag.
