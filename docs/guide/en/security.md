# Security

This page summarizes what a sandboxed agent can see, what the sandbox intentionally leaves open, and where credentials and tokens live. For the full specification, read the [security reference](../../security.md).

```figure
security-schema
```

## What an agent sees

Headless agents run inside a sandbox (`bubblewrap` on Linux; experimental `sandbox-exec` on macOS, not yet verified). Starting from an empty filesystem and cleared environment, the sandbox mounts only what the card needs:

- **System paths** (`/usr`, `/etc`, `/bin`, `/sbin`, `/lib`, `/lib64`), read-only, plus a fresh `/proc`, `/dev`, and in-memory `/home/agent`.
- **The card's repository**, read-only, with `.env*` files at its root masked to read empty (other projects and additional repositories of the same project are **not** mounted).
- **The card's worktree**, private object store, and branch ref, read-write for work runs (review runs get a separate disposable worktree).
- **Context, temporary, work, and steer folders** for that run, plus the project's deliverables (read-only) and `/opt/wzdr/bin/wzdr`.
- **The harness binary and dedicated state folder**, plus any `[[sandbox.mount]]` and `[sandbox.env]` configured in `<home>/config.toml`.

Your personal home folder, other projects' repositories, `<home>/token`, `<home>/lead.token`, and host Unix sockets (such as D-Bus or container sockets) are absent.

```figure
security-graph
```

## What the sandbox leaves open

The sandbox limits what an agent mistake can damage, **not** a determined hostile program with network access:

- **Network is all or nothing.** A role has `host` or `none`. With `host` (required by all three real harnesses), an agent can reach the internet and any service listening on host loopback (`127.0.0.1`).
- **The dedicated harness credential is inside the sandbox.** Because the harness CLI runs inside the sandbox, the agent's shell can read the tool's dedicated login or API key.
- **Shared card branches folder.** Agents can read other live cards' object stores and technically touch sibling `card/*` refs, though merges only take the validated commit onto `main`.
- **Project check commands and git hooks.** The merge queue runs your project's verify command in a sandbox with network access; repository git hooks run inside the agent's worktree sandbox on commit.
- **Run logs and host process list.** Run logs (`<home>/runs`) keep the harness's stdout and are readable only by `user` and `lead`. Environment variables (including `WZDR_TOKEN`) are passed via file descriptor on Linux rather than command-line arguments so other host users cannot read them in `ps`.

## Where the credentials are

| Credential | Location | Who can read it |
|---|---|---|
| **User token** | `<home>/token` (`0600`), SHA-256 hashed in SQLite | Only `user`; a browser page never holds it: `wzdr open` signs the browser in with a session its tabs share; desktop shell passes it over Tauri IPC. |
| **Lead token** | `<home>/lead.token` (`0600`) | Passed to the lead's terminal (`WZDR_TOKEN`); the lead runs unsandboxed on the host. |
| **Run token** | `WZDR_TOKEN` in the sandboxed run's environment | Issued on claim, scoped to that run's card, and revoked when the run ends. |
| **Harness logins** | `<home>/harness/<id>/` | Dedicated to wzdr (`wzdr harness login <id>`); revoking them leaves your personal logins untouched. |

Agent tokens receive `403` on user/lead endpoints (`/api/home`, `/api/logbook`, `/api/notes`, `/api/setup`, `/api/ops/*`, `/api/config`, and run logs).

**A link to a local preview cannot take your session.** Your browser hands the board's cookie to every server of `127.0.0.1`, an agent's included; that cookie alone opens nothing, because the page adds a proof that only the board's own address can read. « Sign out » closes the session in every tab.

## Read next

- [Security reference](../../security.md) — full mount table, `bwrap` command construction, macOS caveats, and Markdown link rules.
- [Harnesses](harnesses.md) — per-harness credential files and isolation details.
- [macOS checklist](../../macos.md) — what remains to be verified on macOS.
