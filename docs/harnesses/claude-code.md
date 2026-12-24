# The Claude Code adapter

`crates/wzdr-harness/src/claude.rs`, harness id `claude-code`. The shape every adapter follows is in
[README.md](README.md); the design is §10.4 of the plan of I1. The measures
(`M…`) were run with Claude Code 2.1.341; « acceptance » is the real run of the increment's closing, with 2.1.346.
Their reports are [not published](../decisions/2026-12-22-the-plans-are-not-published.md), what they
showed is said here.

## Logging in

The agents never use your own `~/.claude`: the tool has its own state folder,
`<home>/harness/claude-code`, handed to the program as `CLAUDE_CONFIG_DIR`. `<home>` is `WZDR_HOME`.

**Mode `config_dir`** (the default). Log in once, for the tool:

    wzdr harness login claude-code

This runs `claude auth login` with `CLAUDE_CONFIG_DIR` set to the state folder (M12 ran a session on such a
login).

**Mode `token_file`.** Make a long-lived token with `claude setup-token` (it needs a subscription), keep it in
`<home>/harness/claude-code/token`, readable by you alone (`chmod 600`), and set in `<home>/config.toml`:

    [harness.claude-code]
    auth = "token_file"

The token reaches a session as `CLAUDE_CODE_OAUTH_TOKEN` in its environment only, never in its arguments.
A session of this mode has not been run: the command exists in 2.1.341 (M7), nothing more is measured.

**The credential is inside the agent's sandbox** in both modes — the harness runs there — and the agent's
shell can read it. A dedicated login is what makes it revocable without touching yours. The token file sits in
the state folder, which the sandbox mounts read-write.

The harness is shown unavailable, with « run `wzdr harness login claude-code` », until the state folder holds
the login (`.credentials.json`) or, in mode `token_file`, a token.

The program is the one set in `[harness.claude-code] program` (a path or a name), else `claude` on the `PATH`.

## What the adapter does

A line is proved by the measure it cites; « assumption » means no run has shown it.

| | | Proof |
|---|---|---|
| Fresh session | `claude -p --input-format stream-json --output-format stream-json --verbose --session-id <uuid v4> --permission-mode bypassPermissions --strict-mcp-config --append-system-prompt <role prompt> [--model <m>] [--effort <e>] --tools <list> --allowedTools <list> --disable-slash-commands --settings <json>`, the first message on stdin | M4, M12. The whole line, its last four flags included, ran logged in and sandboxed (acceptance, fact 1) |
| Resumed | `--resume <session>` in place of `--session-id` | M6 |
| Message | one line on stdin: `{"type":"user","message":{"role":"user","content":<text>}}` | M4.1 |
| Start | the first `system`/`init` line names the session; it comes again at each turn | M4 |
| Steps | each `text` of an `assistant` line is `Says`, each `tool_use` a `Does` (a command keeps the agent's own words for it, `description`), each `tool_result` of a `user` line an `Answers`. A line with a `parent_tool_use_id` is a sub-agent's and gives none | M4; a recorded session, `tests/fixtures/claude/recorded.jsonl` |
| Turn end | a `result` line. One with `num_turns: 0` is ignored | M4.2, M6 |
| Not logged in | an `assistant` line with `error: "authentication_failed"` → `AuthFailed` | M4.4 |
| Usage | the last `result`'s `usage` and `total_cost_usd` minus `ParseState::cost_before` (clamped at 0), so each run records the process's own cost from this version; rows recorded by an earlier version counted the whole session | M4.3, V3 |
| Rate limit | `rate_limit_event.rate_limit_info`: `status`, `resetsAt` in epoch seconds; also emits `SessionEvent::Quota` for each member of `unifiedWindows` (`utilization`, `resetsAt`, `status`), or without it one named by `rateLimitType` with no share | M4 (the shape, status `allowed`), V3 |
| Limit reached | a status that does not start with `allowed`, then an erroring `result` → `UsageLimit` with the reset instant. `allowed_warning` is not a limit. Any other erroring `result` → `ApiError` | **assumption (U3)**: a limit cannot be provoked; record the first real one here |
| Permission mode | `bypassPermissions` in a sandbox; without one, `auto` | M12; M14 |
| Credentials | never your own `~/.claude`: mode `config_dir` (default) or `token_file`, see « Logging in » | `config_dir`: M12, M13. `token_file`: the command exists (M7), **not run** |
| Needs in the sandbox | the resolved binary read-only at `/opt/claude/claude`; the state folder read-write at its own path; `CLAUDE_CONFIG_DIR`; the network | M7, M12, M15 |
| Two sessions on one state folder | supported | M13. One session alone refreshed an expired login from inside the sandbox (acceptance); two sessions refreshing at the same moment is not measured (U10) |
| Lead | `claude --settings <home>/lead/claude-settings.json --append-system-prompt <lead prompt> [--resume <session>]`, on the host, with `WZDR_URL` and `WZDR_TOKEN` (the lead's) in its environment; the settings hold one `Stop` hook | M5 (the hook); an interactive session woken by its background command is U4, not made at the closing either (acceptance, « Left to make ») |

## What an agent's session is allowed

The account behind a dedicated login brings its own tools, synced skills and memory (M12). A run narrows them.

| Choice | How | Proof |
|---|---|---|
| Built-in tools: `Bash`, `Read`, `Edit`, `Write`, `Glob`, `Grep`; the `researcher` role adds `WebSearch` and `WebFetch`. No scheduling, remote or agent tool | `--tools` restricts what exists; `--allowedTools`, same list, lets them run without a prompt under `auto` | the `init` line of every session of the acceptance lists those six and no other. A call under `auto`: **assumption** — every session of the acceptance was sandboxed |
| No skill of the account | `syncClaudeAiSkills: false`, `--disable-slash-commands` | 0 skill and 0 slash command on the `init` line, and no file written under the state folder's `skills/` or `synced/` by six processes (acceptance). The account's agents and built-in plugins are still listed; no tool starts an agent |
| No memory shared between the agents of a project | `autoMemoryEnabled: false` | no folder for the repository under the state folder's `projects/` after six processes (acceptance); the sessions of M12 each left one |
| No `Co-Authored-By` trailer | `includeCoAuthoredBy: false`, empty `attribution` | M14 saw the trailer on four commits of five; with the setting, none of the three commits of the acceptance carries it |
| A refused permission is not a success | a `result` with `permission_denials` is a failed turn; the process then ends as `Blocked`, even after a later clean turn or a failed one (not after a refused login or a limit): `tool` names the refused tools, `reason` is the `message` of the first `system`/`permission_denied` line, else a fixed sentence ([decision](../decisions/2026-12-11-blocked-end.md)) | M14 (`success` with the denials listed, one `permission_denied` line a refusal) |
