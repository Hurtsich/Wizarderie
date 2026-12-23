# Documentation

## To use the tool

| You want to know | Page |
|---|---|
| how to start, and the first card | [`../README.md`](../README.md) |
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
| what a new version does to your database, configuration and skills | [`upgrading.md`](upgrading.md) |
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
| what an upgrade does | [`upgrading.md`](upgrading.md) | `crates/wzdr/tests/e2e_scenarios.rs` (scenario S9), `crates/wzdr/tests/e2e_human.rs` (S18), `crates/wzdr/tests/e2e_org.rs` (S28) |
| a choice | `decisions/<date>-<slug>.md` | review |

The rules for contributing are in [`../CONTRIBUTING.md`](../CONTRIBUTING.md), and what runs where in
[`architecture.md`](architecture.md), [`api.md`](api.md) and [`data-model.md`](data-model.md).

## The first increment

| | |
|---|---|
| [`plans/I1.md`](plans/I1.md) | its plan: the design, the cards, the nine scenarios its closing replays (§18) |
| [`plans/i1/measures.md`](plans/i1/measures.md) | what was run before the plan was written, and what could not be |
| [`plans/i1/acceptance.md`](plans/i1/acceptance.md) | what was run on a real harness at its closing |
| [`decisions/2026-12-11-open-points-of-i1.md`](decisions/2026-12-11-open-points-of-i1.md) | how its open points were settled |

## The second increment

| | |
|---|---|
| [`plans/I2.md`](plans/I2.md) | its plan: the human in the loop — the home page, requests with their page and form, gestures, mentions, day and night; §14 settles what the first increment left; the ten scenarios its closing replays (§18) |
| [`plans/i2/measures.md`](plans/i2/measures.md) | what was run before that plan was written |
| [`plans/i2/acceptance.md`](plans/i2/acceptance.md) | what was run at its closing: the ten scenarios clause by clause, what they showed, the two trials with a real harness and a real user |
| [`decisions/2026-12-12-requests-carry-their-form.md`](decisions/2026-12-12-requests-carry-their-form.md), [`decisions/2026-12-12-day-and-night.md`](decisions/2026-12-12-day-and-night.md) | how its two open points were settled |

## The third increment

| | |
|---|---|
| [`plans/I3.md`](plans/I3.md) | its plan: the organisation and the harnesses — projects as lanes of the board, a versioned specification, the Hermes and Antigravity adapters, the installation assistant, what a session is told; §14 settles what the second increment left; the ten scenarios its closing replays (§18) |
| [`plans/i3/measures.md`](plans/i3/measures.md) | what was run before that plan was written: the table of projects made again, and each of the two new harnesses started inside the sandbox |
| [`plans/i3/hermes.md`](plans/i3/hermes.md) | what was run on Hermes before its adapter was written (experiment X2): the four unknowns the measure had left, each settled, and what the plan did not have — a login run as a run is, a session paused by a turn that was cut, a gateway without a sandbox |
| [`plans/i3/agy.md`](plans/i3/agy.md) | what was run on `agy` before its adapter was written (experiment X3): a sign-in kept in a file and read in the sandbox, a whole session with its tool calls, a message of the board through a plug-in, a resume — and what the plan did not have: a tool's line at its start, a `result` that counts the whole conversation, a refused tool that looks like a success |
| [`plans/i3/acceptance.md`](plans/i3/acceptance.md) | what was run at its closing: the ten scenarios clause by clause and what they showed, the trials with the real harnesses, what waits for a person, and every point of the plan's §20 with where it was settled |
| [`plans/i3/network.md`](plans/i3/network.md) | what was run before any design of a list of hosts for an agent's network (experiment X4): three candidates under the sandbox, with the three harnesses, and one recommendation; its cards come after this increment |

## The fourth increment

| | |
|---|---|
| [`plans/I4.md`](plans/I4.md) | its plan: operations and documentation — the settings and the operations pages (harnesses, roles and models, incidents, consumption, a diagnostic, performance, the time line), the documentation tab, upgrades played from homes the real binaries of the earlier versions wrote, a pull request in place of a local merge; §14 settles what the third increment left; the twelve scenarios its closing replays (§18) |
| [`plans/i4/measures.md`](plans/i4/measures.md) | what was run before that plan was written: a board written by the binary of the first increment and met by the second's and the third's, a home kept as text, what each harness says of its quota, what the page's Markdown renderer draws, the plan's migrations put in and every test replayed |
| [`plans/i4/pull-request.md`](plans/i4/pull-request.md) | what was run on a real forge before building the pull request mode (experiment X5): the push, `gh`, the three ways of merging, the local main and the clean-up (finding a defect of today's merge), and the lines of §5, §11 and C57 it changed |
