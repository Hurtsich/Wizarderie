# Extending wzdr

This page shows how to add a role or a skill on your own board, and where to contribute a new harness adapter or application page in the repository.

```figure
extending-schema
```

## A role of your own

Roles live in the database and can be created or edited from **Settings -> Roles** or with `wzdr role set`. A new role needs `--duty` (`work` or `review`) and `--harness`:

```sh
wzdr role set reviewer-fast --duty review --harness agy --max-instances 1
```

You can also set `--model`, `--effort`, `--prompt`, `--skill` (repeatable), `--network` (`host` or `none`), and `--sandbox` (`enforced` or `off`). Note that a role without network access cannot use a harness whose adapter declares `needs_network: true`.

To stop launching a role without losing history on past runs, disable it:

```sh
wzdr role disable reviewer-fast
```

```figure
extending-graph
```

## A skill of your own

Embedded skills are copied into `<home>/skills/<name>/SKILL.md` on server startup. To add your own skill, create a folder under `<home>/skills/<name>/SKILL.md` with the four-key YAML front-matter described in [skills/README.md](../../../skills/README.md):

```yaml
---
name: my-skill
description: One-line summary of when and why to use this skill.
read: always
duty: work
---
```

- `read` is `always` (included in the prompt of every matching run) or `when <case>` (listed so the agent reads it on demand).
- `duty` is `work`, `review`, or `any`.

Upgrades never overwrite or delete custom skills. Size limits (`8 000` bytes per file, `12 000` bytes total for `read: always` skills of one duty) are checked by:

```sh
wzdr skills
```

## Where a new harness or a new page would go

Adding a new harness adapter or a new page to the application is a code change in the repository:

- **New harness adapter** — implement `wzdr_harness::Harness` in `crates/wzdr-harness/src/<id>.rs`, register it in `HarnessSet::standard`, add offline fixture tests under `crates/wzdr-harness/tests/`, and document it in `docs/harnesses/<id>.md` ([Harness adapters](../../harnesses/README.md)).
- **New application page** — add the route and view under `app/src/`, keep API types generated from `openapi.json` via `make types`, and add translations to both `app/src/i18n/en.json` and `app/src/i18n/fr.json`.

Before contributing code, read [CONTRIBUTING.md](../../../CONTRIBUTING.md) for the crate boundaries, test gates (`make check`, `make build`, `make e2e`), and documentation rules.

## Read next

- [Harnesses](harnesses.md) — how the existing adapters work side by side.
- [Harness adapters reference](../../harnesses/README.md) — the `Harness` trait methods and steer inbox protocol.
- [CONTRIBUTING.md](../../../CONTRIBUTING.md) — repository rules and quality gates.
