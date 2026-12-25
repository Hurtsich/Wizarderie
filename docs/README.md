# Documentation

## To use the tool

| You want to know | Page |
|---|---|
| everything, as web pages read from the disk, without a network | [`html/index.html`](html/index.html) — made by `make docs`, never edited by hand |
| where each screen, command, setting and notion is explained | [`inventory.md`](inventory.md) |
| all of it, page after page, in English or in French — also the « Docs » tab of the application | [`guide/en/index.md`](guide/en/index.md), [`guide/fr/index.md`](guide/fr/index.md) |
| how to start, and the first card | [`../README.md`](../README.md), [`guide/en/first-steps.md`](guide/en/first-steps.md) |
| what each page of the settings and of the operations shows | [`guide/en/settings-and-operations.md`](guide/en/settings-and-operations.md); what each figure counts: [`workflow.md`](workflow.md) (« The operations ») |
| a pull request in place of the local merge | [`workflow.md`](workflow.md) (« A merge by pull request ») |
| who may do what on a card, how a run ends, why a card starts or does not | [`workflow.md`](workflow.md) |
| every command | [`cli.md`](cli.md) |
| where a card's final files go, and `wzdr deliver` | [`deliverables.md`](deliverables.md) |
| what waits for you, and how an agent asks: requests, gestures, mentions | [`workflow.md`](workflow.md) (« Requests », « Gestures », « Mentions », « The home page ») |
| what an agent sees, what the sandbox leaves open, what a request's form may hold | [`security.md`](security.md) |
| how Claude Code is logged in for the agents, and what a session is allowed | [`harnesses/claude-code.md`](harnesses/claude-code.md) |
| how Hermes is run for the agents: its home a card, its login, a message, a session cut | [`harnesses/hermes.md`](harnesses/hermes.md) |
| how `agy` is run for the agents: its sign-in kept in a file, its state, a refused tool, a command left running | [`harnesses/agy.md`](harnesses/agy.md) |
| what each harness's sandbox holds and what its credential is, side by side | [`security.md`](security.md) (« What each harness's sandbox holds, and its credential ») |
| a project, its lane, its specification, its repositories more | [`workflow.md`](workflow.md) (« Projects », « Several repositories », « The specification ») |
| the first run, and what the assistant asks | [`../README.md`](../README.md), `wzdr setup` in [`cli.md`](cli.md) |
| what a new version does to your database, configuration and skills; a backup, and the way back | [`upgrading.md`](upgrading.md) |
| what is not verified on a Mac, and how to verify it | [`macos.md`](macos.md) |

## To change it

A change updates the page that owns what it changes, in the same commit.

| Change | Page | Compared with the code by |
|---|---|---|
| a table, a column, an event kind | [`data-model.md`](data-model.md) | `crates/wzdr-store/tests/docs.rs` |
| a rule of `rules.rs`, a state, a cause | [`workflow.md`](workflow.md) | `crates/wzdr-core/tests/docs.rs` |
| a route | [`api.md`](api.md) | `crates/wzdr-server/tests/docs.rs` |
| a command or a flag | [`cli.md`](cli.md) | `crates/wzdr/tests/docs.rs` |
| the sandbox's view, a token, a residual risk | [`security.md`](security.md) | review |
| an adapter | `harnesses/<id>.md`; the trait and the inbox of a run in [`harnesses/README.md`](harnesses/README.md) | review |
| a crate's boundary, a process | [`architecture.md`](architecture.md) | review |
| the deliverables' layout or rules | [`deliverables.md`](deliverables.md) | review |
| what an upgrade does | [`upgrading.md`](upgrading.md) | `crates/wzdr/tests/e2e_upgrade.rs`, from the homes of the earlier versions; `crates/wzdr/tests/e2e_ops.rs` (scenarios S30 and S41) |
| what a user does with it | the guide's page, **in its two languages** (`guide/en/`, `guide/fr/`) | `crates/wzdr/tests/guide.rs`: the same headings and code blocks in both, every command on the binary, every link, and the [inventory](inventory.md) |
| a screen, a command, a settings page, a setting, a `config.toml` key, a notion | a row of [`inventory.md`](inventory.md), and the guide's page it names | `crates/wzdr/tests/guide.rs` |
| a screen of the application | `make build`, then `npm run screens` in `app/`, then `make docs`; look at each picture before committing it | a person ([decision](decisions/2026-12-25-the-documentation-as-pages.md)) |
| a page under `docs/` or a figure | `make docs`, and commit `docs/html/` | `make check` (`make docs-check`): stale pages, a page of the guide without its schema or its graph, a dead link ([decision](decisions/2026-12-25-the-documentation-as-pages.md)) |
| a choice | `decisions/<date>-<slug>.md` | review |

The rules for contributing are in [`../CONTRIBUTING.md`](../CONTRIBUTING.md), and what runs where in
[`architecture.md`](architecture.md), [`api.md`](api.md) and [`data-model.md`](data-model.md).

## How it was built

In increments, each on a written plan: the kernel (I1), the human in the loop (I2), the organisation and the
harnesses (I3), operations and documentation (I4). **The plans, their cards and their measures are not part of
this repository**: [`decisions/2026-12-22-the-plans-are-not-published.md`](decisions/2026-12-22-the-plans-are-not-published.md)
says how to read a line that cites one (« plan §10.4 », « M12 », « C17 »). What was settled on the way is here:

| Increment | How its open points were settled |
|---|---|
| I1 | [`decisions/2026-12-11-open-points-of-i1.md`](decisions/2026-12-11-open-points-of-i1.md) |
| I2 | [`decisions/2026-12-12-requests-carry-their-form.md`](decisions/2026-12-12-requests-carry-their-form.md), [`decisions/2026-12-12-day-and-night.md`](decisions/2026-12-12-day-and-night.md) |
| I3 | [`decisions/2026-12-17-open-points-of-i3.md`](decisions/2026-12-17-open-points-of-i3.md) |
| I4 | [`decisions/2026-12-18-open-points-of-i4.md`](decisions/2026-12-18-open-points-of-i4.md) |
