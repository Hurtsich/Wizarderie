# macOS: what to run on a Mac

**macOS is experimental, not verified.** Everything of the tool that is particular to a Mac was written
without one: the sandbox's profile is generated and compared with a reference file, and no Mac has run it.
This page is the checklist that changes that. Whoever has a Mac runs it top to bottom, writes what each
step gave in the last column — the command's last lines, not « ok » —, and opens one card for each step
that failed. When every row is filled, « experimental, not verified » leaves this page, the README and
[`security.md`](security.md).

Until then, treat a Mac as a machine whose sandbox is not proven: nothing an agent does there is confined
for sure, and by the rule of the first increment a machine with no sandbox that runs merges nothing.

You need: Xcode's command line tools, Rust through `rustup`, Node 24 or later, Python 3, git, and Claude
Code for steps 6 to 9; Hermes for step 14 and `agy` for step 15, if you use them; `gh` 2.45.0 or later, logged in, for
step 19. No system library is needed
for the desktop shell on a Mac.

## The checklist

| # | Run | Expected | What it gave |
|---|---|---|---|
| 1 | `make check` | `check: OK …`. The tests that need the sandbox run for real: do **not** set `WZDR_ALLOW_NO_SANDBOX` | |
| 2 | `make build`, then `target/release/wzdr doctor` | the sandbox is `seatbelt` and its self-test passes; git and the harnesses are listed | |
| 3 | `cargo test -p wzdr-sandbox` | the profile's reference test passes; note whether any test **runs** a program under `sandbox-exec` — on Linux three do, under bubblewrap | |
| 4 | `make e2e` | the suites `core` and `ui` pass. Scenario S2 compares the refusals with Linux's words (« Read-only file system », exit codes of `git` and `sh`): on a Mac, record what the sandbox prints instead, and whether each of the six attempts was refused | |
| 5 | In a sandboxed run (step 4's S2 report, or a card of your own): `ls ~`, `cat` of a file of your home, `ls /Users` | the content of your home cannot be read. Its **names** can: macOS has no mount namespace, so what must be absent is denied, not hidden (`security.md`, « macOS ») | |
| 6 | `wzdr harness login claude-code`, then `wzdr harness list` | `claude-code` is available. Look for `.credentials.json` in `<home>/harness/claude-code/`: if the login went to the keychain instead, a sandboxed session will not find it — say so, and go on with the mode `token_file` ([`harnesses/claude-code.md`](harnesses/claude-code.md)) | |
| 7 | On a throw-away repository: `wzdr init`, one card for `worker`, reviewed by `qc`, validated, merged — the first run of the README | the card reaches `done` and is merged; `wzdr runs` shows three runs, each sandboxed | |
| 8 | During a run of step 7: `ps -Ao pid,args \| grep sandbox-exec`, then `wzdr stop`, then the same `ps` | the run's processes are gone after the stop. macOS has no « die with the parent »: also try `kill -9` of the server, start it again, and check with the same `ps` that the next start killed what was left | |
| 9 | In a sandboxed run: `env`, `echo $TMPDIR`, `pwd` | only the variables the tool sets; `TMPDIR` is the run's own folder; the working directory is the worktree. Note whether any `DYLD_*` variable set in `[sandbox.env]` arrives | |
| 10 | `wzdr deliver <card> <file> --element docs/try` from a run, then with a `work/` folder replaced by a link to a folder outside the card | the first is delivered; the second is refused. The check is made in two steps on a Mac (`security.md`, « macOS »): say what was refused and how | |
| 11 | `make check-app`, then `cd app && npm run tauri dev` | the window opens on the board; the terminal tab starts the lead; closing the window leaves `wzdr status` answering | |
| 12 | In the lead's terminal: ask it to keep `wzdr wait` running, then approve a card from the board | the lead is told by itself, without a keystroke of yours, and validates by delegation | |
| 13 | A second card whose agent tries the network with the role's `--network none` | no network at all, the board included; the reason on the card says the role cannot run on a harness that needs the network | |
| 14 | **Hermes — not verified.** `wzdr harness login hermes`, `wzdr harness list`, then a card worked by a role on `hermes`, with a message sent while it works (`wzdr run message`) | `hermes` is available; the card is delivered; the message is journaled `queued`, and the session takes it while it works (its run's inbox empties, which is what proves it). Written for Linux alone, so note each of these: whether the installation's three folders (the code, `installs`, `tools`) are where the adapter looks for them; whether Hermes's gateway starts **under seatbelt** and is gone after the run (`ps`, as in step 8 — nothing unshares its processes on a Mac); whether the card's home under `<home>/harness/hermes/cards/` is made and removed with the card | |
| 15 | **`agy` — not verified.** `wzdr harness login agy`, `wzdr harness list`, then a card worked by a role on `agy`, with a message sent while it works | `agy` is available; the card is delivered; the message is journaled `queued`, and the session takes it while it works (its run's inbox empties, which is what proves it). Note: where the sign-in landed — the adapter asks for a file (`AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1`), and on a Mac the keychain is out of a sandbox's reach; that its state is found — on Linux three folders are mounted **over the sandbox's home**, which a Mac cannot do (a path is where the host has it): expect this step to fail until the adapter names `agy` its folder another way, and say what it printed | |
| 16 | **The lead on each harness**, in the application's terminal. Open « Lead »; on Claude Code and Hermes type one first line (a new session does nothing before it), on `agy` type nothing. When the status bar says « watching », touch that terminal no more: write `@lead are you there? Answer with a comment on this card.` on a card. For the next harness: stop the lead, set `harness` under `[lead]` in `<home>/config.toml`, run `wzdr stop`, open the application again | the session's `wzdr wait` ends by itself, the session goes on without a keystroke, its comment comes on the card, and the bar says « watching » again. A session that is not woken is a result too: say which, and what its terminal showed | |
| 17 | **The pages of the operations — not verified.** Open « Settings » and each of its nine tabs, then `wzdr ops diagnostic`, `wzdr ops consumption` and `wzdr ops harnesses` | the diagnostic names `seatbelt` as the sandbox and finds git; the consumption shows the runs of step 7 with their cost; the harness of step 6 has its quota windows after its first run. Note a figure that differs between a page and its command | |
| 18 | **Upgrade, backup, restore — not verified.** `wzdr backup`; one card more; `wzdr stop`; `wzdr restore <the file>`; `wzdr serve --detach`. Then `cargo test --release -p wzdr --test e2e_upgrade -- --ignored` | the board is the copy's, the one it replaced is kept under `<home>/backups`, and the restore was refused while the server ran; the homes of the earlier versions are read. Those homes were written on Linux: say what a path or a file's rights gave | |
| 19 | **A merge by pull request — not verified, and on no system against a real forge.** On a throw-away repository of yours: `wzdr project set <slug> --merge pull_request`, one card validated, its pull request merged on the forge; then another, closed | the branch `card/<id>-…` is pushed and the pull request opened with `gh`; within five minutes of the merge the card is merged and the local main branch follows; the one that was closed is back with its author. Note where `gh` keeps its login: the server calls it on the host, not in the sandbox | |

## Known before the first run

- **Paths are where the host has them.** `/opt/wzdr/bin/wzdr`, `/opt/claude/claude` and `/opt/agy/agy` are
  Linux's: on a Mac the command line and the harness are used where they are installed.
- **The adapters of Hermes and `agy` were measured on Linux only**, under bubblewrap
  ([`harnesses/hermes.md`](harnesses/hermes.md), [`harnesses/agy.md`](harnesses/agy.md)): nothing of either
  was run on a Mac, and two of their means have no twin there — a process namespace that takes Hermes's
  gateway with the run, and a mount at another path than its own for `agy`'s state.
- **A file that must read empty cannot be read at all** (`.env*` at the root of the repository).
- **`wzdr doctor` does not say « experimental » yet**, on any platform: this page and the README do.
- **The merge queue needs the sandbox twice**: if step 2 fails, steps 4 and 7 cannot pass, and that is the
  expected behaviour, not a second failure.
