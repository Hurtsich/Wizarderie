# Configuration

Two places hold what you can change: the **settings** (in the board's database, applied at once) and **`config.toml`** (read when the server starts).

```figure
config-schema
```

## Settings

Change one in **Settings → General** or from the terminal (only you can):

```sh
wzdr setting list
wzdr setting set dispatcher.max_runs 4
```

| Key | Default | Meaning |
|---|---|---|
| `dispatcher.paused` | `off` | stop starting work and review runs |
| `dispatcher.max_runs` | `3` | work and review runs at once |
| `run.max_secs` | `10800` | time limit of a run |
| `merge.verify_max_secs` | `3600` | time limit of the check before a merge |
| `runs.keep_days` | `30` | how long run logs are kept |
| `delegation` | `on` | the lead may validate approved cards |
| `review.cross_harness` | `prefer` | `off`, `prefer`, `require` |
| `lead.project` | empty | the lead's default project (empty: the first) |
| `ui.language` | empty | `en`, `fr`, or empty for the system's |
| `ui.theme` | empty | `auto` (empty), `light`, `dark` |
| `ui.location` | empty | `latitude,longitude`, for the automatic theme; never sent anywhere |

## config.toml

It lives in `<home>`. A section left out keeps its default.

```toml
config_version = 2

[server]
port = 7717

[lead]
harness = "claude-code"

[sandbox]
mount = [{ path = "~/.cargo/bin", access = "ro" }]

[sandbox.env]
CARGO_TERM_COLOR = "never"

[harness.claude-code]
auth = "config_dir"

[forge]
program = "gh"
```

| Key | Meaning |
|---|---|
| `config_version` | format of the file; an older one is migrated, the original kept |
| `server.port` | port on `127.0.0.1` |
| `lead.harness` | harness of the lead |
| `sandbox.mount` | extra folders the sandbox sees (`path`, `access`: `ro` or `rw`) |
| `sandbox.env` | variables set in the sandbox |
| `harness.<id>.program` | path of the harness's program |
| `harness.<id>.auth` | `config_dir` or `token_file` |
| `forge.program` | the forge's program, else `gh` |

```figure
config-graph
```

**Settings → Configuration** shows what the server read, and says when the file has changed since.

## Variables

| Variable | Meaning |
|---|---|
| `WZDR_HOME` | the home folder (default `~/.local/share/wzdr`) |
| `WZDR_URL` | the server a command talks to |
| `WZDR_TOKEN` | the token it speaks with (default: the user's, from `<home>/token`) |
| `WZDR_LANG` | `fr` puts the command line in French |

## The fields of a role

| Field | Values |
|---|---|
| `duty` | `work` or `review` |
| `harness` | `claude-code`, `hermes`, `agy` |
| `model`, `effort` | empty: the harness's own |
| `prompt`, `skills` | what the run is told |
| `max_instances` | runs at once |
| `network` | `host` or `none` |
| `sandbox` | `enforced` or `off` |

## Read next

- [Settings and operations](settings-and-operations.md) — the pages of **Settings**.
- [Security](security.md) — what mounts and network open.
