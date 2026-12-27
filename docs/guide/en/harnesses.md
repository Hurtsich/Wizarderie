# Harnesses

This page compares the three harness adapters shipped with wzdr — `claude-code`, `hermes`, and `agy` — and links to each adapter's reference page. Each runs inside the sandbox on a login dedicated to the tool, separate from your personal sessions.

```figure
harnesses-schema
```

## The three, side by side

| | `claude-code` | `hermes` | `agy` |
|---|---|---|---|
| **Login command** | `wzdr harness login claude-code` | `wzdr harness login hermes` | `wzdr harness login agy` |
| **Lowest version measured** | 2.1.341 | 0.23.6 | 1.5.28 |
| **Credential in `<home>`** | `<home>/harness/claude-code` (`.credentials.json` or `token` in `token_file` mode) | `<home>/harness/hermes/home` (copied per card to `cards/card-<id>/home`) | `<home>/harness/agy/home` (`.gemini/antigravity-cli/antigravity-oauth-token`) |
| **Follow-up messages** | `Steer::Stdin` (written to open input pipe) | `Steer::InboxFile` (plugin reads `<run>/steer/inbox` after each tool call) | `Steer::InboxFile` (plugin reads `<run>/steer/inbox` before each model call) |
| **Process lifecycle** | Single process for the whole run | Exits after each turn; resumed for nudges | Exits after each turn; resumed for nudges |
| **Session resume** | Yes | Yes (a turn that was cut is discarded first) | Yes (when conversation remains) |
| **Usage & cost** | Tokens and the run's own cost | Tokens only (cost is unknown) | Tokens of root conversation only (cost is unknown) |
| **Quota windows** | From `rate_limit_event` in the output stream | None | Polled via `agy usage --json` |
| **Network required** | Yes (`host`) | Yes (`host`) | Yes (`host`) |

Check which harnesses are installed, recent enough, and logged in on your machine with:

```sh
wzdr doctor
wzdr harness list
```

```figure
harnesses-graph
```

## What each can and cannot do

- **Sandbox isolation:** all three run inside the sandbox when the role has `sandbox = enforced`. None of your personal `~/.claude`, `~/.hermes`, or user `agy` state is mounted.
- **Steer delivery:** `claude-code` receives messages directly on stdin (`written`; `queued`, or not delivered, when the session does not read for five seconds). `hermes` and `agy` receive messages through `<run>/steer/inbox` (`queued`), picked up at the next tool or model call; any message still in the inbox when a run ends is journaled as not delivered.
- **Another provider or key for Hermes:** the login asks for a provider and a model only when the tool's home of Hermes has none, so a second login does not ask again. Remove `<home>/harness/hermes/home/config.yaml`, then run `wzdr harness login hermes` in a terminal: Hermes's own screen opens.
- **Lead watch:** waking the interactive lead session automatically via its watch has not yet been verified across all three harnesses in a live trial.
- **Cross-harness review:** with at least two available harnesses and `review.cross_harness = require`, every card is reviewed by a different harness than the one that authored it.

## Consumption and quota windows

- Quota readings are polled at most once every 30 minutes (`QUOTA_POLL_SECS = 1800`) and only for harnesses that ran in the last 24 hours (`QUOTA_IDLE_SECS = 86400`).
- A reading that cannot be parsed leaves the previous reading in place with its age rather than clearing it.
- In **Settings -> Consumption** (and `wzdr ops consumption`), harnesses that do not report cost (`hermes`, `agy`) appear with cost **unknown**, never `0`.

## Reference pages

- [Claude Code adapter](../../harnesses/claude-code.md) — CLI flags, `config_dir` vs `token_file`, tool restrictions.
- [Hermes adapter](../../harnesses/hermes.md) — committed environment, per-card homes, `settings.sum`, steer plugin.
- [Antigravity (`agy`) adapter](../../harnesses/agy.md) — file token storage, `PreInvocation` hook, `agy usage --json`.
- [Harness adapters overview](../../harnesses/README.md) — the `Harness` trait and built-in `fake` / `fake-oneshot` harnesses.

## Read next

- [Security](security.md) — where each harness's credential lives inside the sandbox.
- [Settings and operations](settings-and-operations.md) — viewing harness status, quota windows, and consumption.
- [First steps](first-steps.md) — logging in a harness with `wzdr setup`.
