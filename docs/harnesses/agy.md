# The Antigravity (`agy`) adapter

`crates/wzdr-harness/src/agy.rs`, harness id `agy`. The shape every adapter follows is in
[README.md](README.md); the design is §10.4 of the plan of I3. What this page calls
« measured » is the measure Q2 and the experiment X3, both run with `agy` **1.5.28** and bubblewrap 0.11.0; their
reports are [not published](../decisions/2026-12-22-the-plans-are-not-published.md), what they
showed is said here.

## Versions

The lowest version this adapter was measured on is **1.5.28** (`agy::MIN_VERSION`); an older one is shown
« unavailable: needs 1.5.28 ». Every fact below is of that version (GC30). `wzdr doctor` shows the version
found.

## State and login

`agy` finds its state by `HOME`. Inside the sandbox, the adapter creates three folders under
`<home>/harness/agy/home` (`agy::STATE_DIR`) and binds them read-write under `/home/agent`:

- `.gemini` — the only folder `agy` actually writes (credentials, conversations, transcripts, cache, logs);
- `.config/antigravity` and `.cache/antigravity` — created by `run_needs` because bubblewrap refuses a mount
  whose host folder is missing (both stayed empty in X3).

**The login is kept in a file, with no session bus.** `wzdr harness login agy` creates `<home>/harness/agy/home`
and runs `agy login --no-browser` with `HOME` set to that folder, `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, and
`AGY_CLI_DISABLE_AUTO_UPDATE=true`. The credential lands in `.gemini/antigravity-cli/antigravity-oauth-token`
(mode `0600`), which `agy` refreshes in place inside the sandbox. No D-Bus session bus enters the sandbox
(GC26): sharing the bus would expose the user's desktop keyring and service manager.

The account's five-hour and weekly quota windows are shared with any other `agy` session signed in with the
same Google account.

## The probe

`probe` checks, in order:

1. `agy` in `PATH` (or `[harness.agy] program`).
2. `agy --version` (with `AGY_CLI_DISABLE_AUTO_UPDATE=true`), at least `1.5.28`.
3. `agy login --status` with `HOME=<home>/harness/agy/home`, `AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, and
   `AGY_CLI_DISABLE_AUTO_UPDATE=true`, bounded by the 10 s probe timeout.

**The status command calls the network.** On an offline machine it exits `1` just as when signed out, so any
non-zero exit reports both possibilities: « not signed in, or the sign-in could not be verified (the check
needs the network): run `wzdr harness login agy` ».

## Quota

`Harness::quota` runs `agy usage --json` on the tool's own login (`HOME=<home>/harness/agy/home`,
`AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`, `AGY_CLI_DISABLE_AUTO_UPDATE=true`, 10 s timeout) and passes its
stdout to `agy::parse_quota`. Each bucket yields one `QuotaReading` named by `id`, labelled `<family> — <window>`,
with `used = 1 - remaining_fraction` and `reset_at` parsed from `reset_time` as a UTC instant ending in `Z`
(absent or malformed instants yield `None`). `agy`'s own stream is not used for quota windows.

## The command and sandbox

Inside the sandbox, `agy` is mounted read-only at `/opt/agy/agy` (`agy::GUEST_PROGRAM`). `run_needs` writes
under `<run>/harness` (mounted read-only at its own path):

- `.agents/plugins/wzdr-steer/plugin.json` (`{"name": "wzdr-steer", "version": "1.0.0"}`)
- `.agents/plugins/wzdr-steer/hooks.json` (`PreInvocation` running `wzdr hook steer --format agy`, timeout 5 s)
- `bash-env` (sets `< /dev/null` when `[ -t 0 ]` and unsets `BASH_ENV`, so shell commands do not block reading
  the PTY `agy` allocates for them)
- `prompt.md` (the full prompt text)

The headless command is:

    /opt/agy/agy -p <text> --output-format stream-json --disable-slash-commands --add-dir <run>/harness \
      [--model <model>] [--effort <effort>] [--conversation <id>] [--dangerously-skip-permissions]

- `<text>` is the role prompt, a blank line, the adapter's sentence (warning the session to stop any
  long-running command it started), a blank line, and the message. Above `60_000` bytes (`agy::ARG_MAX`),
  `-p` receives the role prompt, the adapter's sentence, and a sentence pointing to `<run>/harness/prompt.md`.
- No `--print-timeout` is passed (see « A command left running » below).
- `stdin` is empty; the engine closes the pipe at once. **A session started by hand** (for a trial or script)
  must also be given a closed pipe on `stdin`: with `/dev/null` or an open stdin, a signed-out session waits
  60 s before exiting instead of failing in seconds.

## The stream

One JSON object per line on stdout (`--output-format stream-json`):

| Line | Read as |
|---|---|
| `{"event":"init","conversation_id":…}` | `Started` (recorded once per process; `permission_mode` is ignored) |
| `{"event":"step_update","step_update":{"state":"ACTIVE","step_type":"tool"\|"subagent","tool_name":…}}` | `Step::Does`: a command, a file read or written, a search, a page, a sub-agent; a tool with no words of its own is named |
| `{"event":"step_update","step_update":{"state":"DONE"\|"ERROR","step_type":"tool"\|"subagent",…}}` | `Step::Answers`; a command failed when its output says `Command exited with code` other than 0, any other tool when it says so |
| `{"event":"step_update","step_update":{"step_type":"agent_response","text_delta":…}}` | `Step::Says`, the words as they come |
| `{"event":"step_update","step_update":{"state":"DONE","step_type":"agent_response","usage":{…}}}` | `Usage`: summed across `agent_response` lines of this process (`input_tokens`, `output_tokens`, `cache_read_tokens`; no `thinking_tokens`, no cost) |
| Other `step_update` lines (`user_input`, `system_message`, `error_message`) | nothing |
| `{"event":"result","result":{"status":"SUCCESS"\|"ERROR",…}}` | `TurnEnded` (`ok` when `status == "SUCCESS"` and `denied_actions` is absent or empty) |

**What `Usage` counts and lacks.** The `result` line's `usage` counts the *entire conversation* across resumes,
so the adapter ignores it and sums each `agent_response` `DONE` line for the current process. A sub-agent
appears only as a single `step_update` of type `subagent` (`ACTIVE` then `DONE`): its tool calls and model
tokens are not emitted on stdout, so `Usage` does not include them.

**A refused tool** still exits `0` with `status: "SUCCESS"` and an empty response, but carries a non-empty
`denied_actions` array on `result`. The adapter marks the turn `ok: false` and `end` classifies it as
`Blocked` (joining distinct `action` names with `, `, reason `"nobody was there to grant the permission"`).

**`ERROR` results and `end` order.** `end` classifies in order:
1. `AuthFailed` (`error` contains `authentication`, case-insensitive)
2. `UsageLimit` (`error` contains `quota`, `resource_exhausted`, or `429`; any `Resets in <duration>` is
   added to `ParseState::now`)
3. `Blocked` from `denied_actions`
4. `Blocked` with tool `"session"` when `error` starts with `conversation` and no `init` was seen
5. `ApiError` (first line of `error`; `finished_reason: "interrupted"` sets no error)
6. `Completed` (exit `0` with `turns > 0`)
7. `Crashed` otherwise

## A conversation that is gone

On `agy` **1.5.28**, saved conversations live at
`<home>/harness/agy/home/.gemini/antigravity-cli/conversations/<id>.db` (a fact of 1.5.28, GC30). Passing
`--conversation <id>` when the file is missing exits `1` with no `init` and `"conversation \"<id>\" not found"`.
Before launching:

- In the sandbox, `--conversation <id>` is passed only if that `.db` file exists (and `<id>` contains only
  ASCII letters, digits, and `-`).
- Outside the sandbox, `--conversation <id>` is passed *unless* that `.db` file exists in the tool's sandbox
  state.
- Whenever a requested resume falls back to a new session, `<text>` prepends
  `Read <context_dir>/prompt.md first: it is your card, as this run was told of it.` before the message.

## A command left running

In `-p` mode without `--print-timeout`, `agy` waits indefinitely after the model finishes for any background
command still running. Passing `--print-timeout` bounds the *entire* run, not just the idle wait. Therefore
the adapter omits `--print-timeout` and instructs the model in every prompt to stop any long-running command
(servers, watchers) before ending its turn.

## The plug-in and steering

`capabilities()` declares `Steer::InboxFile`, `resume: true`, `usage: true`, `needs_network: true`, and
`encode_message` returns empty bytes. Before each model call, `agy` runs `wzdr hook steer --format agy` via
the `PreInvocation` hook loaded from `--add-dir <run>/harness`. The hook drains `WZDR_INBOX` only for the
root conversation (`rootConversationId` absent, empty, or equal to `conversationId`) and fails silently
(exits `0` with `{}`) on any error so it never breaks the session.

## A run without a sandbox

When `RunContext::sandboxed` is `false`, `agy` runs directly on the host using the user's own `HOME`, state,
and keyring login (`AGY_CLI_FORCE_FILE_TOKEN_STORAGE` is not set, and `--dangerously-skip-permissions` is
omitted). `agy` enters its automatic mode (even though `init` still reports `permission_mode: "request-review"`):
edits in the workspace and shell commands are auto-approved, while actions outside the workspace are denied
and end the turn as `Blocked`.

## The lead

`lead` launches the user's own `agy` on the host with `-i <prompt>`, `--conversation <id>` when resuming, and
`--add-dir <home>/lead/agy`, writing `.agents/plugins/wzdr-lead/plugin.json` and `hooks.json` (`Stop` hook
running `<hook_command> --format agy`) under `<home>/lead/agy`. No `HOME` override or file-token variable is set.

## What is not established

| What | Why |
|---|---|
| Sub-agent token usage | Not emitted on `agy` stdout; covered in I4 consumption work |
| Automatic mode prompts outside the sandbox beyond file writes outside the workspace | Only two actions were tried in X3 |
| Exact `Resets in <duration>` wording on 1.5.28 (including hours) | Quota exhaustion is not triggered on purpose; fixture wording is from an earlier version |
| Model-side 500 or overloaded failure shapes | None occurred during X3 |
