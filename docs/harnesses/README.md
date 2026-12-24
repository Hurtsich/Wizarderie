# Harness adapters

A harness adapter (`crates/wzdr-harness`) tells the engine **how to start** an AI agent CLI and **how to read** its output stream. It never spawns processes, opens pipes, or builds sandboxes on its own — the engine's supervisor owns all process management, sandboxing, and termination.

Every adapter implements `wzdr_harness::Harness` (`Send + Sync`) and is registered in `HarnessSet` (`HarnessSet::standard` holds `claude-code`, `hermes` and `agy`, each with [its own](claude-code.md) [page](hermes.md) [here](agy.md), plus `fake` and `fake-oneshot` when enabled).

## The twelve methods of `Harness`, and four with a default

Below is each method of `Harness` in declaration order, walked through with `FakeHarness` (`crates/wzdr-harness/src/fake.rs`, `id = "fake"`) as the reference example.

### 1. `fn id(&self) -> &'static str`

Returns the stable harness identifier matching `roles.harness` (for example `"claude-code"` or `"fake"`).

In `FakeHarness`: returns `"fake"`.

### 2. `fn probe(&self, host: &HostEnv) -> Probe`

Checks whether the harness binary and login state are usable on `host` (`home`, `self_exe`, `path`, `program_override`, `auth_mode`). Never returns an error: any problem goes into `Probe { available: false, version: None, detail }`.

In `FakeHarness`: always returns `available: true` with the crate version and `"built-in fake harness"`, because `wzdr fake-agent` is compiled into `wzdr` itself.

### 3. `fn capabilities(&self) -> Capabilities`

Declares what the harness supports so the engine degrades gracefully instead of branching on `id`:

- `steer`: `Steer::Stdin`, `Steer::InboxFile`, or `Steer::None` (fallback: comment only).
- `resume`: whether `RunContext::resume` can continue a prior session.
- `usage`: whether `parse` emits token/cost `SessionEvent::Usage` updates. Its `input_tokens` hold **no** token of the cache: a run's total is the sum of the four counts.
- `needs_network`: whether roles using this harness must have network access (`Network::Host`).

In `FakeHarness`: `Steer::Stdin`, `resume: true`, `usage: true`, `needs_network: false`.

### 4. `fn sandbox_needs(&self, host: &HostEnv) -> SandboxNeeds`

Returns the host mounts (`Mount`), environment variables, and `network` requirement that the harness itself needs inside a sandbox (beyond the repository, worktree, git mounts, and `/opt/wzdr/bin/wzdr` that `wzdr-engine` already provides).

In `FakeHarness`: returns empty `mounts`, empty `env`, and `network: false`, because the engine mounts `self_exe` at `/opt/wzdr/bin/wzdr` for every sandboxed run.

### 5. `fn inject(&self, run: &RunContext) -> Result<(), HarnessError>`

Writes any harness-specific files under `run.run_dir` before launch (beyond the generic `<home>/runs/<run>/context/` folder written by the engine).

In `FakeHarness`: returns `Ok(())` without creating extra files.

### 6. `fn launch(&self, run: &RunContext, host: &HostEnv) -> Result<CommandSpec, HarnessError>`

Builds the headless `CommandSpec { program, args, env, stdin }` for a fresh run (`run.resume == None`) or a resumed run (`run.resume == Some(session)`). Note:

- `stdin` is written once at startup. For `Steer::Stdin` the pipe then stays open for follow-up steer messages and nudges; for any other transport it is closed at once: a program that reads its input to its end must not wait for ever.
- When `run.sandboxed` is `true`, `program` must be the guest path visible inside the sandbox (not an unmounted host path).

In `FakeHarness`: runs `/opt/wzdr/bin/wzdr` when `run.sandboxed` is `true` and `host.self_exe` when `false`, with arguments `["fake-agent"]` (plus `["--resume", session]` when `run.resume` is `Some`), `run.env`, and empty initial `stdin`.

### 7. `fn encode_message(&self, text: &str) -> Vec<u8>`

Encodes a user/lead follow-up message or supervisor nudge for the transport declared in `capabilities().steer`.

In `FakeHarness`: serializes `{"text": <text>}` as a single JSON line terminated by `\n`.

### 8. `fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent>`

Parses one line of stdout from the running process into zero or more normalized `SessionEvent`s and updates `state` (`session`, `usage`, `last_error`, `limit_reset_at`, `turns`, `scratch`). Malformed or unrecognized lines must return `Vec::new()` without panicking.

**What a session does is a `SessionEvent::Step`** (`wzdr_core::transcript::Step`), the same three for every harness: `Says` (words; `more` when they continue the last ones), `Does` (an `Action` — `Runs`, `Reads`, `Edits`, `Searches`, `Browses`, `Uses` for a tool the adapter does not know — and the id its answer names) and `Answers` (that id, the output, and whether it went well). The live line of a card at work and the readable thread of a run are drawn from these alone, so a harness's format never reaches the page. `Action::runs` tells what a command is for (the tests, a commit, the board) from its words.

A recorded session of each harness is in `crates/wzdr-harness/tests/fixtures/<id>/recorded.jsonl`, cleaned of any name and path of a machine, with the thread it gives beside it (`recorded.txt`); `WZDR_WRITE_RECORDED=1 cargo test -p wzdr-harness --test recorded` writes the threads again, to be read before they are committed.

Important conventions on `ParseState`:

- `session`: record the first `Started` session id.
- `usage`: `SessionEvent::Usage` values are **cumulative per process**, so `state.usage` is replaced, never summed. When `state.cost_before` is set, an adapter whose `total_cost_usd` is the session's total subtracts it (clamped at 0).
- `rate_limit` / `error`: record `state.limit_reset_at` (when rate-limited) and `state.last_error` so `end` can classify the exit accurately; `SessionEvent::Quota` reports individual quota windows as they arrive.

In `FakeHarness`: reads lines prefixed by `FAKE_EVENT_PREFIX` (`"wzdr-fake "`) followed by a JSON object with `"event"` in `"started"`, `"activity"`, `"says"` (`text`), `"runs"` (`id`, `command`), `"edits"` (`id`, `path`), `"answers"` (`id`, `output`, `ok`), `"turn_ended"`, `"usage"`, `"rate_limit"`, `"quota"` (`name`, optional `label`, `used`, `reset_at`, `status`), `"error"`, or `"blocked"` (`tool`, `reason`: a refused permission, after which the turns end `ok: false`). Lines without the prefix yield `Vec::new()`.

### 9. `fn parse_stderr(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent>`

Parses one line of **standard error** the same way. The engine hands the adapter both outputs, each line logged with the run; standard output is the story of a turn, while standard error carries what it does not: Hermes prints the session's id there as the session is made, before any line of standard output, so a first turn that is cut still leaves the board the id to resume. The default returns `Vec::new()`: a harness that says nothing of note on standard error needs no override.

In `Hermes`: a line `Session: <id>` (its first line, `hermes::session_of_error`) → `Started`.

### 10. `fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd`

Classifies the end of the process into `Completed`, `AuthFailed`, `UsageLimit`, `Blocked`, `ApiError`, or `Crashed` from `state` and `exit` (`code`, `signal`). `Blocked { tool, reason }` says a tool the session needed was refused: the agent's or the card's trouble, never retried as the machine's, where `AuthFailed` and `UsageLimit`, the provider's, come first.

In `FakeHarness`:

1. If `state.last_error` is set, maps `SessionError::Auth` → `AuthFailed`, `Limit` → `UsageLimit { reset_at: state.limit_reset_at, .. }`.
2. Else if a `blocked` line was read, `Blocked`; else an `Api` error → `ApiError`.
3. Else if `exit.signal.is_none() && exit.code == Some(0) && state.turns > 0`, returns `Completed` (or `ApiError` if the last turn ended with `ok: false`).
4. Otherwise returns `Crashed` with the exit code or signal detail.

### 11. `fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError>`

Builds the interactive command (`LeadSpec { program, args, env, files, resumed }`) for the lead's terminal on the host, wiring `lead.hook_command` (for example a stop hook that runs `wzdr lead hook stop`) into any generated configuration `files` and forwarding `lead.env` (`WZDR_URL`, `WZDR_TOKEN`).

In `FakeHarness`: returns `sh` echoing `lead.prompt` with `lead.env`, no extra `files`, and `resumed: lead.resume.is_some()`, which is enough to test lead session wiring without a real model CLI.

### 12. `fn login(&self, host: &HostEnv) -> Option<CommandSpec>`

Returns the foreground command run by `wzdr harness login <id>` to authenticate the tool's dedicated harness state directory, or `None` when the harness has no interactive login flow.

In `FakeHarness`: returns `None`.

## Five methods with a default

All five — `parse_stderr`, above, and these four — have a default body, so an adapter that needs none says nothing. The `FakeHarness` leaves all five.

### `fn chatter(&self, line: &str) -> bool`

Whether a line the harness wrote outside its stream says nothing to a reader: such a line is left out of the run's thread, where any other that is not of the stream is shown as it was printed. The default is `false`. The raw log keeps them all.

### `fn run_needs(&self, run: &RunContext, host: &HostEnv) -> Result<SandboxNeeds, HarnessError>`

What *this* run needs: `sandbox_needs`, and what is the run's own — the folder of a card's state, the file the command names. The default returns `sandbox_needs(host)`. The supervisor calls it **before each process** of the run (twice for a run that is resumed), **before `launch`**, and for a run without a sandbox too: its variables are applied there, its mounts are ignored. It may write under `run.run_dir` and under the harness's own folder (`<home>/harness/<id>`); `RunContext::first_message` is the prompt of *this* process, the nudge for a resumed one, while `inject` is called once.

### `fn card_state(&self, card: CardId, host: &HostEnv) -> Option<PathBuf>`

The folder the harness keeps for a card (a session, a home of its own). The default is `None`. The engine removes it where it removes the card's worktree and private object store (the card is merged, or archived with nothing left to lose), never while the card may run again, and **only if the path is under `<home>/harness`**: any other path an adapter names is refused and logged.

### `fn quota(&self, host: &HostEnv, now: Timestamp) -> Vec<QuotaReading>`

Reads the harness's quota windows using its own status command on the tool's own login. Never fails: what cannot be read is no reading. The default returns `Vec::new()`; the dispatcher calls it at most once per `QUOTA_POLL_SECS` (1 800 s) for available harnesses that ran within `QUOTA_IDLE_SECS` (86 400 s).

## The line the parser reads, and its clock

`ParseState::now` is the engine's clock at the line being parsed (set before each `parse` and each `parse_stderr`; an adapter reads no clock of its own). A harness that says « resets in 38m3s » adds the duration to it.

## The inbox of a run

A harness whose `capabilities().steer` is `Steer::InboxFile` is not told on its input: the board appends each message to a file, and a plug-in of the harness takes them before its next call of the model (`crates/wzdr-harness/src/steer.rs`).

- **The file** is `<run>/steer/inbox` (`steer::INBOX`), one JSON line a message, `{"text": …}`, made 0600. The supervisor makes it before the first process, mounts `<run>/steer` **read-write at its own path** in the sandbox, and names the file in `WZDR_INBOX` (`steer::INBOX_VAR`), with or without a sandbox. It is a folder because the plug-in takes the messages by **renaming the file and making an empty one at once**, so a line appended meanwhile lands in the new file.
- **Three writers, one function**: the user's or the lead's message (`message_run`) and the engine's own two sentences — « The card was frozen… », « The card left the state this run was for… » — all call `steer::append`. It writes under a lock, and only to the file that is still the inbox once the lock is held; a reader in another language takes the same lock on the renamed file (`flock`) before it reads, or it can miss a line whose writer had the file open.
- **`steer::drain`** takes every message, oldest first (rename, make an empty file, read, remove); a file that is not there holds nothing. **`steer::block`** is what a session is handed: `steer::HEADER` (« [From the board, while you work] »), a line, the messages a blank line apart; nothing for none.
- **What was never taken** is seen at the run's end (the file is not empty) and journaled as `run.message` with `delivered: false`.
- **One hidden command, in two formats,** makes a plug-in a few lines: `wzdr hook steer --format agy` reads the hook's payload on its input and prints `{"injectSteps":[{"userMessage":"<block>"}]}`, or `{}` for nothing, for no `WZDR_INBOX`, for an input that is not a JSON object, and for a sub-agent's call (its `rootConversationId` is not its `conversationId`: its messages are the root's, the inbox is left alone); `--format text` prints the block alone. Both exit 0 whatever happens: a hook that fails costs the session nothing.

## The second fake harness

`fake-oneshot` (`FakeOneShot`, `crates/wzdr-harness/src/fake.rs`) has `Steer::InboxFile` and `resume: true`, and its events are `fake`'s. Its process is `wzdr fake-agent --oneshot`: it reads its input to its end (and says `input: <n> bytes`), plays **one turn** of the script — a turn ends at each `turn` action — draining `WZDR_INBOX` at each step and printing what it read as an `activity`, ends the turn and leaves. The turns played are counted in a file of the run's temporary folder, which the processes of a run share: a process started with `--resume` plays the turn after the last one counted, and one started without it starts the launch's part over. So a run on it is delivered across two processes when the first ends its turn with nothing handed over — the nudge is the second process's first message.

## A harness that is registered and cannot run here

No adapter is a stub any more: `hermes` and `agy` were registered empty while their cards were written, and both are filled. What is left of that state is the general case — a role may name any registered harness, whether or not it can run on this machine. `wzdr harness list` and `wzdr doctor` then show it unavailable with the probe's sentence (not installed, older than the version the adapter was measured on, not logged in for the tool, or logged in without the settings a run needs (tracked by `settings.sum`) — Hermes's case: `not_configured`, a login begun and not ended, or made by an earlier version of the tool; the same command mends it), the cards of that role wait with the reason `harness_unavailable`, nothing is launched on it, and the step `roles` of the installation says which command mends it (`docs/workflow.md`, « The installation »).

## The three adapters side by side

| | `claude-code` | `hermes` | `agy` |
|---|---|---|---|
| Told while it works | on its input (`Steer::Stdin`) | through the run's inbox, by a plug-in after each tool call (`Steer::InboxFile`) | through the run's inbox, by a plug-in before each model call (`Steer::InboxFile`) |
| Its process | stays for the whole run | leaves after each turn; resumed once for the nudge | leaves after each turn; resumed once for the nudge |
| Resumes a session | yes | yes, a discard first | yes, when the conversation is still there |
| Usage | tokens and a cost (per-process difference) | tokens, no cost | tokens of the root conversation, no cost |
| Quota windows | from `rate_limit_event` in the stream | none | from `agy usage --json` (`Harness::quota`) |
| Kept for a card | nothing of its own | a home, `<home>/harness/hermes/cards/card-<id>` | nothing of its own: one state for the tool |
| Lowest version measured | see its page | 0.23.6 | 1.5.28 |

What each one's sandbox holds and what its credential is: [`../security.md`](../security.md), « What each harness's sandbox holds, and its credential ».

## Repository instruction files

The tool's own skills live under `<home>/skills` and are named in each run's first message. A repository's own instruction files are read by each harness on its own, as for any session — the tool neither writes nor hides them:

| Harness | Repository instruction files read by itself |
|---|---|
| `claude-code` | `CLAUDE.md`, `AGENTS.md` |
| `hermes` | `AGENTS.md` |
| `agy` | `AGENTS.md` |

## Adding a new adapter

1. Create `crates/wzdr-harness/src/<id>.rs`, implement `Harness` (`Send + Sync`), and register it in `HarnessSet::standard` (or via `HarnessSet::with` in tests).
2. Add offline unit tests under `crates/wzdr-harness/tests/<id>.rs` using hand-written fixtures (never real machine paths, session IDs, or credentials).
3. Document the adapter's CLI flags, stream format, sandbox needs, and login flow in `docs/harnesses/<id>.md`.
