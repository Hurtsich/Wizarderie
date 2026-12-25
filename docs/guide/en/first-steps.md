# First steps

This page takes you from a machine without wzdr to a first card merged onto your main branch.

```figure
install-schema
```

## What you need

| Need | For |
|---|---|
| Rust, through `rustup` | building `wzdr` (the toolchain the repository pins is fetched on first use) |
| Node 24 or later, with npm | building the page |
| `git` | the worktrees and the merges |
| `bubblewrap` (`bwrap`), Linux | the sandbox of the agents |
| at least one harness CLI, with an account or a key | the agents: `claude-code`, `hermes` or `agy` ([versions](harnesses.md)) |

## Install

Clone the repository, then build from it:

```sh
git clone https://github.com/Hurtsich/Wizarderie.git
cd Wizarderie
make build
cargo install --path crates/wzdr --locked
```

The first builds the page, then the binary; the second puts `wzdr` on your `PATH` (`~/.cargo/bin`).

## Set up with `wzdr setup`

Run the assistant inside a git repository of yours, the one the agents will work on. It needs at least one commit, since a card's branch starts from your main branch.

```sh
wzdr setup
```

It starts the local server if none is running, then goes through six steps:

1. **Sandbox** — `bwrap` runs.
2. **Git** — `git` is there.
3. **Lead** — your interactive harness, written as `[lead] harness` in `config.toml`.
4. **Agents** — `wzdr harness login <id>`, a login of its own for the agents, apart from yours.
5. **Roles** — which harness each role uses; with two harnesses it offers to have one review the other.
6. **Project** — registers your repository, and asks for a commit name and e-mail when git has none.

```figure
setup-graph
```

When the sandbox does not run, the assistant stops at the first step, says why and what repairs it; run it again after the repair. It offers a free port when the usual one is taken, and offers to mount read-only the toolchains of your home folder (`~/.cargo/bin`…) that the sandbox would otherwise hide. If you gave the tool a home folder of its own, run the `export WZDR_HOME=…` it prints first.

To look without changing anything:

```sh
wzdr setup --status
```

Without questions, `--yes` takes the defaults; it logs in only the harnesses named by `--agents`.

## Open the application

```sh
wzdr open
```

It opens the page in your browser, signed in; no token is ever in the address. The desktop application, which adds the lead's terminal, is built from the clone with `make app`, then started as `wzdr-app` (on Linux it needs Tauri's system libraries, listed in the repository's CONTRIBUTING).

The pictures of this guide show a demonstration project: your own cards will differ.

![The Home page: what waits for you](../../html/images/en/home.webp)

## Your first card

From the folder of your repository:

```sh
wzdr card create "Say hello" \
  -d "Add hello.txt with a greeting." \
  --assignee worker --status todo
wzdr board
wzdr why 1
```

```figure
install-graph
```

The dispatcher claims the card, moves it to `in_progress`, creates `.worktrees/card-1` on branch `card/1` and starts a `worker` run in the sandbox. The agent commits and hands the card to `review`, where a `review` role reads it. `wzdr run log 1` shows what a run said.

## Validate

![The card panel: reason, changes, validation, runs](../../html/images/en/card.webp)

When the reviewer approves, the card stays in `review`, marked approved. Read the changes in the card's panel, then validate there or with:

```sh
wzdr card move 1 done
```

The merge queue rebases `card/1` onto your main branch, runs your check command if you set one (`wzdr project set <slug> --verify "make test"`), moves the branch forward and cleans up. `hello.txt` is now in your repository.

```sh
wzdr board
wzdr stop
```

## Read next

- [Concepts](concepts.md) — what you just saw, named.
- [When it needs you](asking-you.md) — what to do when an agent asks.
- [Commands](commands.md) — every command.
