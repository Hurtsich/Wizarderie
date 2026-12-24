# The Hermes adapter

`crates/wzdr-harness/src/hermes.rs`, harness id `hermes`. The shape every adapter follows is in
[README.md](README.md); the design is §10.3 of the plan of I3. What this page calls
« measured » is the measure Q3 and the experiment X2 (« point *n* » below is a point of its report), both run
with Hermes **0.23.6** and bubblewrap 0.11.0; their reports are
[not published](../decisions/2026-12-22-the-plans-are-not-published.md), what they showed is said here.

## Versions

The lowest version this adapter was measured on is **0.23.6** (`hermes::MIN_VERSION`); an older one is shown
« unavailable: needs 0.23.6 ». Every fact below is of that version. `wzdr doctor` shows the version found.

## The whole of Hermes runs in the sandbox

A Hermes command is a client of a **gateway**, and the gateway is where the model is called and the tools run.
Each card gets a home of its own; the client finds no gateway there and starts one **inside the sandbox**,
which takes it when the run ends (Q3). Nothing of Hermes outlives its run.

**What is mounted, read-only, at its own path**: the three folders of the installation — the code
(`hermes-agent`), `installs` and `tools` — and never the folder that holds them: that one is also the user's
own home of Hermes, with its credentials and its history. The code's folder is the one Hermes's own
bootstrap puts first in its path (`hermes --print-runtime-command`); the two others are its neighbours.
`<run>/harness`, where the prompt's file is written, is read-only too. Read-write: the card's `home` and
`istate`, and the run's `steer` folder, which the engine gives to every harness that is told by a file.

**The program** is the one set in `[harness.hermes] program` (a path or a name), else `hermes` in the `PATH`.
The command runs **the interpreter of the dependency environment the installation committed**, with Hermes's
own bootstrap — never the launcher script, which may repair or install. That environment is read in
`installs/<key>/facts.json` (`packages.venv.environment`): of several keys, the first by name whose
environment exists and lies under `installs` (X2, point 1: an installation may hold a key committed on
another machine). None → the probe says « no committed environment ».

## The tool's home, and a card's

`<home>/harness/hermes/home` is the tool's own home of Hermes; beside it `istate`, the folder for the install's
locks. `wzdr harness login hermes` prepares them.

**A card's home** is `<home>/harness/hermes/cards/card-<id>/home`, with its own `istate` beside it
(`hermes::card_home` is the folder above both, and `card_state`: it goes with the card's worktree). It is made
at the card's first run by copying from the tool's home `config.yaml` and the credential files — `.env`, where
a provider's key is, and `auth.json` — mode 0600, and the plug-in is written into its `plugins/`. **One home a
card, never one for all**: two runs on one home are served by one gateway, and one run's tools then run in the
other's sandbox (X2, « Two sandboxes at once on one home »). A card has one active run at a time.

**It follows the tool's home.** The sum of each file copied is kept beside the card's home
(`sums.json`, the card's folder, never its home). At each run a file of the tool's home whose sum is no longer
the recorded one — another key, another model, the settings set again — is copied again; a file that did not
change is left as the card's own sessions made it, so a credential they renewed is kept. A key that was
replaced reaches every card at its next run. The sum is FNV-1a over the bytes and the length: it tells that a
file changed, nothing more (decision `2026-12-17-hermes-sums-are-fnv.md`).

## The login

`wzdr harness login hermes` runs one command, a shell's, as a run is run — the interpreter, never the
launcher, under `HERMES_HOME` (the tool's home), `HERMES_INSTALL_STATE_DIR` (its `istate`) and
`HERMES_DISABLE_LAZY_INSTALLS=1`:

    /bin/sh -c 'f=$1 s=$2; shift 2; rm -f -- "$f" && "$@" model && "$@" config set <key> <value> && … && printf '\''%s\n'\'' "$s" > "$f"' sh <home>/harness/hermes/settings.sum <sum> <interpreter> -I -c <bootstrap>

`model` is Hermes's own screen (a provider and a model), which **needs a terminal**: it is in the line only when
the tool's home has no provider chosen — no `config.yaml`, or no credential file beside it, the same presence
the probe reads. On a home logged in another way the line is the eight settings alone, and
`wzdr harness login hermes < /dev/null` ends with exit 0. So a second login **does not show the screen again**:
to choose another provider, model or key, remove the tool's `config.yaml` (the screen then runs; what else that
file held goes with it).

Then eight settings by Hermes's own `config set`; the first command that fails ends the line with its exit code.
**No value is the user's**: the line holds no secret.

**The last word writes `<home>/harness/hermes/settings.sum`**, beside the tool's home: the sum (the FNV-1a of
the card's homes, below) of the eight keys and values. It runs only if everything before it succeeded, and the
line starts by removing the file, so a login that failed leaves none.

| `config set` | Why |
|---|---|
| `terminal.backend local` | the terminal run locally: in the sandbox there is nothing else |
| `memory.memory_enabled false` | no memory kept from one card to another |
| `memory.user_profile_enabled false` | the same |
| `agent.disabled_toolsets '["skills", "memory"]'` | no key takes the bundled skills' list alone out of the prompt; taking the skills tools out does (this tool's skills are files, told by path) |
| `terminal.client_env_passthrough '["WZDR_INBOX"]'` | the inbox's name travels with a session: without it nothing is delivered |
| `plugins.enabled '["wzdr-steer"]'` | a plug-in that is not in the list is not loaded |
| `security.protected_instruction_files false` | Hermes's guard on a repository's instruction files: with it, an agent asked to change one ends its turn waiting for a human, exit 3 |
| `auxiliary.title_generation.enabled false` | Hermes asks the model for a title of each new session: one request more |

A list is one argument of JSON: a bare word is stored as a text, which the settings that take names ignore. **A
key Hermes does not know is saved all the same and answers exit 0** (X2, point 2), so no exit code catches a
wrong key: the adapter's test compares the line with this list, key by key.

Why not the launcher: the one login made that way, with `HERMES_HOME` alone, built an environment of 493 MB in
the home. With the interpreter and the three variables a new home is 108 KB after the whole line, and nothing is
written outside the two folders (X2, point 1). Which of the two differences did the damage was not separated.
**No committed environment → no login**: `login` is none, and the probe's sentence says why.

## The probe

In this order, each missing piece its own sentence: a program found; a version, at least 0.23.6; its runtime
command readable; a committed environment; the tool's home **logged in** — a `config.yaml` there and a
credential file beside it (`.env` or `auth.json`), **by presence**: nothing is read of it; then **the settings**
— `settings.sum` holds the sum of **this version's** eight. The last two sentences end on
« run `wzdr harness login hermes` ». A home logged in another way, or logged in by a version of this tool whose
settings differed (or that wrote no sum), is unavailable until that command is run.

**What the probe cannot see.** Hermes's own `config.yaml` is not read back: it keeps the settings as nested
YAML, which this tool has no reader for (measure V9 of the plan of I4). A setting changed or removed by hand
after a login is **not seen** — the harness stays « available »; the login sets it again.

**To run again after Hermes is updated**: the plug-in's delivery (X2, point 3). `bound_client_env` is a
function of Hermes's code, not an interface it documents for plug-ins; an update may move it. A plug-in that
cannot find it delivers nothing, and the board then journals the messages « not delivered » at the run's end.

## The two commands

**A new session** — `<interpreter> -I -c <bootstrap> chat --query-file <run>/harness/prompt.md --format
stream-json --source tool --yolo`, and `-m <model>` when the role names one. A role's `effort` is not passed:
Hermes has no flag for it.

**A resumed session** is one shell line, since a launch is one command; it runs Hermes twice in the same
sandbox — the discard, its output sent to standard error, then the resume, **whatever the discard answered**:

    /bin/sh -c 'id=$1 q=$2; shift 2; "$@" sessions discard "$id" --yes >&2; exec "$@" chat --resume "$id" --query-file "$q" --format stream-json --source tool' sh <id> <run>/harness/prompt.md <interpreter> -I -c <bootstrap>

The id, the file and Hermes's words are the shell's arguments, never written into the line. Neither `--yolo`
nor `-m`: Hermes refuses, on a session that exists, what differs from its launch (exit 2, « Resume retains
gateway session policy »; X2, « Q3 replayed »).

**The prompt's file** is written by `run_needs` at each process: the role's prompt, a blank line, the message —
the message alone for a resumed process.

## A session whose turn was cut is paused

A turn that did not end — the engine stopped the process (a stop, a recall, the run's time, the server's end),
or it ended on exit 3 — leaves its session **paused**: a headless `--resume` sends nothing to the model and
exits 3, until the turn is discarded (X2, point 6). That is why a resumed command discards first, always: on a
session that is not paused the discard says « Nothing to discard », exits 0 in three seconds and changes
nothing, and the resume that follows holds the whole history.

**Five minutes.** After a discard, Hermes holds the session until five minutes after the turn that was cut (four
trials: 302, 298, 300 and 300 seconds, whenever the resume started); one started later leaves at once. A card
sent again within five minutes of a stop shows a run that prints nothing for the rest of them: it is not a
fault. In place of the cut turn the session reads Hermes's own sentence, « This turn did not complete. Some
actions may already have run; verify their effects before resending. » Which setting of Hermes holds it was not
looked for.

## The stream

One JSON object a line, each with a `timestamp`.

| Line | Read as |
|---|---|
| `{"type":"system","subtype":"init",…}` — `session_id` empty | nothing |
| `{"type":"tool_use","name":…}` | `Step::Does`: a command, a file, a search, a page; a tool with no words of its own is named |
| `{"type":"text",…}` | `Step::Says`, the words as they come |
| `{"type":"tool_result",…}` | `Step::Answers`. The board's messages ride on a `tool_result`: they are no event of their own |
| `{"type":"result","session_id":…,"exit_code":…,"tokens":{…},"error"?:…}` | `Started` when `session_id` is not empty; `Usage`, the four counts — `input` holds the cache when `total` is `input + output`, and is then told without it — and **no cost** (Hermes reports none it can vouch for); `TurnEnded`, `ok` when `exit_code` is 0 and there is no `error` |

**The id of a session is on standard error from the start.** Hermes writes it there — `Session: <id>`,
its first line, when the session is made — as well as in the `result` line, and the engine hands the
adapter both outputs, each line kept in the run's log: the id is stored as soon as it appears. A
process that ends before its first `result` line still leaves the board the id, and the card's next
run resumes the session — where it once started a new one at once, and the resume of a cut turn
waited.

**Quota windows:** Hermes has none (`Harness::quota` keeps the default `Vec::new()`), because a provider billed
by the token has no quota window.

**An `error` is classified by its head** — `HTTP <status>: `, Hermes's own words before the provider's message
(X2, point 4) — never by a word of the agent's text: `HTTP 401` or `HTTP 403` → authentication; `HTTP 429` → a
limit; anything else → the provider's, `HTTP 402` (a key without credit, which neither a login nor a later
instant heals) and `Gateway could not start` among them. **A limit has no reset instant**: the one Hermes says
is in a sentence for a person, in the machine's local time, and in no field. `end` is in this order:
authentication; limit; exit 3 → `Blocked`; a session whose folder is gone → `Blocked`; the provider's error → `ApiError`; exit 0 after a turn →
`Completed`; else `Crashed`.

Two cautions, from measure. A **403 from a proxy** (an agent's network forced through one that refuses the
provider's address) is rendered by Hermes as « rejected your API key », exit 1 (X4): its `error` has the same
head as a provider's 403, so the adapter reads it as authentication — `wzdr doctor` then says to log in again,
when the proxy's list is what to look at. And such a refusal, like a **500**, keeps a run for **five minutes
and more** before its `result` (three attempts, then Hermes's recovery starts the turn again, five times;
`agent.auto_recovery_cycles` bounds it, read in the code, not run): the run's time bounds it, not the adapter.

**Exit 3 has two readings, both `Blocked`**, its reason the line's `error`, whole:

| The `error` starts with | What it is | `Blocked`, tool |
|---|---|---|
| « Input required » | Hermes waits for a human: an approval `--yolo` does not cover | `input` |
| anything else — today « Your message was not sent » | a paused session that the discard did not heal | `session` |

`Blocked` is the card's trouble and is not tried again by itself; a `Crashed` would be the machine's, and three
in a row suspend the harness for every card. A sentence of Hermes that changed falls on `session`, whose reason
is still what Hermes said.

**A session is bound to the folder it was started in.** Resumed once that folder is gone, Hermes 0.23.6 runs
nothing (no call of the model) and ends with exit 1, its `error` opening on « ⚠️ This chat's working folder no
longer exists ». This too is `Blocked`, tool `session`: the card's trouble, not the harness's. The board keeps
it from happening by giving every run of a card the same folder for its kind: the card's worktree for work,
`<home>/review/review-<id>` for review ([decision](../decisions/2026-12-18-one-review-folder-per-card.md)).

## A message to a run

`Steer::InboxFile`, seen delivering on 0.23.6 in the sandbox (X2, point 3). The plug-in `wzdr-steer`
(`crates/wzdr-harness/plugins/hermes/`, embedded in the binary, written into the card's home at each run)
registers one hook, `transform_tool_result`: after each tool call it takes the board's messages and appends
them to the tool's result — a blank line, `[From the board, while you work]`, a line, the messages a blank line
apart. A result that is not a text is left alone, and so is the inbox.

It reads the inbox's name in **the session's own variables** (the map `bound_client_env()` returns), which hold
`WZDR_INBOX` because of `terminal.client_env_passthrough`; the gateway's own environment only when **no** session
is bound — never as a fallback of a map that lacks the name: a gateway that outlived its run holds the previous
run's inbox there. It takes the messages by renaming the file and making an empty one, and reads the renamed
file under `fcntl.flock`, as `steer::drain` does (decision `2026-12-17-the-inbox-is-locked-and-the-hook-names-the-root.md`).
Standard library only; any failure leaves the result as it is.

## The credential

The key (or token) the card needs is **a file of the card's home, inside the sandbox**: the agent's shell can
read it. A dedicated login is what makes it revocable without touching the user's own. A card's home made by
copying `config.yaml`, `.env` and `auth.json` answered a real provider on a key kept in `.env` (X2, point 8,
under 0.0003 USD). **A login by a browser, whose credential is renewed and would live in `auth.json`, was not
verified.**

## A run without a sandbox

The same command, on the host. The gateway of the card's home then **outlives its client** — eleven minutes by
Hermes's own default (`gateway.unmanaged_idle_exit_seconds` 600) — and serves the card's next run with the
first run's environment: that is why the plug-in reads the session's variables and nowhere else. It also writes
two lock files in the state folder of the user's own Hermes unless `HERMES_GATEWAY_LOCK_DIR` names another: the
adapter sets it, to the folder `locks` of the card's state, **for a run without a sandbox only** — in the
sandbox they land in the empty home and end with it. What else a gateway without a sandbox writes outside its
home was not traced; Python's bytecode lands in the code's folder (`-B` would keep it, not run).

## The lead

The lead is the user's own Hermes, on the host, on **the user's own home**: `hermes`, with `--resume <id>` when
the board knows the session, the board's address and token, and the lead's prompt in
`HERMES_EPHEMERAL_SYSTEM_PROMPT` — Hermes's variable for the prompt of one session. On the one-shot client its
text is at the end of the system message (X2, point 5); **the interactive screen reads the variable the same
way and was not run** (it needs a person at a terminal). Nothing names the tool's home. The one file the tool
writes is `<home>/lead/PROMPT.md`, which the session is told to read when the variable did not arrive.

**The hook is the user's to add**: the tool writes nothing into the user's own `config.yaml`. The assistant
shows three lines, and the user puts them there:

    hooks:
      pre_llm_call:
        - command: wzdr lead hook turn --format hermes

Hermes runs a hook of the configuration only **once the user accepted it**: at a terminal it asks once;
`hooks_auto_accept: true` and `HERMES_ACCEPT_HOOKS=1` are the two other ways (read in its code, not run). It
hands the hook the session's `session_id`, which is how the board learns it; the hook's working folder is the
gateway's, not the session's. A lead whose hook was not accepted still works, but its session is not resumed
and it learns the board's news only by `wzdr wait`.

## What is not established

| What | Why |
|---|---|
| The launcher (`hermes`) under the three variables, on a new home | its own text may write in the installation's folder; the adapter uses the interpreter |
| Which setting of Hermes holds a discarded session five minutes | not looked for: the hold ends by itself |
| `agent.auto_recovery_cycles`, `hooks_auto_accept`, `HERMES_ACCEPT_HOOKS`, the file `.no-bundled-skills` of a home | read in Hermes's code, not run |
| The interactive screen: the prompt of one session, the hook's consent asked at a terminal | a person at a terminal |
| A login by a browser copied to a card's home | the trials used a key |
| A role's reasoning effort | no flag; Hermes keeps it in its configuration |
