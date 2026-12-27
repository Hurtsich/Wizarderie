# API

All routes live under `/api`, take and return JSON (`GET /api/stream` returns `text/event-stream`),
and return errors as `{"error": {"status": <u16>, "code": "<code_name>", "message": "<sentence>"}}`.

The `message` is English, unless the request carries `Accept-Language: fr` (the page sends its language, the
command line sends `WZDR_LANG`): then the refusals the catalogue `wzdr_core::refusals` knows are written in
French — every refusal of `rules.rs` and the most common ones of the door and of the lookups. A sentence it
does not know stays English; `status` and `code` never change. Agents send no language and read English.

## Authentication and origins

- Every route under `/api` except `GET /api/health` and `POST /api/session` (a one-time code or a typed
  token is what it takes) needs a credential: `Authorization: Bearer <token>`, or the two halves of the
  session a browser page is given by `POST /api/session` — its `HttpOnly` cookie **and** the header
  `Wzdr-Proof: <proof>`. Missing, unknown, revoked, or one half without the other: 401 `unauthorized`.
- All requests (including `GET /api/health` and the embedded web UI) must carry an allowed `Host`
  and, when present, an allowed `Origin` (403 `forbidden` otherwise). See
  [Security](security.md#tokens-and-origins).
- The page's files are served at `127.0.0.1:<port>` alone: under `localhost:<port>` they answer `307` to the same
  path there. They refuse to be shown in a frame. The API answers at both names.

## Live stream

`GET /api/stream` (with optional `?after=<id>`) replays all journal events with `id > after` in ascending `id` order,
then streams newly committed events with SSE `id:` set to the event id and `data:` set to the
serialized `Event` JSON. On reconnect, the `Last-Event-ID` header takes precedence over `?after=`.
After the last event of a burst — the replay as well as a live event — the stream sends comment lines
(`:`), each in a write of its own: 20 ms, 100 ms, 500 ms and 2.5 s after that event, then one every
15 seconds while idle (the keep-alive). A client ignores them; a WebKit page needs them to receive
the end of the event ([decision](decisions/2026-12-11-sse-trailing-comments.md)).

## Routes

Who: `U` user (`Actor::Human`), `L` lead (`Actor::Lead`), `A` agent (on its own card / own run
unless noted), `—` none.

| Route | Who | Request / Query | Response / Notes |
|---|---|---|---|
| `GET /api/health` | — | — | `{version, schema, started_at}` |
| `GET /api/whoami` | U L A | — | `Actor` |
| `POST /api/session/codes` | U | — | `SessionCode` `{code, expires_in_secs}`: ten letters and digits that stand for the caller's token, good once and for two minutes, held in the server's memory only (at most eight wait at once); `Cache-Control: no-store` |
| `POST /api/session` | — (a code or a token is the proof) | `{code}` (case, spaces and dashes ignored) or `{token}` (typed by hand), one of the two | `SignedIn` `{proof}`, the page's half of its session, to be sent as `Wzdr-Proof`, and `Set-Cookie: wzdr_session_<port>=<secret>; HttpOnly; SameSite=Strict; Path=/` (no `Domain`, no `Max-Age`), the other half; no token in either. The session the request came with, both halves, is closed; 400 when neither or both are given, 401 for a code that is unknown, used or expired, or a token that is unknown or revoked. `Cache-Control: no-store` |
| `DELETE /api/session` | U L A | — | `204`, the cookie cleared (`Max-Age=0`): the session of the request ends here and every stream it holds stops, so every tab that shares it is signed out together. With `Authorization: Bearer` there is no session to end |
| `GET /api/events` | U L A | `?after=<id>&limit=<n>`, or `?tail=<n>`, or a filter: `?before=<id>&kind=<k>&card=<id>&project=<slug>&actor=<a>&limit=<n>` | `[Event]`, ascending by id; `tail`: the last n (at most 1000), not with `after` (400). With **any** of the five filters the journal is read backwards, **newest first**, `limit` at most (default 200, at most 1000): `kind` is a kind or a family written with its dot (`run.`), `before` the page before an event, `project` a slug (404 when no project has it); a filter beside `after` or `tail` is a 400, « two ways to read the journal: give one ». With none of the five, the answers above are unchanged |
| `GET /api/events/families` | U L A | — | `[string]`: distinct event families present in the entire journal, each written with its dot (`run.`), sorted |
| `GET /api/stream` | U L A | `?after=<id>` | SSE `Event` stream; comments trail each burst, then a 15 s keep-alive |
| `GET /api/projects` | U L A | — | `[Project]` |
| `POST /api/projects` | U | `NewProject` | `Project` (201); `repo` is resolved (links followed, no `..`, no trailing separator): 400 when it is not absolute or names no folder — **after** the actor is judged, so 403 for anyone else whatever the path —, 409 naming the project that holds it |
| `GET /api/projects/{slug}` | U L A | — | `Project` |
| `PATCH /api/projects/{slug}` | U; L for `description` and for `status` between `scoping` and `active` | `ProjectPatch` | `Project`; 404 on an unknown slug whoever asks. `merge_mode` (`local`, `pull_request`) is the user's, 409 while a card of the project waits for its pull request ([the merge queue](workflow.md#a-merge-by-pull-request)) |
| `POST /api/projects/{slug}/archive` | U | — | `Project`; 409 while a card of it is open, with the count |
| `POST /api/projects/{slug}/unarchive` | U | — | `Project` |
| `PUT /api/projects/{slug}/links/{to}` | U L | — | `Project`: `slug` builds on `to` (400 to itself or in a cycle or past 16 links, 409 twice or on an archived end) |
| `DELETE /api/projects/{slug}/links/{to}` | U L | — | `Project` |
| `GET /api/projects/{slug}/spec` | U L A | — | `Spec`: the current version; version 0, empty, when the project has none |
| `PUT /api/projects/{slug}/spec` | U L | `NewSpec` `{text, base_version, note?}` | `Spec`, the version saved on top of the current one; **409** when `base_version` is not the current version (the sentence holds both numbers) or the project is archived; 400 over 200 000 characters or on a note of several lines or over 300 characters; a text equal to the current one (its end trimmed) writes nothing and answers the current `Spec` |
| `GET /api/projects/{slug}/spec/versions` | U L A | — | `[SpecVersion]` `{version, note, author, created_at}`, newest first — never a text |
| `GET /api/projects/{slug}/spec/versions/{version}` | U L A | — | `Spec`; 404 on a version the project never had |
| `GET /api/projects/{slug}/repos` | U L A | — | `[Repository]` `{name, path, main_branch, verify_cmd}`: the repositories more, by name |
| `POST /api/projects/{slug}/repos` | U | `NewRepository` `{path, name?, main_branch?, verify_cmd?}` | `Repository` (201). The route judges the actor first (403 for anyone else, whatever the path and the project), then resolves `path` as a project's is (400 when it is not absolute or names no folder, also for a slug no project has); the store then answers 404 for an unknown slug, 409 for an archived project, 400 for a name that is not a-z, 0-9 and `-` or is over 40 characters or a seventeenth repository, 409 for a name in use and for a path that is already a repository — of any project, own or more — naming its holder. A name left out is the folder's, made lower-case, accented Latin letters written plain, with `-` between words |
| `PATCH /api/projects/{slug}/repos/{name}` | U | `RepositoryPatch` `{main_branch?, verify_cmd?}` | `Repository`; an empty `verify_cmd` clears it; 404 for a name the project does not have. Its name and path never change |
| `DELETE /api/projects/{slug}/repos/{name}` | U | — | `[Repository]`, those left; 409 while a card of any state names it, with the count |
| `GET /api/roles` | U L A | — | `[Role]` |
| `PUT /api/roles/{name}` | U | `SaveRoleBody` | `Role` (`active` is a field) |
| `GET /api/settings` | U L A | — | `Settings` |
| `PUT /api/settings/{key}` | U | `{value}` | `Settings` |
| `GET /api/cards` | U L A | `?project=&status=&archived=&holder=` | `[CardListed]` — a `Card` plus `stopped`, which says the card's entry had its run and it was stopped: nothing starts on its own again (`holder`: assigned to, or reviewed by, that name) |
| `POST /api/cards` | U L A | `CreateCardBody` | `Card` (201; `A`: proposals only). `repo` names a repository more of the project; left out, the parent's, else the project's own (`""`: its own); a name the project does not have is 400 and lists the ones it has |
| `GET /api/cards/{id}` | U L A | — | `Card` flattened + `{running, comment_count, sub_cards}` |
| `PATCH /api/cards/{id}` | U L | `CardPatch` | `Card`; `repo` (`""`: the project's own) moves a card that has not run: 409 once it has had a run of any kind, 400 on a name the project does not have |
| `POST /api/cards/{id}/move` | U L A | `{to, position?}` | `Card` (validation and reopening included); an agent handing over a worktree with uncommitted files is refused (409, the files named) |
| `POST /api/cards/{id}/take` | U L | — | `Card` (assign to self and move to `in_progress`) |
| `POST /api/cards/{id}/review` | U L A | `{verdict, comment?}` | `Card` (`A`: review run on own card) |
| `POST /api/cards/{id}/freeze` | U L A | `{reason, until_cards?, until_request?}` | `Card` |
| `POST /api/cards/{id}/unfreeze` | U L A | — | `Card` |
| `POST /api/cards/{id}/relaunch` | U L | — | `Card` |
| `POST /api/cards/{id}/archive` | U L | — | `Card` (`L`: not `done` cards) |
| `POST /api/cards/{id}/proposal` | U L | `{accept, note?}` | `Card` |
| `GET /api/cards/{id}/comments` | U L A | — | `[Comment]`, oldest first |
| `POST /api/cards/{id}/comments` | U L A | `{body}` | `Comment` (201) |
| `GET /api/cards/{id}/why` | U L A | — | `{why, sentence}` |
| `GET /api/cards/{id}/runs` | U L A | — | `[Run]`, newest first |
| `GET /api/cards/{id}/changes` | U L | — | `CardChanges`, tagged by `state`: `branch` (what `card/<id>` holds more than the main branch had when it left it) and `merged` (what the main branch took; `last_only`: the merge was recorded without its starting point and only its last commit is told) hold a `ChangeSet` `{base, head, commits, commit_count, files, file_count, added, removed}` — at most 50 commits and 300 files, the counts say how many there are; `none` (the card never had a branch), `nothing` (done with nothing to merge), `gone` (`branch`: it is not there any more) and `unreadable` (`detail`: git's own words) are answers, never an error. What is not committed is not told |
| `GET /api/cards/{id}/changes/file` | U L | `?path=&from=` (`from`: a renamed file's old path) | `FileLines` of one file between the two commits of `changes`, tagged by `state`: `lines` `{hunks: [{old_start, new_start, heading, lines}], cut}` — each line starts with `+`, `-`, a space or `\`; `cut` past 10 000 lines, and a line stops at 1 000 characters —, `binary`, `no_line` (a name, a mode, an empty file), `absent` (this file does not change). `path` is a name in git's trees, read as it is, never a path of the disk |
| `GET /api/cards/{id}/requests` | U L A | — | `[Request]`, oldest first |
| `POST /api/cards/{id}/requests` | U L A | `NewRequest`: `{kind, text, form?, freeze?}` | `Request` (201); a form with problems is one 400 naming all of them |
| `POST /api/cards/{id}/gestures` | U L A | `NewGesture`: `{title, description, freeze?}` | `Card` (201; the gesture; `A`: from its own card) |
| `GET /api/requests` | U L A | `?open=` | `[Request]`, oldest first |
| `GET /api/requests/{id}` | U L A | — | `RequestShown`: the `Request` plus `agent_applies`, which says whether an agent's session is the one that will apply its answer |
| `POST /api/requests/{id}/answer` | U | `RequestAnswer`: `{choice, values?, text?}` | `Request` |
| `POST /api/requests/{id}/applied` | U L A | `{note?}` | `Request` (`A`: a request of its own card) |
| `POST /api/requests/{id}/withdraw` | U L A | — | `Request` (`A`: its own run's request) |
| `GET /api/runs` | U L A | `?active=` | `[Run]`, newest first |
| `GET /api/runs/{id}` | U L A | — | `Run` |
| `GET /api/runs/{id}/log` | U L | `?tail=<n>` | `[String]` (harness stream lines) |
| `GET /api/runs/{id}/transcript` | U L | — | `Transcript` `{entries, earlier, touched}`: the run's log read again by its harness's adapter, in words no harness's format shows through. An entry is `said` (the agent's words, Markdown), `did` (an action — `runs`, `reads`, `edits`, `searches`, `browses`, `uses` —, whether it was `answered`, its output), `printed` (a merge's lines), `trouble` or `turn`. The last 400 entries (`earlier`: how many came before), an output of at most 4 000 characters (`cut`: how many were left out of its middle) |
| `GET /api/activity` | U L | — | `[{run, card, doing, since}]`: what each run at work is doing now. Kept in memory, in no event: a page asks again while it shows a run at work |
| `POST /api/runs/{id}/stop` | U L | — | `{ok}` |
| `POST /api/runs/{id}/messages` | U L | `{text}` | `{comment, delivered, delivery}`: `delivery` is what became of the line — `written` (the line was written on the session's input and acknowledged), `queued` (not yet taken: the line is in the run's inbox, or its write on an input the session does not read is begun), `none` (no live session, a merge, a harness with no transport, a write that failed, **a run that is over**, or a line not begun in time on the input, never written after) —; `delivered` is true for `written` alone. The words are on the card whatever the answer; `run.message` holds the same two fields |
| `GET /api/dispatcher` | U L A | — | `{paused, max_runs, running, harnesses, sandbox, lead}`. Each harness with `expected`: it has run a card or an active role names it, so that being unavailable is a failure; the page shows any other as not connected, in a neutral tone. `?fresh=true` forgets the probes kept (a minute) and asks each harness again, and looks for a failing sandbox anew: `wzdr setup` reads it at its start and after a login. The engine looks on its own too — at each launch attempt, and at a failing self-test's retry — so a sandbox mended under a running server is found without a restart |
| `POST /api/harnesses/{id}/resume` | U | — | `{ok}` |
| `GET /api/lead/inbox` | U L | — | `{notices, digest, cursor, unapplied}` — `unapplied`: the answers still to apply, `[Request]`; acknowledging does not remove them, applying does |
| `POST /api/lead/inbox/ack` | L | `{cursor}` | `{cursor}` (never backwards) |
| `GET /api/lead/wait` | L | `?timeout=<s>` | `{notices, digest, cursor, unapplied}` or `204` (max 3 600 s) |
| `POST /api/lead/session` | L | `{harness, session}` | `{present}` |
| `GET /api/lead/spec` | U L | — | `LeadLaunch` — `assistant: true` while the step `lead` or `project` of the installation is not done: the command is `wzdr setup`, the folder the user's home, the environment names the board's address and the tool's home and carries **no token** |
| `GET /api/ops/harnesses` | U L | — | `[HarnessSheet]`: each harness the engine knows — its probe, what its adapter declares (`steer`, `resume`, `usage`, `login`), the names of the active roles that run on it, its quota windows |
| `GET /api/ops/incidents` | U L | — | `Incidents` `{open, recent}`: what is wrong **now** (read from the dispatcher's own picture and plan, so the page and the dispatcher agree) and the runs that failed and are counted in the last seven days, at most 50. An unavailable harness is an incident only once a run was started on it: one that never worked is a step of `GET /api/setup` |
| `GET /api/ops/consumption` | U L | `?days=1\|7\|30&tz_offset=<min>` (default `days=7`, `tz_offset=0`) | `Consumption`: tokens and cost by harness, and by harness, role and local day over `days` whole days ending with today (in progress), aligned to the fixed offset `tz_offset` minutes east of UTC (across a DST boundary, the day cut stays at that fixed offset); a cost is summed only where it was given (`runs_without_cost`, `cost_usd` none when no run gave one); `truncated` when more than 50 000 runs began in the period (the newest are summed). Any other `days` is a 400 that names 1, 7 and 30 |
| `GET /api/ops/performance` | U L | `?days=7\|30\|90&tz_offset=<min>` (default `days=30`, `tz_offset=0`) | `Performance`: count, median, ninth decile and longest of the cycle and the four waits, the runs by kind, harness and role, the cards merged a day over `days` whole days ending with today (in progress), aligned to the fixed offset `tz_offset` minutes east of UTC (across a DST boundary, the day cut stays at that fixed offset); `truncated` when a cap cut the read. Any other `days` is a 400 |
| `GET /api/ops/diagnostic` | U L | — | `Diagnostic` `{checks: [{id, state, detail, note, fix}]}`: `ok`, `warning` or `failing`, in the order `server`, `database`, `backup`, `dispatcher`, `sandbox`, `git`, one `repo:…` for each repository, one `harness:…` for each harness, `skills`, `lead`; `detail` is the server's English sentence, `note` the same as data for a page that speaks another language (none for a value or the machine's own words; a `HarnessReason` for a harness) |
| `GET /api/config` | U L | — | `ConfigView` `{path, config, changed, error}`: `config.toml` as the server read it at its start; `changed` says the file on disk now says something else (comments and layout do not count), `error` why it cannot be read; the files it names are not read |
| `GET /api/setup` | U L | — | `SetupState` `{complete, steps: [{id, done, detail, why, commands}]}`, the six steps `sandbox`, `git`, `lead`, `agents`, `roles`, `project` in this order. `detail` is English; `why` is the same thing as a code a reader writes in its language (`sandbox`, `git`, `lead_unavailable`, `lead_unknown`, `no_agent_harness`, `roles_without_harness`, `no_project`; a harness comes with `reason`, its own code: `not_installed`, `no_version`, `too_old`, `not_signed_in`, `sign_in_unverified`, `not_configured`, or none for the probe's words alone); `commands` are each runnable as they are (no « or », no `<id>`), none when no command settles the step. The actor is judged **before** the engine runs each harness's status command: an agent gets a 403 that starts no probe |

**The six operations routes (`/api/ops/…` and `/api/config`) judge the actor first**, as `GET /api/setup` does: an
agent's token is a 403 before the engine is asked anything — no probe, no repository opened, no program started.
Each answer is computed when it is asked; nothing of an operations page is stored, acknowledged or cached, and
asking changes nothing.
| `GET /api/home` | U L | — | `Home`: `{awaiting: {requests, validations, reviews, gestures, stopped, mentions}, count, answers, sessions, lead_present, last_event}` — one projection, the page computes none of it; `lead_present` says whether a lead session is there to validate the cards it may, each answer an `AnswerLine` that says whether an agent applies it |
| `GET /api/logbook` | U L | `?hours=12\|24\|72` (24 by default; 400 otherwise) | `Logbook`: `{from, to, spans, marks, truncated}` |
| `GET /api/notes` | U L | `?open=` | `[Note]`, newest first |
| `POST /api/notes` | U L | `{text}` | `Note` |
| `POST /api/notes/{id}/card` | U L | `{project, title?}` | `Card`: a card of the backlog; the note is closed (409 when it already was) |
| `POST /api/notes/{id}/discard` | U L | — | `Note` (409 when it is closed) |
| `POST /api/mentions/read` | U | `{card?}` | `{count}`: the unread mentions of the card, or all of them, now read |
| `POST /api/cards/{id}/deliveries` | U L A | `{file, element, what?}` | `Deliverable` (201) — `file`: a full path in the card's `work/` folder or its worktree; `element`: `<domain>/<element>` (`A`: for its own card). See [Deliverables](deliverables.md) |
| `GET /api/deliverables` | U L A | `?project=&all=` | `[Deliverable]` of the project (`project` required): the current files; `all=1` adds the replaced ones. Each with `path`, where the file is on this machine (null when it cannot be opened), and `download`, true when opening it downloads it |
| `POST /api/deliverables/{id}/ticket` | U L | — | `{url, expires_in_secs}`: an address that opens the file once, within 60 s, without a credential (404 when there is no file to open) |
| `GET /api/deliverables/{id}/file` | U L | `?ticket=` | The file itself: HTML, PDF, raster images and text shown (`Content-Disposition: inline`), every other kind downloaded. A credential, or a ticket of this file in its place (`GET` only). [A delivered file](security.md#a-delivered-file) |

## Embedded web UI

Paths outside `/api` serve matching assets from `app/dist`, falling back to `index.html` for
client-side routes (or a short notice to run `make build` when `app/dist` has not been built).
Unknown routes under `/api` return JSON `404 not_found`.
