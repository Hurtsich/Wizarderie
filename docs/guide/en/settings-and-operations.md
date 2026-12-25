# Settings and operations

This page describes the **Settings** tab, how open incidents work, and how consumption figures handle missing cost data. All operations views are computed live from the current board state and never write to the database.

```figure
ops-schema
```

## The Settings tab, page by page

Only `user` and `lead` can open **Settings** (agent tokens receive `403`). The lead can read every page; only `user` can save changes.

| Page | Path | What it shows |
|---|---|---|
| **General** | `/settings` | Dispatcher (`dispatcher.paused`, `dispatcher.max_runs`, `run.max_secs`, `merge.verify_max_secs`, `runs.keep_days`), review (`delegation`, `review.cross_harness`), interface (`ui.language`, `ui.theme`, `ui.location`), and `lead.project`. |
| **Harnesses** | `/settings/harnesses` | Each registered harness: probe availability and detail, version, adapter capabilities, network requirement, login command, active roles, quota windows, and a button to lift a suspension. |
| **Roles** | `/settings/roles` | Built-in and custom roles: duty, harness, model, effort, prompt, skills, `max_instances`, network, sandbox, and active toggle. Roles are disabled rather than deleted so past runs keep their name. |
| **Configuration** | `/settings/configuration` | Read-only view of `<home>/config.toml` as loaded at server startup (port, lead harness, sandbox mounts/env, harness programs and auth modes). Edit the file and restart (`wzdr stop` then `wzdr serve --detach`) to apply changes: while the file says something else than what the server read, this page, `wzdr doctor` and `wzdr setup` say so. |
| **Incidents** | `/settings/incidents` | Open incidents derived from the dispatcher's current state, plus recent failed counted runs from the last 7 days. |
| **Diagnostic** | `/settings/diagnostic` | Ordered health checks (`server`, `database`, `backup`, `dispatcher`, `sandbox`, `git`, `repo:<project>`, `harness:<id>`, `skills`, `lead`) with `ok`, `warning`, or `failing` status and the fix command when applicable. |
| **Consumption** | `/settings/consumption` | Token counts (input, output, cache read/write), cost, and quota windows by harness, role, and local day over 1, 7, or 30 days (grouped with today's fixed UTC offset; across a DST boundary, the cut stays at that offset). |
| **Performance** | `/settings/performance` | Count, median, 90th percentile, and maximum (in seconds) for cycle time, review wait, validation wait, merge wait, answer wait, runs, and merged cards per local day over 7, 30, or 90 days (grouped with today's fixed UTC offset; across a DST boundary, the cut stays at that offset). |
| **Time line** | `/settings/timeline` | Live-updating event journal, newest first, 100 events per page, filterable by kind (or family such as `run.`), card, project, or actor. |

The same operations data is available from the CLI via `wzdr ops harnesses`, `wzdr ops incidents`, `wzdr ops consumption`, `wzdr ops performance`, `wzdr ops diagnostic`, and `wzdr events`.

How a project merges is not on these pages but in the header of the project (**Merges**), or `wzdr project set <slug> --merge <local|pull_request>`; only `user` changes it, and not while a card waits for its pull request. A pull request needs a remote named `origin` and `gh` 2.45.0 or later, logged in: the one on the `PATH`, or the one that `[forge] program` of `config.toml` names.

```figure
ops-graph
```

## What an incident is

An incident is **not stored or dismissed** — it is open for as long as its underlying cause holds in the dispatcher:

- **Card waiting after failure** (`run_failed`) — a card stopped with `already_ran` after a failed run and needs human or lead action.
- **Rework cap reached** (`rework_cap`) — a card was sent back from review too many times (`rework_cap_reached`).
- **Project not ready** (`project_not_ready`) — a project's repository cannot be opened or lacks its main branch.
- **Harness unavailable or suspended** (`harness_unavailable`, `limit_reached`, `harness_suspended`) — a harness used by an active role failed its probe, hit a usage limit, or is suspended after consecutive errors. A harness no run was ever started on is not an incident: it is a step of the installation, on **Home**.
- **Sandbox unavailable** (`sandbox_unavailable`) — the sandbox self-test failed while an active role requires sandboxing. It closes by itself once the sandbox runs again: the engine looks for its program again at each launch attempt, with no restart.

Runs stopped by a person, by a freeze, or by server shutdown, and cards in `backlog` or waiting on a scheduled retry, are not incidents. When an incident is open, **Settings** displays a dot and **Incidents** shows the count.

## What « unknown » means in consumption

Not every harness reports a monetary cost per run (for example, `claude-code` reports cost while `hermes` and `agy` report tokens only). wzdr never substitutes `0` for a missing cost:

- When no run in a group reported a cost, the cost is shown as **unknown**.
- When some runs reported a cost and others did not, the sum is shown as **at least** that amount, along with the count of runs without cost.
- If the query hits the `50 000`-run cap, the page marks the result as `truncated`.

## Read next

- [Workflow reference](../../workflow.md#the-operations) — projection rules and dispatcher gates.
- [Harnesses](harnesses.md) — how each harness reports tokens, costs, and quota windows.
- [CLI reference](../../cli.md) — `wzdr ops diagnostic`, `wzdr ops consumption`, and `wzdr events` flags.
