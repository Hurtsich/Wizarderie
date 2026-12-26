# Architecture

What runs, which crate holds what, and where things are on disk: this page is what was built. The reasons are in
[`decisions/`](decisions/), a file for each choice.

## One server, a thin shell

```
 ┌───────────────────── desktop application (Tauri 2) ─────────────────────┐
 │  the page (React) ── HTTP + SSE ──┐      terminal (xterm.js) ── IPC ──┐ │
 └───────────────────────────────────┼─────────────────────────────────┼───┘
                                     │                                 │ PTY (wzdr-pty)
        wzdr <command> ── HTTP ──────┤                                 ▼
        (the user, the lead, agents) ▼                          the lead's harness
 ┌────────────── wzdr serve (one process, 127.0.0.1) ─────────────┐  (interactive, on the host,
 │  wzdr-server   routes · tokens · the live stream · the page    │   keeps `wzdr wait` running)
 │  wzdr-engine   dispatcher · run supervisor · merge queue       │
 │  wzdr-store    SQLite: the board and its journal of events     │
 └───────────┬──────────────────────────────┬─────────────────────┘
             │ starts, reads stdout,         │ git on the host; the project's
             ▼ writes stdin                  ▼ check command in a sandbox
   sandbox ( an agent's harness → its worktree, `wzdr` with the run's token )
```

- **`wzdr serve` is the only long-lived process.** It owns the database, decides, launches, supervises and
  merges, and it outlives the desktop application: agents work while the window is closed. `wzdr status`
  shows it, `wzdr stop` ends it.
- **An agent's harness is a child of the server**, in a sandbox. When the server stops, its runs stop with it
  and are resumed at the next start: nothing is adopted, nothing is orphaned. Three harnesses have an adapter
  — Claude Code, Hermes, `agy` ([`harnesses/README.md`](harnesses/README.md)) —; a role names one, and
  nothing else of the engine does.
- **The desktop application is a shell.** The page it shows is the one `wzdr serve` serves to a browser.
  Only the lead's terminal needs the shell: its bytes travel over Tauri's IPC, never over a network port.
- **The lead is not a run.** It is an interactive session of the user's harness, on the host, with its own
  token. The dispatcher never starts it and never waits for it.

## Crates

One Cargo workspace under `crates/`, and the shell under `app/src-tauri`. The I/O column is a rule: a crate
does no other.

| Crate | Holds | Does I/O on | Depends on |
|---|---|---|---|
| `wzdr-core` | the model, the rules (`rules`) and their French patterns (`refusals`), the dispatcher's decision (`dispatch`), what the lead is told (`lead`, `notice`), who a comment names (`mentions`), what waits for the user and the sessions (`home`), the logbook's window (`logbook`), what a card changes (`changes`), a session's steps, its thread and what it is doing (`transcript`), the state of the installation (`setup`), the configuration's shape, the sentences (`text`), the port the server asks the engine through (`ports`), a name's accented letters written plain (`letters`) | nothing: no clock, no file, no process — the time is an argument | — |
| `wzdr-store` | the schema and its migrations, every mutation with its event, the reads | the database file, the backups | `wzdr-core` |
| `wzdr-git` | worktrees, a card's private object store, rebase, import, fast-forward, clean-up, what a branch changes (`changes`: read within a time and a size) | `git` as a child process; the repository | — |
| `wzdr-sandbox` | a specification turned into a bubblewrap command or a seatbelt profile; detection and self-test | starting the sandbox program | — |
| `wzdr-harness` | the adapter trait; the three adapters (`claude`, `hermes`, `agy`) and the plug-in Hermes loads; the inbox of a run (`steer`); the two fake harnesses of the tests | probing a harness's program and its login; a run's own folders (`context`, `harness`, `steer`); the folder the tool keeps for a harness | `wzdr-core`, `wzdr-sandbox` |
| `wzdr-engine` | the dispatcher's loop, the run supervisor, the merge queue, recovery, the deliverables' files, the installed skills | child processes, the run folders, the home folder | the five above |
| `wzdr-server` | the routes, the tokens, the live stream, the OpenAPI document, the page's files (embedded from `app/dist`) | the listener | `wzdr-core`, `wzdr-store` |
| `wzdr` | the binary: `wzdr serve` joins store, engine and server; the client commands; the hidden fake agent | HTTP as a client; its output | all of `crates/` but `wzdr-pty` |
| `wzdr-pty` | a pseudo-terminal session with a scroll-back | the PTY | — |
| `wzdr-app` (`app/src-tauri`) | the shell: finds or starts the server, runs the lead's terminal | the PTY, starting `wzdr serve` | `wzdr-pty` |

`wzdr-server` does not know `wzdr-engine`: it asks through `wzdr_core::ports::EnginePort`, which the binary
hands it. The front (`app/src`) is React, TypeScript and Tailwind; it takes its API types from
`app/src/api/schema.d.ts`, generated from `openapi.json`, itself generated from the routes — `make check`
fails when either differs from the code.

## The front

`app/src` is one page with a shell around it. The shell (`App.tsx`) holds who the page is (a browser's session,
half of it a cookie and half a proof the page sends itself, `api/credential.ts`; a test rig's `#token=…` kept for
the tab; the user's token for the desktop shell over Tauri IPC), the language, the theme and the navigation — Home, Board, Projects, Mine, Deliverables, Lead, Settings
(for the user and the lead, with a dot while an incident is open), Docs — and follows **one** live stream for every
page (`useBoardStream`: it asks `GET /api/events?tail=1`, then follows `GET /api/stream` from that id). A browser
opens one connection to an origin six times over at most (HTTP/1.1's own limit), so **one tab of the browser holds
the stream** — a Web Lock names it (`wzdr.journal.stream`), which the browser releases when that tab reloads or
closes — and hands every event to the other tabs over a `BroadcastChannel` of the same name
([decision](decisions/2026-12-24-one-stream-for-every-tab-of-a-browser.md)); `html[data-stream="live"]` says a page
follows the journal now. The time line of the settings follows it too, to add the events that pass its filter: it
reads its cursor the same way, then reads its journal again (a load in flight is let end first), since what was
committed before the cursor is never said by its stream. The pages load while that id is being read, and the stream never says a change committed before it: once
the id is known every query is read again, and a first load still in flight when an invalidation reaches it is read
once more when it ends. The home's link carries the count of what waits for the user, asked only for the user's and
the lead's token (`GET /api/home`); an agent's token sees the board first and no count.

| Address | Page |
|---|---|
| `/` (and any unknown address) | Home |
| `/board` | the board; `/board?card=<id>` opens that card's panel, closing it removes the parameter, an id that is no card shows the board and a sentence |
| `/projects`, `/projects/<slug>` | the projects' list, with the form that registers one; a project's page: its header, its repositories, its specification and its history |
| `/mine`, `/deliverables` | the user's board, the deliverables |
| `/requests/<id>` | a request's page |
| `/lead` | the lead's terminal (the desktop shell only) |
| `/settings`, `/settings/<tab>` | the settings shell and its nine tabs (`general`, `harnesses`, `roles`, `configuration`, `incidents`, `diagnostic`, `consumption`, `performance`, `timeline`), for the user and the lead only |
| `/docs`, `/docs/<id>` | the documentation tab: the user guide in the chosen language and the English reference, bundled at build (`DocMarkdown` with `remark-gfm`, search, table of contents) |

Data goes through `api/hooks.ts` (TanStack Query), the types only through `api/types.ts`. The stream tells the
queries to read again (`invalidateForEvent`): `card.*`, `run.*`, `request.*`, `mention.*` and `setting.*` also
invalidate the home; `note.*` only the notes; `request.*` the requests; a setting still invalidates the reason of
the open card, because `delegation` and `review.cross_harness` change who may validate. The home and the logbook are
read from the whole board, so events read each of them **at most once per 10 s** (`readOncePerWindow`, each with a
window of its own): the first event reads at once, the next ones only mark the query stale — a page opened meanwhile
reads it — and one read is made when the window ends, so nothing stays old. What the user does on the page does not
wait: every mutation that ends, done or refused, reads both at once
([decision](decisions/2026-12-26-the-home-and-the-logbook-are-read-once-per-window.md)). `project.updated`, `.archived`, `.unarchived`, `.linked` and `.unlinked` invalidate the projects; `project.spec_revised` that project, its specification and its versions (the event names the slug, never the text); `project.repo_added`, `.repo_updated` and `.repo_removed` that project's repositories alone (`useRepos`; the event names the slug and the name, never a path); `role.saved`, `project.created` and `harness.resumed` the installation's state (`useSetup`), which is also read every 30 s while it is not complete — a login is no event. `useAllCards` is the cards of the projects that are not archived. A note's text is in no
event, so its list is read again, never patched.

**What a card changes, what a run does.** `components/changes/` draws the section Changes of a card's panel, above its buttons: the commits, the files, and the lines of a file asked when it is unfolded and drawn 300 at a time. `components/run/` draws a run: `Thread` (its thread, the raw log one click away), `LiveLine` (what it does now, on the tile, the panel and the home; every line of a page shares one reading of `GET /api/activity`, each two seconds, and none is made when no run at work is shown) and `RunUsage` (its tokens, the cache counted, and its cost when it is known). All of it was written by agents: it is drawn as text, and `lib/visible.ts` tells the characters that draw nothing or turn a text around.

**Several repositories** (plan I3 §9.4, C43). A project's page draws, under the header and before the specification, the block `Repositories`: the project's own repository first, named by its folder, then the repositories more by name, each with its path, its branch and its check command; the user alone adds one (a form whose refusals show under the path), changes its two fields and removes it (the server's refusal of a removal names the cards that keep it). A project with none more draws the block for the user alone — the form is how the first is added — and nothing for the lead or an agent. A card's tile shows a small label with the name of its repository when it names one (never for the project's own); the dialog of a new card and the card's panel hold a « Repository » select only when the project has a repository more — the panel's is a select for the user and the lead while the card has had no run (`PATCH` with `repo`, the empty text for the project's own), a text after. The two sentences that tell a session what a card's repository is live in `skills/lead/PROMPT.md` and `skills/board/SKILL.md`.

Every string the user reads is in `app/src/i18n/`: `en.json` and `fr.json`, and one file per area of the pages
(`en/<area>.json`, `fr/<area>.json` for `home`, `request`, `mine`, `deliverables`, `theme`, `projects`, `lanes`, `setup`, `docs`, `settings`, `ops`, `insights`, `changes`, `thread`), merged by `index.ts`.
`i18n.test.ts` refuses a key missing from a language or written in two files of one. The theme is described below.

### The theme

`app/src/theme/` and `components/ThemeSwitch.tsx` (plan §12, decision `2026-12-12-day-and-night.md`). The mode is
`auto`, `light` or `dark`: the setting `ui.theme` for the user and a copy in the browser (`wzdr.theme`) for
everyone, as the language is kept. In `auto`, `skyAt` (`cycle.ts`) gives the scheme and a `turn` from the clock and
the place — `sunDay` (`sun.ts`) computes the sun's crossings of −0.833° from the date and the setting `ui.location`
(`<latitude>,<longitude>`, empty: 07:00 and 19:00 local time; no network, no geolocation). The hour round a crossing
is not a mix of the two themes (text would cross 1:1): the ten backgrounds named by `MOVING` drift toward a dusk
tint by `turn` × 10 %, `data-theme` flips at the crossing in a 2 s cross-fade (`document.startViewTransition`,
`--wz-flip` of `tokens.css`, none under reduced motion), and text, borders, the accent and the states keep their
value. `startTheme()` runs before React renders, writes the backgrounds as inline `--wz-<name>` variables
(`painted()`, base read from the style sheet), ticks each minute and on `visibilitychange`; a root with no
`data-theme` follows `prefers-color-scheme`. The clock is injected: `localStorage`'s `wzdr.clock` (an ISO date)
replaces the system's, which the browser suites use. `theme/cycle.test.ts` reads `tokens.css` and measures the forty
steps of the hour: the eleven text pairs and a state's word on its soft fill, all at 4.5:1; scenario S17 of
`app/e2e/human.spec.ts` measures the same pairs on the page itself while its clock passes a sunset.
The browser suites pin `wzdr.theme` to `light` when it holds nothing (`app/e2e/support.ts`), so none depends on the
hour it runs at.

## On disk

`<home>` is `WZDR_HOME`, else the platform's data folder (`~/.local/share/wzdr` on Linux,
`~/Library/Application Support/wzdr` on macOS). One folder: a backup or a removal is one gesture.

```
<home>/config.toml          how the tool is installed on this machine (versioned)
<home>/wzdr.db              the board (SQLite)
<home>/backups/             a copy before a migration and before a restore, one a day, one by `wzdr backup`
<home>/token                the user's token (0600)        <home>/lead.token   the lead's (0600)
<home>/server.json          pid, port, start and version of the running server
<home>/serve.lock           held by the server as long as it lives: what says that one runs
<home>/server.log           the log of a server started with --detach
<home>/skills/              the skills as installed, with their manifest
<home>/lead/                what the lead's session is given: a settings file (Claude Code), PROMPT.md
                            (Hermes), a plug-in under agy/ — written when its session is started
<home>/runs/<run>/          log.jsonl (the harness's stream), context/ (first message, skills, spec.md), tmp/;
                            harness/ (what an adapter writes for this run), steer/inbox (a harness told by a file)
<home>/objects/card-<id>/   a card's private git object store
<home>/review/review-<id>/  a card's review worktree         <home>/merge/merge-<id>/  the merge's
<home>/harness/<id>/        a harness's own state and login, for the agents; for Hermes also
                            cards/card-<id>/, a home a card, removed with the card's worktree
<home>/projects/<slug>/     deliverables/ and work/ of a project
<repo>/.worktrees/card-<id> a card's worktree, on the branch card/<id>
```

Nothing is committed in a project's repository by the tool, and `.worktrees/` is excluded through
`.git/info/exclude`, not through the project's `.gitignore`.

## The server and the store

Every change of the board is one transaction of `wzdr-store`: the rule of `wzdr_core::rules`, the write, the
event. Events are published once the transaction is committed; reads have connections of their own. The
server derives who acts from the token alone ([`security.md`](security.md)), answers the [routes](api.md),
and pumps the store's events to the page (`GET /api/stream`, server-sent events) and to the lead's
watch (`GET /api/lead/wait`, a long poll). A refusal is a `wzdr_core::Error`, which has one HTTP status.

**What the home page shows is computed once, in the core.** What waits for the user (`home::awaiting`, its
count), the answers given, the sessions and the logbook's window are pure functions of `wzdr-core` over the
board as the dispatcher sees it; `GET /api/home` and `GET /api/logbook` serve their result, `wzdr awaiting`
and `wzdr logbook` print the same, and the page computes none of it. Who may validate an approved card is
one rule, `rules::lead_may_validate`: the refusal, the card's reason, the lead's notice, the count and the
panel's button all read it ([`workflow.md`](workflow.md), « Validation by delegation »). A request's page is
drawn by the application from the stored form: no page is written by an agent
([`security.md`](security.md)).

The binary's `serve` opens the store (migrating it first, see [`upgrading.md`](upgrading.md)), starts the
engine, then listens; at a clean stop, once the runs have ended, it folds the write-ahead file into `wzdr.db`. Every other command is one request to that server ([`cli.md`](cli.md)).

## The suites

`make check` plays the unit and integration tests of each crate and of the front; `make e2e` builds the page
and the release binary, then plays two suites on them, with the two fake harnesses in place of a model
(`fake`, told on its input as Claude Code is; `fake-oneshot`, told through its run's inbox and gone after
each turn, as Hermes and `agy` are):

| Suite | Files | Plays |
|---|---|---|
| `core` | `crates/wzdr/tests/e2e_*.rs` | the forty-one hostile scenarios of the four increments — S1 to S9 (`e2e_scenarios.rs`), S10 to S19 (`e2e_human.rs`), S20 to S29 (`e2e_org.rs`), S30 to S41 (`e2e_ops.rs`) — with the real sandbox, the real git mounts and the merge queue; an upgrade from the home each earlier version's binary wrote (`e2e_upgrade.rs`, [`upgrading.md`](upgrading.md)); a first-run smoke; the live stream in a WebKit view |
| `ui` | `app/e2e/*.spec.ts` | the pages in a browser, each page's own tests and thirteen of the scenarios without a reload (`scenarios.spec.ts`, `human.spec.ts`, `org.spec.ts`, `scenarios-ops.spec.ts`) |

No suite starts a real harness, and none reaches a forge: a harness that tells a cost or a quota, a sandbox that
refuses and a forge are small scripts a scenario puts in their place. Real sessions are run by hand, when an adapter is written and when an increment is
closed; what they showed of a harness is in that harness's page ([`harnesses/`](harnesses/README.md)).

## Git

`wzdr-git` is the only crate that runs `git` — `wzdr doctor`, the setup state and the git identity of the
assistant go through it too; two runs of `git` are not its own: the `git status` asked of a card's worktree before its clean-up, which the
engine starts in a sandbox from `Repo::status_args` (the host runs no git in a worktree an agent wrote), and the
fake harness, which plays an agent. `crates/wzdr-git/tests/only_here.rs` refuses another spawn in the sources —, always through `src/run.rs`: no shell, `LC_ALL=C`, no inherited
`GIT_*` variable, hooks and the file monitor off, and **no automatic collection** (`gc.auto=0`,
`maintenance.auto=false`): git's collection drops from the repository every object a card's store also holds, so
past `gc.autoPackLimit` (50 packs, one a merge) the fast-forward threw away the pack just imported, and the
clean-up then deleted the only copy. It knows nothing of the board: a card is a number, with

| What | Where |
|---|---|
| its branch | `card/<id>`, made from the main branch at the first work run |
| its worktree | `<repo>/.worktrees/card-<id>` (excluded through `.git/info/exclude`) |
| its private object store | `<objects root>/card-<id>`, listed in `.git/objects/info/alternates` while the card lives |

**What an agent can write** (`Repo::work_mounts`): the store, the worktree's admin folder, and the two folders
of card branches and their reflogs — beside the worktree itself, which the caller mounts. The environment points
git at the store and gives the commit its role's identity. The folder of all the cards' stores is read-only
under it. A review run (`Repo::review_mounts`) reads the stores and writes only the admin folder of its own
throw-away worktree.

**The host runs no git in a worktree an agent wrote**: its `.git` link or `commondir` can name a repository whose
configuration runs a program. Facts about a card are read from the root, by commit id; a clean check
(`Repo::status_args`) runs in a sandbox; the merge works in a `Detached` worktree of its own. A worktree is
removed by deleting its folders, then `git worktree prune`. `Repo::prepare` rewrites the link files without
following what is there. Each of those files is removed before it is written again, `git worktree add` makes a
card's admin folder before it fills it, and `git worktree prune` covers every card: a lock of the process keeps
the three apart, so that the end of one card's merge or review cannot take the admin folder of another card that
is being prepared, and two worktrees are made one after the other. A `prune` run by another program (the
user's own `git gc`) is not held by it.

**A merge**: `detach` at the validated commit → `rebase` → `import` → `fast_forward` → `cleanup`.

- `import` builds the pack in a scratch folder of `.git`, hashes every object again (`index-pack --verify`) and
  reads the tip with the cards' stores set aside. If that check fails because a `git gc` left `main` leaning
  on a card's store that is still there, it also packs the missing objects of `main` from that store and checks
  again with no card's store. Only then do the packs move into the repository's store: a `Corrupt` import leaves
  it as it was and tells the user to run `git fsck --full` without deleting any card's store.
- `fast_forward` moves the main branch only from the commit it was checked against. When the main checkout is on
  that branch it uses `merge --ff-only`, and stops (`MainDirty`) if a file the card touches is modified,
  untracked or ignored there.
- `cleanup` packs into the repository, before it removes anything, the objects that only the store holds and
  that the repository uses (its refs, their reflogs and its index, the card branches left out): a `git gc` of the user drops them from
  the repository like the engine's would have, for as long as the store is there. When that fails, nothing is
  removed. With a kept branch it also imports it and drops its reflog, whose older entries name commits that only
  the store held. It writes the commit-graph again when the repository has one: a `git gc` run during the card
  may have put the store's commits in it.

**What bounds the number of packs**: each merge leaves one (two when its clean-up had something to pack), and
the engine never repacks. The user's own git does: a `commit`, `merge` or `fetch` in the repository collects
past `gc.autoPackLimit`. In a repository where only the engine works, run `git gc` from time to time; nothing
else bounds the count.

**A collection of the user while a merged card's store is still there** (a kept worktree, a failed clean-up)
loses nothing, and the next card's `import` packs back into the repository whatever `main` still needed from
that store before verifying without any card's store. An automatic collection, past the pack limit, does the
same. If an object of `main` or of the card is actually missing or corrupt, `import` still refuses the merge
(`Corrupt`) and leaves the repository's store as it was.

`orphan_stores` lists every card that still has a store or an alternates line, live ones included: git cannot
tell which are finished, the caller does.

## The engine

`wzdr-engine` is the process side of the board: it runs inside `wzdr serve` and starts what the pure
decision of `dispatch::plan` asks for. Nothing in it names a harness: an adapter says how to start one and
how to read it.

| Module | What it does |
|---|---|
| `dispatcher` | the loop: the snapshot (store, git, probes, sandbox), `plan`, one claim for each launch |
| `supervisor` | a claimed work or review run, from the worktree to its end; the processes and their groups |
| `spec` | what an agent sees, as a `SandboxSpec` |
| `prompt` · `skills` | the first message of a session; the skills embedded in the binary, installed under `<home>/skills` at each start without overwriting an edit |
| `recover` | at start, the runs a stop left open; each day, a backup (14 kept) and the old run folders |
| `port` | what the server asks (`EnginePort`): snapshot, status, stop, message, log, the lead's launch, the facts of the installation's state |
| `merge` | the merge queue (below) |
| `deliver` | the deliverables' files: the copy into `deliverables/`, the replaced file kept under `versions/`, each element's read-me rewritten from the record ([`deliverables.md`](deliverables.md)) |

**A start** detects the sandbox and tries it, installs the skills, gives the built-in roles their prompt,
closes the runs left open (`server.recovered`), then starts the loop. **The loop** ticks on every event of
the store (500 ms after the first of a burst), on a poke, when a retry falls due, and every `tick_ms`. A
claim the store refuses is skipped. **A shutdown** ends the ticks, then every live run `stopped` /
`server_shutdown`.

Git is asked about a repository at its first tick, then about the `done` cards that wait for their merge.
**A harness's state is asked at most once a minute**: a probe — the program, its version, its login's own
status command — is kept sixty seconds (`Ctx::probe`), for the dispatcher's snapshot and the installation's
state alike. A login that expires is seen within that minute, and at once by a server that starts. `GET /api/dispatcher?fresh=true` forgets the kept probes first (`EnginePort::reprobe`), and, when the sandbox was failing, looks for its program again and tests it again: the one reader that cannot wait is `wzdr setup`, just after a login or a repair.

## A run from claim to end

1. **Prepare**: the card's worktree and `work/` folder; for a review, a detached worktree of its own at the
   branch's tip (`<home>/review/review-<id>`, the same path for every review of the card); the context folder `<home>/runs/<run>/context` (the first
   message, the role's skills, the project's specification as `spec.md` when it has one); what the adapter
   adds (`inject`, once), and what it needs for each process (`run_needs`: the prompt's file, a plug-in, a
   card's own home). For a harness told through a file, the run's `steer/inbox`, made empty.
2. **Start**: the adapter's command, wrapped by the sandbox unless the role has none, in a process group of
   its own, from a thread that lives as long as it. The group's id and start time go to `<run>/pid`.
3. **Follow**: each line of the output is appended to `<run>/log.jsonl` and parsed. Its steps say what the
   session is doing, in memory alone (`GET /api/activity`); the thread of a run is that log, read again by the
   same adapter each time it is asked (`GET /api/runs/{id}/transcript`). At each end of turn the
   board is asked, never the harness: the card handed over or the verdict given ends the run `delivered`,
   an open request of this run, or a gesture it posted that the card waits for, `asked`; else, the card frozen,
   `frozen` with no nudge (also when the process leaves); else one nudge, then `no_delivery`.
   A session refused a permission ends `blocked` instead, unless the board shows that it handed over or asked.
   **A harness that leaves after each turn** (Hermes, `agy`) has no input to be nudged on: its input is closed
   at once, and when its process ends a turn with nothing handed over the session is **resumed once**, the
   nudge its first message; a message of the board waits in the inbox, which the session's plug-in takes
   before its next call of the model. What was never taken is journaled « not delivered » at the run's end.
4. **Interrupt**: a time limit, a stop asked for, a card that left the run's state (told, then given
   `RECALL_GRACE_MS`), a run that handed over and whose process stays (given `HANDOVER_GRACE_MS` from the
   moment the board shows it, then ended with the cause it handed over by) or a shutdown signal the group (SIGTERM, SIGKILL `STOP_GRACE_MS` later). A freeze is
   told to the session and interrupts nothing: it words the end of the session's turn (step 3).
5. **End**, one way out for every cause: the group is killed, the branch's tip recorded, the review's
   worktree discarded, `tmp/` removed, the run closed in the store (which revokes its token), the dispatcher
   poked. The card is not moved; the author's worktree is left as it is.

### The sandbox of a run

| Shown | Access |
|---|---|
| the system (`/usr`, `/etc`, …), the repository (its root `.env*` files empty) | read |
| the folder of the cards' private stores (`<home>/objects`), under this card's own | read |
| the context folder, `projects/<slug>/deliverables`, this binary as `/opt/wzdr/bin/wzdr` | read |
| the worktree (a review: its own), git's writable paths, `projects/<slug>/work/<id>-<slug>` | read-write |
| `<run>/tmp`, as `/tmp`; `<run>/steer` at its own path, for a harness told through a file | read-write |
| what the adapter and `config.toml` add (`{home}` and `~` are expanded) | as declared |

The environment is rebuilt: `PATH` (the command line first), `HOME=/home/agent`, `LANG`, `TERM`,
`[sandbox.env]`, the adapter's, git's, and `WZDR_URL`, `WZDR_TOKEN`, `WZDR_CARD`, `WZDR_RUN`, `WZDR_ROLE`,
`WZDR_KIND`, `WZDR_CONTEXT`.

## The merge queue

`merge` (and `merge/steps`) runs a claimed run of kind `merge`: a validated card, one at a time per project.
Its git and store calls block, so a merge has a thread of its own, which waits there for the two sandboxed
commands. The eight steps are those of the plan (§9.4):

1. nothing ahead of the main branch: `nothing_to_merge`, `merged_sha` empty, the card cleaned. A worktree
   that is there goes through step 2 first: with uncommitted files the card is returned (`dirty_worktree`)
   and the worktree kept;
2. the author's worktree is made again if it is gone and its links are put back, then `git status` runs there,
   **in a sandbox** with no network and only the admin folder writable among the git paths;
3. the branch's tip is the validated commit;
4. a rebase in `<home>/merge/merge-<id>`, a worktree of the engine's own;
5. the project's `verify_cmd`, `sh -c`, sandboxed: that worktree read-write, the repository and the cards'
   stores read-only, no git path writable, no harness credential, network on, ceiling
   `merge.verify_max_secs`, output in the run's `log.jsonl`. No git runs in that folder afterwards;
6. the objects are packed into the repository's own store;
7. the main branch is fast-forwarded. Just before, a stop asked for and a card no longer validated at that
   commit end the run without it. A main branch that moved sends the merge back to step 4,
   `MAIN_MOVED_RETRIES` times;
8. `card.merged`, then the merge's worktree, the author's, the branch, the store, the alternates line and
   the folder a harness kept for the card (`Harness::card_state`, under `<home>/harness` only) go.
   The author's four go only if nothing appeared there since step 2: `git status` is asked again in the
   sandbox, and the branch holds no commit but the validated one. Else they stay, and
   `Store::keep_worktree` says so on the card and to the lead (`card.worktree_kept`). A removal that fails is
   said the same way (`Store::cleanup_failed`, `card.cleanup_failed`). Nothing fails the run any more.

**From a card to its repository.** A project holds repositories more beside its own (`docs/workflow.md`,
« Several repositories »), and a card names one or none. Every site of the engine that needs a card's
repository, branch or check command — a run's workspace and its end, `deliver`, the merge and its check, a card's
tip, a recovery's heads and review trees — reads `Ctx::project_of(&card)`: the card's project with those three
members the repository's, the id, the slug and the folders of the project unchanged. The dispatcher asks git
once a repository (`Ctx::ready` holds paths), so a repository that cannot be opened holds its own cards and not
the project's others. The lock of the merge queue is the project's. `lead_launch` is the project's own repository.

The merge's worktree is not named `card-<id>`: git names an admin folder after the last part of the path and
adds a number when that is taken, so card 5's merge would take `worktrees/card-51`, card 51's. An earlier version
did name it so: one a crash of that version left, while the author's worktree is missing, holds the admin folder
that the author's is to have, and `Repo::prepare` refuses. A merge therefore discards that old folder before
anything else, and `finish_interrupted` sweeps it too. However it ends, a merge discards its own worktree
**before** the card is returned.

**`finish_interrupted`** runs at start and at the end of every merge. For each project, once for each of its
repositories (`Ctx::checkouts`: its own, then those more), it looks at the cards of that repository that have a store, an alternates line, a folder under `.worktrees/` or under `<home>/merge/`. A card with an
open run is left alone, and so is one that is neither merged nor archived, but for a merge's worktree. A
merged card is cleaned under the same condition as at step 8, by the same function. An archived one keeps its
branch, its objects imported; its worktree goes only when it is already gone or when `git status`, in a
sandbox, finds it clean.

## The desktop shell

`wzdr-app` (`app/src-tauri`) is a thin Tauri 2 shell around the same React page that `wzdr serve` serves
to a browser (`app/dist`), embedded when it is built with `tauri/custom-protocol` (`make app`). Before any
page it asks the board who it is (`DesktopGate`), then again every 3 s: while that fails, the window says why
— the server stopped, `wzdr` not found, a start that failed, a refusal, or an origin the server does not take.
Before the first answer it is the whole screen; after it, a banner above the pages, which stay as they are
(a refused token takes them away). It never shows the browser's sign-in form, and offers no « Sign out ». Three things belong to the shell:

- **Server discovery (`server_info`)** — reads `<home>/server.json` and checks `GET /api/health`. If no
  server answers, it spawns `wzdr serve --detach` (serialized so concurrent calls start it once) and waits
  for health, then returns `{ url, token }` with the user token read from `<home>/token`.
  After a `wzdr stop` it does not spawn: `wzdr stop` leaves `<home>/stopped`, which `wzdr serve` and the
  launch of the shell lift, and `server_info` answers `server_stopped: …` while it stands
  (`docs/decisions/2026-12-11-stop-with-the-window-open.md`).
- **Opening a link (`open_external`)** — an `http(s)` address handed to the system's opener; the page routes the click of a `target="_blank"` link to it (`docs/decisions/2026-12-21-a-link-opens-through-the-shell.md`).
- **The lead's terminal (`lead_start`, `lead_write`, `lead_resize`, `lead_stop`)** — owns at most one
  `wzdr-pty` session (`PtySession`). A cold `lead_start` fetches `GET /api/lead/spec` and spawns the
  configured harness in a PTY — or the assistant, `wzdr setup`, while the installation has no lead or no
  project (`assistant: true`, a launch that carries no token). The command starts in the application's own
  environment with the launch's variables over it (`launch_env`): a terminal of the user's session, where
  `agy` and a shell find what they need. A subsequent `lead_start` while the process is alive re-attaches to it,
  returning the 256 KiB scroll-back and routing new output to the new IPC channel. Closing the window
  closes the PTY (`SIGHUP`) while leaving `wzdr serve` running.
