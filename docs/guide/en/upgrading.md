# Upgrading

This page explains how to upgrade `wzdr` on an existing home folder, what is migrated automatically, what you manage yourself, and how to back up and restore the board. Full details live in the [upgrading reference](../../upgrading.md).

```figure
upgrade-schema
```

## A new binary on the same home

Stop the running server, replace the `wzdr` binary, and start the server again on the same `<home>` (`WZDR_HOME`, by default `~/.local/share/wzdr`):

```sh
wzdr stop
# replace the wzdr binary on your PATH
wzdr serve --detach
```

`wzdr stop` ends active runs cleanly first; on startup, the new server launches their cards again, each in the session it was in — a Hermes run stopped during its very first turn too: Hermes prints its session's id from the start, and the board keeps it as soon as it is there. Hermes also holds a session cut in the middle of a turn for five minutes, during which its run prints nothing.

**From 0.3.0, if you use Hermes:** run `wzdr harness login hermes` once after the upgrade. Until then Hermes is shown as unavailable and its cards wait. The provider and the key you chose are kept.

```figure
upgrade-graph
```

## What is upgraded for you

Before the server starts listening, three parts of `<home>` are checked and upgraded automatically:

- **The database (`wzdr.db`).** If pending migrations exist on a non-empty database, `wzdr` first copies the database to `<home>/backups/wzdr-before-<number>-<instant>.db`, then applies each migration in its own transaction. Check the current schema number with `wzdr status`.
- **The configuration (`config.toml`).** Older `config_version` files are migrated to the current format, keeping the original file beside it as `config.toml.v<old>.bak`.
- **Embedded skills (`<home>/skills/`).** Unedited skills are updated in place. If you edited a skill, your file is kept untouched, the new version is written beside it as `SKILL.md.new`, and the lead is notified. Custom skills you added are never touched.

## What is not

- **The desktop application.** Rebuild it from the repository alongside the new `wzdr` binary.
- **Harnesses.** `claude-code`, `hermes`, and `agy` are upgraded independently; `wzdr doctor` warns if an installed harness is older than the minimum version tested by its adapter.
- **Dedicated harness logins.** Renew expired logins with `wzdr harness login <id>`.
- **Project repositories.** Nothing is modified in your repositories besides `.worktrees/` during active cards.

## A backup by hand

Never copy `wzdr.db` directly while SQLite WAL mode is active, as recent writes may sit in `wzdr.db-wal`. Always use `wzdr backup` (works whether the server is running or stopped):

```sh
wzdr backup
```

This writes a consistent snapshot to `<home>/backups/wzdr-manual-<instant>.db`. Unlike daily backups (which keep the last 14), manual backups are never pruned automatically.

## Going back

To restore any backup file, stop the server first, run `wzdr restore`, and start the server again:

```sh
wzdr stop
wzdr restore /path/to/backup.db
wzdr serve --detach
```

`wzdr restore` saves the current database to `<home>/backups/wzdr-before-restore-<instant>.db` before replacing it. To roll back to an older `wzdr` version, restore the `wzdr-before-<number>-…` backup created before the upgrade and put the older binary back before starting the server.

## Read next

- [Upgrading reference](../../upgrading.md) — migration list, error messages, and `e2e_upgrade.rs` fixtures.
- [CLI reference](../../cli.md) — `wzdr backup`, `wzdr restore`, and `wzdr skills`.
- [First steps](first-steps.md) — setting up a new home from scratch.
