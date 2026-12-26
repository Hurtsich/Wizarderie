# Data model

The board is one SQLite database, `<home>/wzdr.db`, in WAL mode. Only `wzdr-store` opens it. The schema is
[`crates/wzdr-store/migrations/`](../crates/wzdr-store/migrations/), applied in order from
[`0001_kernel.sql`](../crates/wzdr-store/migrations/0001_kernel.sql).

## Conventions

- Timestamps are integers: Unix milliseconds, UTC.
- Enumerations are text in snake_case, spelled as in the API, guarded by a `CHECK`.
- Lists and small objects are text holding JSON.
- An **actor label** names who did something: `user`, `lead`, `system`, or `<role>-<instance>` for an agent
  (`worker-2`). The run that did it is beside it (`run_id`) when there is one.
- Nothing is deleted: a card is archived, a role is deactivated, a request is withdrawn.

## Tables

Each change is one write transaction: the rule of `wzdr_core::rules`, the write, the event. A read uses a
read-only connection and sees one state of the database.

### `projects`

A git repository the cards are about — an app, a lane of the board: `slug` (a-z, 0-9, `-`; it names the
project's folder and never changes: it is made of the name when the project is registered, an accented Latin letter
written plain, `é` as `e`, `œ` as `oe`, and `project` when no letter or digit is left), `name`, `repo` (`UNIQUE`: a repository is one project's), `main_branch`,
`verify_cmd` (the merge queue's check; NULL: none), `created_at`, `archived_at`, and, from migration 5,
`description` (one line, 200 characters at most; empty by default), `status` (`scoping`, `active`, `done`;
`active` by default; the dispatcher never reads it) and `spec_version` (the current version of the
specification, 0 for none; set by `Store::save_spec`) and, from migration 9, `merge_mode` (`local`, the default,
or `pull_request`).

### `project_links`

`from_id`, `to_id`, `created_by`, `created_at`; the key is `(from_id, to_id)`, and a project never links to
itself. A row says « `from` builds on `to` »: `Project::builds_on` lists the slugs a project builds on and
`Project::used_by` those that build on it — the second is never stored, both are filled at each read.

### `project_repos`

A repository more of a project, for an app made of several services (migration 7): `project_id`, `name`
(unique in its project; a-z, 0-9 and `-`, 40 characters at most — what a card says after `--repo`), `path`
(`UNIQUE`; the absolute path of the repository's main checkout, resolved as `projects.repo` is),
`main_branch`, `verify_cmd` (NULL: none), `created_at`. The project's own repository stays in `projects`.
**A repository is one project's, whichever table holds it**: the store looks in both in its transaction and
answers the sentence that names the holder; two triggers (`project_repos_one_owner`, `projects_one_owner`)
are a net behind it, and never the first to speak. At most 16 a project. A name and a path never change.

### `project_specs`

Every version of a project's specification, whole (migration 6): `project_id`, `version` (from 1), `text`
(Markdown, its end trimmed), `note` (one line, may be empty), `author` (`user` or `lead`), `created_at`; the
key is `(project_id, version)`. The current text is the row whose `version` is `projects.spec_version`: no
text is kept twice. A project with no row reads as version 0, empty, at its creation instant. Nothing is
updated or deleted: a restoration is a new version on top (`docs/workflow.md`, « The specification »).

### `roles`

`name`, `duty` (`work` / `review`), `harness`, `model`, `effort`, `prompt`, `skills`, `max_instances`,
`network` (`host` / `none`), `sandbox` (`enforced` / `off`), `builtin`, `active`, `updated_at`.

Seeded: `worker` (work, 2 instances), `researcher` (work, 1), `qc` (review, 2), all on `claude-code`, with an
empty prompt.

### `cards`

| Columns | |
|---|---|
| `id`, `project_id`, `parent_id` | the parent is of the same project; the chain of parents has no cycle |
| `title`, `description`, `status`, `position`, `priority` | a new card goes 1024 under the last of its column |
| `assignee`, `reviewer` | a role, `user` or `lead` |
| `review_state`, `reviewed_by`, `reviewed_harness`, `approved_sha` | the verdict in force, and the commit that was read |
| `validated_by`, `validated_at`, `validated_sha`, `delegated` | the validation, and the commit the merge accepts |
| `returned_cause` | why the merge queue sent the card back; cleared by the next validation |
| `frozen_at`, `frozen_by`, `frozen_reason`, `frozen_until_cards`, `frozen_until_request` | the freeze |
| `proposal` | `open`, `accepted` or `dismissed`; NULL: not a proposal |
| `gesture_for` | the card that asked this one as a [gesture](workflow.md#gestures); NULL: an ordinary card |
| `repo_id` | the card's repository when it is one more of its project (`project_repos`); NULL: the project's own — every card of a project of one repository. `Card::repo` is its name |
| `entry_seq`, `entered_at` | one more each time the card asks for a run again |
| `rework_rounds` | « changes » and returns since the last relaunch |
| `merged_sha`, `merged_at` | the integration branch after the merge; empty when there was nothing to merge. NULL again once the card is reopened |
| `pull_request` | the address of the pull request the card waits for, or was merged by; NULL: none. Taken off when the card is reopened or the pull request is closed |
| `created_by`, `created_at`, `updated_at`, `archived_at` | |

A freeze with `until_cards` and/or `until_request` lifts inside the mutation that meets the last of them
(`mark_merged`, `answer`, `withdraw`); one with neither lifts by hand, or when the user validates the card.

### `comments`

`card_id`, `author` (actor label), `run_id`, `body`, `created_at`.

### `requests`

What somebody waits for from the user: `card_id`, `kind` (`decision` / `trial` / `validation`), `text` (the
question, one line), `form` (JSON, a `RequestForm`: `context`, `options`, `why`, `steps`, `criteria`, `fields`,
`links`; every part may be empty), `asked_by`, `run_id`, `asked_at`, `answer` (JSON, `{choice, values, text}`:
the id of an option, `none` or a verdict; the fields' values keyed by field id; words), `answered_by`,
`answered_at`, `withdrawn_at`, `applied_by`, `applied_at`, `applied_note` (who said what was done with the
answer). Open: neither answered nor withdrawn; to apply: answered, not withdrawn, not applied. Migration 3
(`0003_requests.sql`) gave I1's `options` labels the ids `o1`, `o2`… and turned an answer's positions into a
`choice`; what was answered before it is marked applied by `system`.

### `mentions`

A comment that names the user, until the user has read it: `comment_id`, `card_id`, `created_at`,
`read_at` (NULL: unread). Only a mention of the user is a row, because only it has a state; a mention of
the lead is a notice of its digest, read from the journal. Migration 4 (`0004_home.sql`).

### `notes`

The user's notepad: `text`, `created_by` (`user` or `lead`), `created_at`, `card_id` (the card it became),
`closed_at` (when it became a card or was discarded; NULL: open). A note's text is in no event: the events of
a note carry its id.

### `runs`

One row per run: `card_id`, `kind` (`work` / `review` / `merge`), `role`, `instance`, `harness` (all three
NULL for a merge), `entry_seq` (the entry of the card it answers), `session`, `resumed_from`, `sandboxed`,
`trial`, `started_at`, `ended_at`, `outcome`, `cause`, `note`, `reset_at`, `head_sha`, `input_tokens`,
`output_tokens`, `cache_read_tokens`, `cache_write_tokens`, `cost_usd`, and, from migration 10, `verify`
(JSON, NULL unless the project's check failed this run: `{command, exit_code, output}` — the command as
the project asked for it, the code it ended with (NULL when a signal killed it), and the end of what it
said; the note holds the same as lines, for a reader of the command line and the agent that gets the card
back, and a page says the facts in its own language).

Two unique indexes are the locks of the system: one active run for a card, one for an instance of a role.

### `quota_windows`

The last reading of each quota window a harness tells of (migration 8): `harness`, `name` (the harness's own,
the key is `(harness, name)`), `label`, `used` (the share used, 0 to 1; NULL: not told), `reset_at`, `status`,
`source` (`stream`, the output of a run, or `status`, a status command), `read_at`. A row is replaced when a
reading is kept: the first of its window, another `status`, another `reset_at`, or `used` given on one side
only or moved by a point (0.01). It is the one thing an operations page reads that is kept for it: every
other figure is computed from the runs, the events and the machine.

### `tokens`

`hash` (SHA-256 of the token, which is never stored), `kind` (`user` / `lead` / `run`), `run_id`,
`created_at`, `revoked_at`. A run's token is issued by its claim and revoked by its end; a merge has none.

### `settings`

`key`, `value`, `updated_by`, `updated_at`. Seeded: `delegation` = `on`, `review.cross_harness` = `prefer`,
`dispatcher.max_runs` = `3`, `dispatcher.paused` = `off`, `run.max_secs` = `10800`,
`merge.verify_max_secs` = `3600`, `runs.keep_days` = `30`; `lead.project`, `ui.language`, `ui.theme` and
`ui.location` have no row until they are set. `ui.language` is the language of the page, `en` or `fr`; empty
or unset, the system's. `ui.theme` is `auto`, `light` or `dark` (empty: `auto`); `ui.location` is
`<latitude>,<longitude>` in degrees, north and east positive, latitude within ±90 and longitude within ±180
(empty: no place is assumed, the sun's hours are 07:00 and 19:00). Only the user changes a setting.

A row `harness.resumed.<id>` is not a setting: it holds the instant a harness's suspension was lifted by hand.

### `lead`

One row: `harness`, `session`, `cursor` (the last event the lead was told about, never backwards),
`updated_at`.

### `deliverables`

One row per file delivered ([Deliverables](deliverables.md)): `project_id`, `domain`, `element`, `file` (its
name, without a separator), `card_id`, `run_id` (NULL: the user or the lead), `what`, `delivered_by` (actor
label), `delivered_at`, `replaced_at`. The rows with `replaced_at` NULL are the current files: one per name
in an element.

### `events`

The journal: `id`, `at`, `actor` (actor label), `run_id`, `kind`, `project_id`, `card_id`, `data` (JSON).

### `schema_migrations`

`version`, `name`, `checksum` (SHA-256 of the file applied), `applied_at`.

## Events

Append-only, written inside the transaction of the change it describes and by nothing else; subscribers get
each one after the commit, in the journal's order. A refused call writes none.

A mutation writes one event, named for what was done: a validation is `card.validated` and not also a
`card.moved`, a verdict is `card.reviewed` even when it moves the card and carries a comment, a return by
the merge queue is `card.returned`. What a mutation does to something else has its own event: a thaw
(`card.unfrozen`), the freeze asked with a request (`card.frozen`), the card a claim puts in progress
(`card.moved`), a run without a sandbox (`run.unsandboxed`), a merged card's worktree left in place
(`card.worktree_kept`, an archived card's too). `take` writes `card.updated` for the assignee
and `card.moved` for the column.

| Kind | Data |
|---|---|
| `server.started` | `{version, schema}` |
| `server.recovered` | `{runs}` — runs found open at start and closed |
| `skills.synced` | `{written, replaced, kept}` |
| `project.created` | `{slug, name}` |
| `project.updated` | `{<field>: {from, to}}`; `description` and `status` are fields too |
| `project.archived` | `{slug}` |
| `project.unarchived` | `{slug}` |
| `project.linked` | `{slug, to}` |
| `project.unlinked` | `{slug, to}` |
| `project.spec_revised` | `{slug, version, note}` — never the text |
| `project.repo_added` | `{slug, name}` |
| `project.repo_updated` | `{slug, name, <field>: {from, to}}` for `main_branch` and `verify_cmd` |
| `project.repo_removed` | `{slug, name}` |
| `role.saved` | `{name, changes: {<field>: {from, to}}, created}` |
| `setting.changed` | `{key, from, to}` |
| `card.created` | `{title, status, proposal}`; a gesture adds `gesture_for` (the asking card) |
| `card.updated` | `{<field>: {from, to}}`; `description: {changed: true}`; `repo: {from, to}` holds names, `null` for the project's own |
| `card.moved` | `{from, to, by_claim}` — `by_claim` when the claim of a run put the card in progress |
| `card.validated` | `{from, sha, delegated, warning}` |
| `card.reopened` | `{to, was_validated_by}` |
| `card.reviewed` | `{verdict, sha, harness}`; `mentions` as `card.commented` when the verdict's comment names somebody |
| `card.returned` | `{cause, run}` |
| `card.frozen` | `{reason, until_cards, until_request, replaced, joined}` |
| `card.unfrozen` | `{auto, how}` — `how`: `hand`, `validated`, `cards`, `request`, `cards_and_request` |
| `card.relaunched` | `{entry_seq}` |
| `card.merged` | `{sha, files, base}` — `base`: where the main branch was before it, none for a merge recorded by an earlier version. `GET /api/cards/{id}/changes` reads `base..sha` once the card's own branch is gone |
| `card.pull_request_opened` | `{url}` |
| `card.pull_request_closed` | `{url}` — followed by `card.returned` |
| `card.worktree_kept` | `{run}` — once for a merge; `{archived: true}` — once for an archiving: see [Workflow](workflow.md), « What a merge removes » |
| `card.cleanup_failed` | `{error}` — once for a merge or an archiving: see [Workflow](workflow.md), « What a merge removes » |
| `card.archived` | `{}` |
| `card.commented` | `{comment_id}`; `mentions: ["user" \| "lead", …]` when the comment names somebody |
| `proposal.accepted` | `{note}` |
| `proposal.dismissed` | `{note}` |
| `request.asked` | `{id, kind, text}` |
| `request.answered` | `{id, answer}` |
| `request.withdrawn` | `{id}` |
| `request.applied` | `{id, note}` |
| `run.started` | `{run, kind, role, instance, harness, entry_seq, resumed_from, sandboxed, trial}` |
| `run.session` | `{run, session}` |
| `run.unsandboxed` | `{run, role}` |
| `run.message` | `{run, comment_id, delivered, delivery}` — `delivery` is `written`, `queued` or `none` (§ « A message to a run » of [Workflow](workflow.md)); `delivered` is true for `written` alone. The note a run's end writes for a line nobody took holds `{comment_id: null, delivered: false}` and no `delivery` |
| `run.nudged` | `{run}` |
| `run.ended` | `{run, kind, outcome, cause, note, reset_at}` |
| `harness.resumed` | `{harness}` |
| `harness.quota` | `{harness, name, used, reset_at, status, source}` — a quota reading is kept; the system's event, no card |
| `deliverable.delivered` | `{id, domain, element, file, replaced}` — `replaced`: the id of the row it replaced, or `null` |
| `lead.session` | `{harness, session}` |
| `mention.read` | `{count}` — only when something was read |
| `note.added` | `{id}` |
| `note.promoted` | `{id, card}` — the card's own `card.created` is journaled too |
| `note.discarded` | `{id}` |

Reads, the lead's cursor, the tokens and the usage counters are not journaled.

## Migrations

Files `crates/wzdr-store/migrations/NNNN_<name>.sql`, embedded in the binary, numbered without a gap. A
merged file is never edited: a change of schema is a new file. At start the store refuses a database whose
applied migration differs from the embedded file, or one at a version it does not know. Before migrating a
database that holds a schema, it writes `<home>/backups/wzdr-before-<NNNN>-<timestamp>.db`, then applies each
pending file in a transaction of its own.
