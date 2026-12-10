# Harness adapters

A harness adapter (`crates/wzdr-harness`) tells the engine **how to start** an AI agent CLI and **how to read** its output stream. It never spawns processes, opens pipes, or builds sandboxes on its own — the engine's supervisor owns all process management, sandboxing, and termination.

Every adapter implements `wzdr_harness::Harness` (`Send + Sync`) and is registered in `HarnessSet` (`HarnessSet::standard` holds `claude-code`, plus `fake` when enabled).

## The eleven methods of `Harness`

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
- `usage`: whether `parse` emits token/cost `SessionEvent::Usage` updates.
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

- `stdin` is written once at startup, and the pipe stays open for follow-up steer messages and nudges.
- When `run.sandboxed` is `true`, `program` must be the guest path visible inside the sandbox (not an unmounted host path).

In `FakeHarness`: runs `/opt/wzdr/bin/wzdr` when `run.sandboxed` is `true` and `host.self_exe` when `false`, with arguments `["fake-agent"]` (plus `["--resume", session]` when `run.resume` is `Some`), `run.env`, and empty initial `stdin`.

### 7. `fn encode_message(&self, text: &str) -> Vec<u8>`

Encodes a user/lead follow-up message or supervisor nudge for the transport declared in `capabilities().steer`.

In `FakeHarness`: serializes `{"text": <text>}` as a single JSON line terminated by `\n`.

### 8. `fn parse(&self, line: &str, state: &mut ParseState) -> Vec<SessionEvent>`

Parses one line of stdout from the running process into zero or more normalized `SessionEvent`s and updates `state` (`session`, `usage`, `last_error`, `limit_reset_at`, `turns`, `scratch`). Malformed or unrecognized lines must return `Vec::new()` without panicking.

Important conventions on `ParseState`:

- `session`: record the first `Started` session id.
- `usage`: `SessionEvent::Usage` values are **cumulative per process**, so `state.usage` is replaced, never summed.
- `rate_limit` / `error`: record `state.limit_reset_at` (when rate-limited) and `state.last_error` so `end` can classify the exit accurately.

In `FakeHarness`: reads lines prefixed by `FAKE_EVENT_PREFIX` (`"wzdr-fake "`) followed by a JSON object with `"event"` in `"started"`, `"activity"`, `"turn_ended"`, `"usage"`, `"rate_limit"`, `"error"`, or `"blocked"` (`tool`, `reason`: a refused permission, after which the turns end `ok: false`). Lines without the prefix yield `Vec::new()`.

### 9. `fn end(&self, state: &ParseState, exit: ExitInfo) -> SessionEnd`

Classifies the end of the process into `Completed`, `AuthFailed`, `UsageLimit`, `Blocked`, `ApiError`, or `Crashed` from `state` and `exit` (`code`, `signal`). `Blocked { tool, reason }` says a tool the session needed was refused: the agent's or the card's trouble, never retried as the machine's, where `AuthFailed` and `UsageLimit`, the provider's, come first.

In `FakeHarness`:

1. If `state.last_error` is set, maps `SessionError::Auth` → `AuthFailed`, `Limit` → `UsageLimit { reset_at: state.limit_reset_at, .. }`.
2. Else if a `blocked` line was read, `Blocked`; else an `Api` error → `ApiError`.
3. Else if `exit.signal.is_none() && exit.code == Some(0) && state.turns > 0`, returns `Completed` (or `ApiError` if the last turn ended with `ok: false`).
4. Otherwise returns `Crashed` with the exit code or signal detail.

### 10. `fn lead(&self, lead: &LeadContext, host: &HostEnv) -> Result<LeadSpec, HarnessError>`

Builds the interactive command (`LeadSpec { program, args, env, files, resumed }`) for the lead's terminal on the host, wiring `lead.hook_command` (for example a stop hook that runs `wzdr lead hook stop`) into any generated configuration `files` and forwarding `lead.env` (`WZDR_URL`, `WZDR_TOKEN`).

In `FakeHarness`: returns `sh` echoing `lead.prompt` with `lead.env`, no extra `files`, and `resumed: lead.resume.is_some()`, which is enough to test lead session wiring without a real model CLI.

### 11. `fn login(&self, host: &HostEnv) -> Option<CommandSpec>`

Returns the foreground command run by `wzdr harness login <id>` to authenticate the tool's dedicated harness state directory, or `None` when the harness has no interactive login flow.

In `FakeHarness`: returns `None`.

## Adding a new adapter

1. Create `crates/wzdr-harness/src/<id>.rs`, implement `Harness` (`Send + Sync`), and register it in `HarnessSet::standard` (or via `HarnessSet::with` in tests).
2. Add offline unit tests under `crates/wzdr-harness/tests/<id>.rs` using hand-written fixtures (never real machine paths, session IDs, or credentials).
3. Document the adapter's CLI flags, stream format, sandbox needs, and login flow in `docs/harnesses/<id>.md`.
