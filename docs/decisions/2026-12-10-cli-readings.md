# What the plan left open for the binary

**Two decisions of the lead, beyond §13.3.**

- `wzdr request ask` requires `--kind` (`decision`, `trial`, `validation`): a question without its kind is
  a usage error, with no default. A `decision` takes 2 to 5 `--option`, which the rule of the server
  enforces (exit 1).
- `wzdr card comments <id>` is added, over `GET /api/cards/{id}/comments`.

**The server.**

- A server holds `<home>/serve.lock` for its whole life. That lock, and not the pid of `server.json`, says
  whether one runs: a file left by a killed server is never signalled. It is one more file than §3.4 lists.
- `--detach` gives the server a session of its own through the `setsid` program where there is one, and
  else (macOS) a process group of its own. `Command::setsid` is not stable in the pinned toolchain, and
  `libc::setsid` is `unsafe`, which GC1 keeps out of this crate. `stop` signals through the `kill` program
  for the same reason.
- `server.json` is written once the port is bound and before the engine starts: the engine reads the port
  there to tell the agents where the board is.
- No `config.toml` older than version 1 exists and `Config::parse` refuses every other: the migration is
  tested with a parser that makes up a version 0 (`src/serve.rs`), not through the released binary.

**`git` outside `wzdr-git` (GC2).** `wzdr doctor` runs `git --version`, and the fake agent runs `git add`
and `git commit` in its own worktree, where it plays the part of a model's shell. Neither is a git operation
of the host on a repository.

**A harness started by the binary.** `wzdr harness login` starts the adapter's login program in the
foreground, as §13.3 asks, though GC2 names only `wzdr-engine` and `wzdr-app` as starters of a harness.

**The commands.**

- `--json` prints a route's body as received. Where a command is not one route — `status` (`health` and
  `dispatcher`), `doctor`, `token`, `role show`, `setting get`, `harness list` — it prints the part or the
  composition it shows.
- A role is saved whole: `role set`, `enable` and `disable` read it, change it and write it back.
- A new card without `--project` goes to the project of the agent's card (`WZDR_CARD`), else of the current
  folder, else the only one.
- The sentences printed for a human are written in the command modules; `wzdr_core::text` keeps the reasons.

**The fake agent's script** (§10.5).

- It is the lines after a line `fake:`, until a blank one. A line `next` cuts the script in parts: launch
  `n` of a card plays part `n`, and the last part again beyond; a script without `next` is one part.
- One script serves both duties of a card: a work run skips `review`, a review run skips `commit` and `move`.
- `turn` ends the turn and the script goes on at the next message, as a harness does. A message received
  during a turn is heard and starts none.
- `ask` asks a `validation` and freezes the card.
- An action the server refuses is said and the script goes on.
- Without `next`, a resumed session (`--resume`) plays the whole script again from its first line (a
  comment is posted a second time and a commit appends a second line; a scenario that restarts the server
  has to expect it). With `next`, each launch plays its own part, and repeats the last one beyond.
